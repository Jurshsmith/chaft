#!/usr/bin/env python3
"""Create a fail-closed receipt from platform-native release verification.

This command is intentionally run *after* portable release-metadata verification.
It never accepts a caller's assertion that a package is signed. Instead, it stages
the exact package bytes, invokes the native platform verifier, checks that the
source bytes did not change during verification, and atomically writes a receipt
consumed by ``export-website-release-manifest.py``.

Run Windows verification on Windows, macOS verification on macOS, and Linux
verification on Linux. For macOS direct DMG distribution, the stapled
notarization ticket is validated on the DMG container and the enclosed
``Chaft.app`` is verified via ``codesign`` (Team ID, Developer ID Application
authority, Hardened Runtime, secure timestamp, no debug entitlement) and
Gatekeeper (``spctl --assess --type execute``).
"""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import shutil
import sys
import tempfile
from typing import Callable, Mapping, Sequence

import platform_verifiers as pv
import release_targets

# Re-export platform verifier helpers and constants for callers and tests.
from platform_verifiers import (  # noqa: F401
    APPLE_TEAM_ID_PATTERN,
    ARCHITECTURE_ALIASES,
    AUTHENTICODE_THUMBPRINT_PATTERN,
    CommandResult,
    ELF_MACHINE_ARCHITECTURES,
    MACH_O_MAGICS,
    MACOS_APPLICATION_BUNDLE_IDENTIFIER,
    MACOS_APPLICATION_BUNDLE_NAME,
    MACOS_APPLICATION_EXECUTABLE_NAME,
    MACOS_APPLICATION_ICON_NAME,
    MAX_TAR_ENTRIES,
    MAX_TAR_ENTRY_BYTES,
    MAX_TAR_TOTAL_BYTES,
    MAX_ZIP_COMPRESSION_RATIO,
    MAX_ZIP_ENTRIES,
    MAX_ZIP_ENTRY_BYTES,
    MAX_ZIP_TOTAL_BYTES,
    MacApplicationBundle,
    OPENPGP_FINGERPRINT_PATTERN,
    PACKAGE_SUFFIXES,
    PE_MACHINE_ARCHITECTURES,
    Runner,
    SIGNATURE_SUFFIXES,
    StagedPackage,
    SubprocessRunner,
    VerificationError,
    WINDOWS_RESERVED_NAMES,
    WINDOWS_SIGNABLE_SUFFIXES,
    ZIP_RATIO_ALLOWANCE_BYTES,
    authenticode_result,
    codesign_team_identifier,
    command_text,
    copy_and_hash,
    core_bundle_version,
    discover_macho_payloads,
    discover_mounted_apps,
    elf_architecture_from_header,
    elf_file_architecture,
    extract_windows_payloads,
    fail,
    file_sha256,
    file_starts_with,
    inspect_application_bundle,
    inspect_macho_payloads,
    linux_package_architectures,
    msi_architecture,
    normalize_apple_team_id,
    normalize_architecture,
    normalize_authenticode_thumbprint,
    normalize_fingerprint,
    package_suffix,
    parse_hdiutil_mount,
    parse_lipo_architectures,
    parse_validsig,
    pe_architecture,
    require_tool,
    run_checked,
    safe_zip_entries,
    signature_for_package,
    tar_elf_architectures,
    verified_architecture,
    verify_app_entitlements_production_safe,
    verify_linux,
    verify_macos,
    verify_windows,
)

SCHEMA_VERSION = "chaft.desktop.platform-verification.v2"
SCRIPT_VERSION = "1.5.0"
PLATFORMS = ("windows", "macos", "linux")
VERIFICATION_TYPES = {
    "windows": "authenticode",
    "macos": "apple-notarization",
    "linux": "detached-signature",
}
RECEIPT_FILENAMES = {
    target.name: target.verification_receipt_name
    for target in release_targets.TARGETS
}
RECEIPT_FILENAMES.update(
    {
        "windows": RECEIPT_FILENAMES["windows-x86_64"],
        "macos": RECEIPT_FILENAMES["macos-x86_64"],
        "linux": RECEIPT_FILENAMES["linux-x86_64"],
    }
)
SEMANTIC_VERSION = re.compile(
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-(?:(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)"
    r"(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*))?"
    r"(?:\+(?:[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$"
)
COMMIT_PATTERN = re.compile(r"^[0-9a-fA-F]{40,64}$")


def normalized_host_platform(value: str) -> str:
    lowered = value.strip().lower()
    if lowered.startswith("win"):
        return "windows"
    if lowered in {"darwin", "mac", "macos", "osx"}:
        return "macos"
    if lowered.startswith("linux"):
        return "linux"
    return lowered


def discover_packages(package_dir: Path, platform: str) -> list[Path]:
    if not package_dir.is_dir():
        fail(f"package directory not found: {package_dir}")
    packages: list[Path] = []
    names: set[str] = set()
    for path in package_dir.iterdir():
        if package_suffix(path.name, platform) is None:
            continue
        if path.is_symlink() or not path.is_file():
            fail(f"package must be a regular, non-symlink file: {path.name}")
        folded = path.name.casefold()
        if folded in names:
            fail(
                f"package filenames are ambiguous when compared case-insensitively: {path.name}"
            )
        names.add(folded)
        if path.stat().st_size <= 0:
            fail(f"package is empty: {path.name}")
        packages.append(path)
    if not packages:
        fail(f"{platform} package directory contains no supported package")
    return sorted(packages, key=lambda path: path.name)


def stage_packages(packages: Sequence[Path], staging_dir: Path) -> list[StagedPackage]:
    staged: list[StagedPackage] = []
    for source in packages:
        if source.is_symlink() or not source.is_file():
            fail(
                f"package changed into a symlink or non-file before staging: {source.name}"
            )
        before = source.stat()
        destination = staging_dir / "packages" / source.name
        digest = copy_and_hash(source, destination)
        after = source.stat()
        stable_fields = ("st_dev", "st_ino", "st_size", "st_mtime_ns", "st_ctime_ns")
        if source.is_symlink() or any(
            getattr(before, field) != getattr(after, field) for field in stable_fields
        ):
            fail(f"package changed while it was staged: {source.name}")
        if file_sha256(source) != digest:
            fail(f"package changed while it was staged: {source.name}")
        staged.append(StagedPackage(source, destination, source.name, digest))
    return staged


def ensure_sources_unchanged(packages: Sequence[StagedPackage]) -> None:
    for package in packages:
        if package.source.is_symlink() or not package.source.is_file():
            fail(f"package changed into a symlink or non-file: {package.filename}")
        if file_sha256(package.source) != package.sha256:
            fail(f"package changed during native verification: {package.filename}")


def validate_inputs(
    *,
    target: str | None,
    platform: str | None,
    package_dir: Path,
    output: Path,
    version: str,
    tag: str,
    commit: str,
    architecture: str | None,
    host_platform: str,
) -> tuple[release_targets.ReleaseTarget, Path, Path, str]:
    try:
        target_contract = release_targets.resolve_target(
            target_name=target,
            platform_name=platform,
            architecture=architecture,
        )
    except release_targets.ReleaseTargetError as error:
        fail(str(error))
    platform = target_contract.platform
    if normalized_host_platform(host_platform) != platform:
        fail(f"{platform} verification must run on a native {platform} host")
    if SEMANTIC_VERSION.fullmatch(version) is None:
        fail("version must be a semantic version")
    if tag != f"v{version}":
        fail("tag must be exactly v<version>")
    if COMMIT_PATTERN.fullmatch(commit) is None:
        fail("commit must be a 40-64 character hexadecimal object id")
    package_dir = package_dir.resolve()
    output = output.resolve()
    expected_name = RECEIPT_FILENAMES[target_contract.name]
    if output.name != expected_name:
        fail(
            f"{target_contract.name} verification receipt must be named "
            f"{expected_name}"
        )
    try:
        output.relative_to(package_dir)
    except ValueError:
        pass
    else:
        fail("verification receipt output must be outside the package directory")
    if output.exists() or output.is_symlink():
        fail("verification receipt output already exists; use a fresh receipt path")
    return target_contract, package_dir, output, commit.lower()


def atomic_write_json(path: Path, value: Mapping[str, object]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    descriptor, temporary_name = tempfile.mkstemp(
        dir=path.parent,
        prefix=f".{path.name}.",
        suffix=".tmp",
        text=True,
    )
    temporary = Path(temporary_name)
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
            json.dump(value, handle, indent=2, ensure_ascii=False)
            handle.write("\n")
            handle.flush()
            os.fsync(handle.fileno())
        os.chmod(temporary, 0o644)
        os.replace(temporary, path)
        try:
            directory_descriptor = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
        except (AttributeError, OSError):
            return
        try:
            os.fsync(directory_descriptor)
        finally:
            os.close(directory_descriptor)
    finally:
        if temporary.exists():
            temporary.unlink()


def generate_receipt(
    *,
    platform: str | None = None,
    target: str | None = None,
    package_dir: Path,
    output: Path,
    version: str,
    tag: str,
    commit: str,
    source_version: str | None = None,
    architecture: str | None = None,
    trusted_windows_signer_thumbprint: str | None = None,
    trusted_apple_team_id: str | None = None,
    trusted_keyring: Path | None = None,
    trusted_fingerprint: str | None = None,
    runner: Runner | None = None,
    which: Callable[[str], str | None] = shutil.which,
    host_platform: str = sys.platform,
    now: Callable[[], datetime] = lambda: datetime.now(timezone.utc),
) -> dict[str, object]:
    target_contract, package_dir, output, commit = validate_inputs(
        target=target,
        platform=platform,
        package_dir=package_dir,
        output=output,
        version=version,
        tag=tag,
        commit=commit,
        architecture=architecture,
        host_platform=host_platform,
    )
    platform = target_contract.platform
    architecture = target_contract.architecture
    windows_thumbprint: str | None = None
    apple_team_id: str | None = None
    if platform == "windows":
        if trusted_windows_signer_thumbprint is None:
            fail("Windows verification requires --trusted-windows-signer-thumbprint")
        windows_thumbprint = normalize_authenticode_thumbprint(
            trusted_windows_signer_thumbprint
        )
        if trusted_apple_team_id is not None:
            fail("--trusted-apple-team-id is valid only for macOS verification")
        if trusted_keyring is not None or trusted_fingerprint is not None:
            fail("trusted OpenPGP inputs are valid only for Linux verification")
    elif platform == "macos":
        if trusted_apple_team_id is None:
            fail("macOS verification requires --trusted-apple-team-id")
        apple_team_id = normalize_apple_team_id(trusted_apple_team_id)
        if trusted_windows_signer_thumbprint is not None:
            fail(
                "--trusted-windows-signer-thumbprint is valid only for Windows verification"
            )
        if trusted_keyring is not None or trusted_fingerprint is not None:
            fail("trusted OpenPGP inputs are valid only for Linux verification")
    else:
        if trusted_windows_signer_thumbprint is not None or trusted_apple_team_id is not None:
            fail("Windows and Apple publisher pins are invalid for Linux verification")
    packages = discover_packages(package_dir, platform)
    command_runner = runner or SubprocessRunner()
    with tempfile.TemporaryDirectory(prefix=f"chaft-{platform}-verification-") as name:
        working_dir = Path(name)
        staged = stage_packages(packages, working_dir)
        if platform == "windows":
            assert windows_thumbprint is not None
            verifier, details, verification_policy = pv.verify_windows(
                staged,
                command_runner,
                which,
                working_dir,
                architecture,
                windows_thumbprint,
            )
            signature_evidence: list[dict[str, str]] = []
        elif platform == "macos":
            assert apple_team_id is not None
            verifier, details, verification_policy = pv.verify_macos(
                staged,
                command_runner,
                which,
                working_dir,
                version,
                architecture,
                apple_team_id,
                expected_short_version=source_version,
                expected_bundle_version=release_targets.macos_bundle_version(version),
            )
            signature_evidence = []
        else:
            verifier, details, verification_policy = pv.verify_linux(
                staged,
                command_runner,
                which,
                working_dir,
                trusted_keyring,
                trusted_fingerprint,
                architecture,
            )
            signature_evidence = [
                {
                    "filename": row["signature"]["filename"],
                    "signedArtifact": row["filename"],
                    "sha256": row["signature"]["sha256"],
                    "signerFingerprint": row["signature"]["signerFingerprint"],
                    "trustedFingerprint": row["signature"]["trustedFingerprint"],
                }
                for row in details
            ]
        ensure_sources_unchanged(staged)

    verified_at = now()
    if verified_at.tzinfo is None or verified_at.utcoffset() is None:
        fail("verification clock must return a timezone-aware timestamp")
    receipt: dict[str, object] = {
        "schemaVersion": SCHEMA_VERSION,
        "target": target_contract.name,
        "platform": platform,
        "verificationType": VERIFICATION_TYPES[platform],
        "status": "verified",
        "version": version,
        "tag": tag,
        "commit": commit,
        "architecture": architecture,
        "verifiedAt": verified_at.astimezone(timezone.utc)
        .isoformat(timespec="seconds")
        .replace("+00:00", "Z"),
        "verifier": verifier,
        "verificationPolicy": verification_policy,
        "artifacts": [
            {"filename": package.filename, "sha256": package.sha256}
            for package in staged
        ],
        "signatures": signature_evidence,
        "verificationDetails": details,
        "receiptGenerator": {
            "name": "Chaft platform verification receipt generator",
            "version": SCRIPT_VERSION,
        },
    }
    atomic_write_json(output, receipt)
    return receipt


def argument_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Verify desktop packages with native tools and emit a website release receipt.",
        epilog=(
            "Publisher identity pins are mandatory: Windows requires "
            "--trusted-windows-signer-thumbprint; macOS requires "
            "--trusted-apple-team-id; Linux requires both --trusted-keyring and "
            "--trusted-fingerprint. Pins for another platform are rejected."
        ),
    )
    parser.add_argument("--target", required=True, choices=release_targets.TARGET_NAMES)
    parser.add_argument("--package-dir", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument(
        "--source-version",
        help=(
            "Optional core X.Y.Z source version embedded in macOS Info.plist "
            "(defaults to the X.Y.Z core of --version)."
        ),
    )
    parser.add_argument(
        "--trusted-windows-signer-thumbprint",
        help=(
            "Windows only: exact SHA-1 or SHA-256 Authenticode signer certificate "
            "thumbprint required on every signed payload."
        ),
    )
    parser.add_argument(
        "--trusted-apple-team-id",
        help=(
            "macOS only: exact 10-character Apple Developer Team ID required on "
            "the signed DMG and every signed app."
        ),
    )
    parser.add_argument(
        "--trusted-keyring",
        type=Path,
        help="Linux only: explicit OpenPGP public keyring used with --no-default-keyring.",
    )
    parser.add_argument(
        "--trusted-fingerprint",
        help="Linux only: exact 40- or 64-hex OpenPGP signing-key fingerprint.",
    )
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = argument_parser()
    args = parser.parse_args(argv)
    try:
        generate_receipt(
            target=args.target,
            package_dir=args.package_dir,
            output=args.output,
            version=args.version,
            tag=args.tag,
            commit=args.commit,
            source_version=args.source_version,
            trusted_windows_signer_thumbprint=(
                args.trusted_windows_signer_thumbprint
            ),
            trusted_apple_team_id=args.trusted_apple_team_id,
            trusted_keyring=args.trusted_keyring,
            trusted_fingerprint=args.trusted_fingerprint,
        )
    except VerificationError as error:
        parser.exit(2, f"native verification failed: {error}\n")
    print(f"platform verification receipt written: {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
