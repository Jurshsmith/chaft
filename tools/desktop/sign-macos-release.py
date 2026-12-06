#!/usr/bin/env python3
"""Developer ID sign, notarize, and staple a macOS DMG with a temporary keychain."""

from __future__ import annotations

import argparse
import base64
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import secrets
import shutil
import stat
import subprocess
import sys
import tempfile
import time
from typing import Callable, Protocol, Sequence

import release_targets

SECRET_NAMES = (
    "CHAFT_MACOS_SIGNING_P12_BASE64",
    "CHAFT_MACOS_SIGNING_P12_PASSWORD",
    "CHAFT_APPLE_ID",
    "CHAFT_APPLE_TEAM_ID",
    "CHAFT_APPLE_NOTARY_PASSWORD",
)
APPLE_TEAM_ID_PATTERN = re.compile(r"^[A-Z0-9]{10}$")
MACH_O_MAGICS = frozenset(
    {
        b"\xca\xfe\xba\xbe",
        b"\xbe\xba\xfe\xca",
        b"\xca\xfe\xba\xbf",
        b"\xbf\xba\xfe\xca",
        b"\xfe\xed\xfa\xce",
        b"\xce\xfa\xed\xfe",
        b"\xfe\xed\xfa\xcf",
        b"\xcf\xfa\xed\xfe",
    }
)
FORBIDDEN_ENTITLEMENTS = frozenset(
    {
        "com.apple.security.get-task-allow",
        "com.apple.security.app-sandbox",
        "com.apple.security.cs.disable-library-validation",
    }
)
NESTED_BUNDLE_SUFFIXES = (
    ".framework",
    ".app",
    ".xpc",
    ".appex",
    ".bundle",
    ".plugin",
)
NOTARY_KEYCHAIN_PROFILE = "chaft-notary"
DMG_BUILD_MAX_ATTEMPTS = 5
DMG_BUILD_RETRY_DELAY_SECONDS = 3.0
INSTALLER_BUILDER = (
    Path(__file__).resolve().parents[2] / "packaging/macos/build-installer.py"
)
IDENTITY_LINE_PATTERN = re.compile(
    r'^\s*\d+\)\s+([0-9A-Fa-f]{40})\s+"(Developer ID Application:[^"]+)"\s*$',
    re.MULTILINE,
)


class MacSigningError(ValueError):
    """Developer ID signing, notarization, or stapling failed."""


@dataclass(frozen=True)
class CommandResult:
    returncode: int
    stdout: str = ""
    stderr: str = ""


class Runner(Protocol):
    def run(
        self,
        args: Sequence[str],
        *,
        env: dict[str, str] | None = None,
    ) -> CommandResult:
        """Execute a subprocess without shell expansion."""


class SubprocessRunner:
    def run(
        self,
        args: Sequence[str],
        *,
        env: dict[str, str] | None = None,
    ) -> CommandResult:
        completed = subprocess.run(
            [str(value) for value in args],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=env,
            check=False,
        )
        return CommandResult(
            completed.returncode,
            completed.stdout,
            completed.stderr,
        )


def command_environment() -> dict[str, str]:
    return {
        key: value
        for key, value in os.environ.items()
        if key not in SECRET_NAMES
    }


def run_step(
    runner: Runner,
    args: Sequence[str],
    *,
    description: str,
    redact_failure: bool = False,
) -> CommandResult:
    result = runner.run([str(value) for value in args], env=command_environment())
    if result.returncode != 0:
        if redact_failure:
            # Never leak imported key material, keychain passwords, or Apple credentials.
            raise MacSigningError(
                f"{description} failed; check the macOS signing certificate, "
                "passwords, and Apple notarization credentials"
            )
        detail = (result.stderr or result.stdout).strip().replace("\n", " ")[:800]
        suffix = f": {detail}" if detail else ""
        raise MacSigningError(
            f"{description} failed with exit code {result.returncode}{suffix}"
        )
    return result


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def secret_bytes(name: str) -> bytes:
    value = os.environ.get(name, "")
    if not value:
        raise MacSigningError(f"Configure {name}")
    try:
        decoded = base64.b64decode("".join(value.split()), validate=True)
    except ValueError:
        raise MacSigningError(
            f"{name} must contain valid base64-encoded certificate material"
        ) from None
    if not decoded:
        raise MacSigningError(f"{name} must not decode to empty material")
    return decoded


def secret_line(name: str) -> str:
    value = os.environ.get(name, "")
    if not value or "\n" in value or "\r" in value:
        raise MacSigningError(f"Configure a non-empty, single-line {name}")
    return value


def normalize_team_id(value: str) -> str:
    normalized = value.strip().upper()
    if APPLE_TEAM_ID_PATTERN.fullmatch(normalized) is None:
        raise MacSigningError(
            "Apple Developer Team ID must be exactly 10 uppercase letters or digits"
        )
    return normalized


def validate_entitlements(entitlements_path: Path) -> Path:
    resolved = entitlements_path.resolve(strict=True)
    if resolved.is_symlink() or not resolved.is_file():
        raise MacSigningError(
            f"entitlements plist must be a regular file: {entitlements_path}"
        )
    try:
        parsed = plistlib.loads(resolved.read_bytes())
    except (OSError, ValueError, plistlib.InvalidFileException) as error:
        raise MacSigningError(
            f"entitlements plist is invalid ({resolved.name}): {error}"
        ) from None
    if not isinstance(parsed, dict):
        raise MacSigningError("entitlements plist must be a dictionary")
    for forbidden in sorted(FORBIDDEN_ENTITLEMENTS):
        if parsed.get(forbidden):
            raise MacSigningError(
                f"production macOS entitlements must not enable {forbidden}"
            )
    if parsed.get("com.apple.security.cs.allow-jit") is not True:
        raise MacSigningError(
            "Chaft macOS entitlements must enable com.apple.security.cs.allow-jit for Qt QML"
        )
    return resolved


def discover_signing_identity(
    security_output: str,
    team_id: str,
) -> str:
    matches: list[tuple[str, str]] = []
    team_suffix = f"({team_id})"
    for sha1, common_name in IDENTITY_LINE_PATTERN.findall(security_output):
        if common_name.endswith(team_suffix):
            matches.append((sha1.upper(), common_name))
    if len(matches) != 1:
        raise MacSigningError(
            f"expected exactly one Developer ID Application identity for team {team_id}, "
            f"found {len(matches)}"
        )
    return matches[0][0]


def is_macho_file(path: Path) -> bool:
    if path.is_symlink():
        return False
    try:
        mode = path.stat().st_mode
        if not stat.S_ISREG(mode):
            return False
        with path.open("rb") as handle:
            magic = handle.read(4)
    except OSError as error:
        raise MacSigningError(f"cannot inspect bundled file {path}: {error}") from None
    return magic in MACH_O_MAGICS


def collect_inside_out_sign_targets(app: Path) -> tuple[list[Path], list[Path], list[Path]]:
    """Collect nested Mach-O files, nested bundles, and helper binaries inside-out."""

    main_executable = (app / "Contents" / "MacOS" / "Chaft").resolve()
    nested_machos: list[Path] = []
    nested_bundles: list[Path] = []
    helper_executables: list[Path] = []

    for root, directories, filenames in os.walk(app, topdown=True, followlinks=False):
        root_path = Path(root)
        next_dirs: list[str] = []
        for directory_name in sorted(directories):
            candidate = root_path / directory_name
            if candidate.is_symlink():
                continue
            if directory_name.endswith(NESTED_BUNDLE_SUFFIXES):
                nested_bundles.append(candidate)
            next_dirs.append(directory_name)
        directories[:] = next_dirs

        for filename in sorted(filenames):
            candidate = root_path / filename
            if not is_macho_file(candidate):
                continue
            if candidate.resolve() == main_executable:
                continue
            relative_parts = candidate.relative_to(app).parts
            if len(relative_parts) == 3 and relative_parts[:2] == ("Contents", "MacOS"):
                helper_executables.append(candidate)
            else:
                nested_machos.append(candidate)

    # Sign deepest nested files and bundles first.
    nested_machos.sort(key=lambda item: (-len(item.parts), item.as_posix()))
    nested_bundles.sort(key=lambda item: (-len(item.parts), item.as_posix()))
    helper_executables.sort(key=lambda item: item.as_posix())
    return nested_machos, nested_bundles, helper_executables


def verify_signed_app_metadata(
    runner: Runner,
    app: Path,
    team_id: str,
) -> None:
    run_step(
        runner,
        ["codesign", "--verify", "--deep", "--strict", "--verbose=4", str(app)],
        description=f"codesign deep verification for {app.name}",
    )
    display = run_step(
        runner,
        ["codesign", "--display", "--verbose=4", str(app)],
        description=f"codesign metadata inspection for {app.name}",
    )
    output = f"{display.stdout}\n{display.stderr}"
    if f"TeamIdentifier={team_id}" not in output:
        raise MacSigningError(
            f"signed {app.name} does not report TeamIdentifier={team_id}"
        )
    if not re.search(r"(?m)^Authority=Developer ID Application:", output):
        raise MacSigningError(
            f"signed {app.name} is not signed with a Developer ID Application authority"
        )
    if not re.search(r"(?m)^CodeDirectory\b.*\bflags=[^\n]*\bruntime\b", output):
        raise MacSigningError(
            f"signed {app.name} does not have Hardened Runtime enabled"
        )
    if not re.search(r"(?m)^Timestamp=", output):
        raise MacSigningError(
            f"signed {app.name} is missing a secure signing timestamp"
        )

    entitlements_display = run_step(
        runner,
        ["codesign", "--display", "--entitlements", "-", "--xml", str(app)],
        description=f"codesign entitlements inspection for {app.name}",
    )
    xml_text = entitlements_display.stdout.strip()
    if not xml_text:
        raise MacSigningError(f"signed {app.name} reported empty entitlements XML")
    try:
        parsed_entitlements = plistlib.loads(xml_text.encode("utf-8"))
    except (ValueError, plistlib.InvalidFileException) as error:
        raise MacSigningError(
            f"signed {app.name} reported invalid entitlements XML: {error}"
        ) from None
    if not isinstance(parsed_entitlements, dict):
        raise MacSigningError(
            f"signed {app.name} entitlements plist must be a dictionary"
        )
    for forbidden in sorted(FORBIDDEN_ENTITLEMENTS):
        if parsed_entitlements.get(forbidden):
            raise MacSigningError(
                f"signed {app.name} unexpectedly carries forbidden entitlement {forbidden}"
            )
    if parsed_entitlements.get("com.apple.security.cs.allow-jit") is not True:
        raise MacSigningError(
            f"signed {app.name} is missing required entitlement com.apple.security.cs.allow-jit"
        )


def refresh_metadata(
    directory: Path,
    target: release_targets.ReleaseTarget,
    package: Path,
) -> None:
    """Update SHA256SUMS, provenance, and SBOM after stapling the signed DMG."""

    names = target.metadata_names
    provenance_path = directory / names["provenance"]
    sbom_path = directory / names["sbom"]
    checksums_path = directory / names["checksums"]
    for required in (provenance_path, sbom_path, checksums_path):
        if not required.is_file() or required.is_symlink():
            raise MacSigningError(f"missing release metadata file: {required.name}")

    provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
    sbom = json.loads(sbom_path.read_text(encoding="utf-8"))
    new_size = package.stat().st_size
    new_digest = file_sha256(package)

    matched = 0
    for row in provenance.get("artifacts", []):
        if isinstance(row, dict) and row.get("name") == package.name:
            row["sizeBytes"] = new_size
            row["sha256"] = new_digest
            matched += 1
    if matched != 1:
        raise MacSigningError(
            f"provenance must contain exactly one artifact row for {package.name}"
        )

    sha_key = f"chaft:artifact:{package.name}:sha256"
    sbom_matched = 0
    for prop in sbom.get("properties", []):
        if isinstance(prop, dict) and prop.get("name") == sha_key:
            prop["value"] = new_digest
            sbom_matched += 1
    if sbom_matched != 1:
        raise MacSigningError(
            f"SBOM must contain exactly one {sha_key} property"
        )

    provenance_path.write_text(
        json.dumps(provenance, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    sbom_path.write_text(
        json.dumps(sbom, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    checksums_path.write_text(
        "".join(
            f"{row['sha256']}  {row['name']}\n"
            for row in sorted(provenance["artifacts"], key=lambda item: item["name"])
        ),
        encoding="utf-8",
    )


def parse_existing_keychains(output: str) -> list[str]:
    result: list[str] = []
    for line in output.splitlines():
        stripped = line.strip()
        if stripped.startswith('"') and stripped.endswith('"'):
            result.append(stripped[1:-1])
        elif stripped:
            result.append(stripped)
    return result


def build_installer_dmg(
    runner: Runner,
    *,
    app_path: Path,
    volname: str,
    output_dmg: Path,
    max_attempts: int = DMG_BUILD_MAX_ATTEMPTS,
    retry_delay_seconds: float = DMG_BUILD_RETRY_DELAY_SECONDS,
    sleep_fn: Callable[[float], None] = time.sleep,
) -> None:
    """Create the branded DMG, retrying transient macOS Resource busy races."""

    args = [
        sys.executable,
        "-I",
        str(INSTALLER_BUILDER),
        str(app_path),
        volname,
        str(output_dmg),
    ]
    description = f"build branded installer {output_dmg.name}"
    for attempt in range(1, max_attempts + 1):
        result = runner.run(args, env=command_environment())
        if result.returncode == 0:
            return
        detail = (result.stderr or result.stdout).strip().replace("\n", " ")[:800]
        if attempt < max_attempts and "resource busy" in detail.lower():
            output_dmg.unlink(missing_ok=True)
            sleep_fn(retry_delay_seconds * attempt)
            continue
        suffix = f": {detail}" if detail else ""
        raise MacSigningError(
            f"{description} failed with exit code {result.returncode}{suffix}"
        )


def parse_notary_result(stdout: str) -> tuple[str, str]:
    try:
        payload = json.loads(stdout)
    except json.JSONDecodeError as error:
        raise MacSigningError(
            f"notarytool did not return valid JSON: {error}"
        ) from None
    if not isinstance(payload, dict):
        raise MacSigningError("notarytool JSON output must be an object")
    status = str(payload.get("status", "")).strip()
    submission_id = str(payload.get("id", "")).strip()
    return status, submission_id


def sign_and_notarize(
    *,
    package_dir: Path,
    target_name: str,
    entitlements_path: Path,
    expected_team_id: str | None = None,
    runner: Runner | None = None,
    temp_parent: str | None = None,
) -> Path:
    target = release_targets.resolve_target(target_name=target_name)
    if target.platform != "macos":
        raise MacSigningError(
            f"macOS signing supports only macOS targets, got {target.name}"
        )
    directory = Path(package_dir).resolve(strict=True)
    packages = sorted(directory.glob("*.dmg"))
    if len(packages) != 1 or packages[0].is_symlink() or not packages[0].is_file():
        raise MacSigningError("macOS signing requires exactly one regular DMG")
    package = packages[0]
    entitlements = validate_entitlements(entitlements_path)

    team_id = normalize_team_id(secret_line("CHAFT_APPLE_TEAM_ID"))
    if expected_team_id is not None and normalize_team_id(expected_team_id) != team_id:
        raise MacSigningError(
            "CHAFT_APPLE_TEAM_ID does not match --expected-team-id"
        )
    p12_bytes = secret_bytes("CHAFT_MACOS_SIGNING_P12_BASE64")
    p12_password = secret_line("CHAFT_MACOS_SIGNING_P12_PASSWORD")
    apple_id = secret_line("CHAFT_APPLE_ID")
    notary_password = secret_line("CHAFT_APPLE_NOTARY_PASSWORD")

    exec_runner = runner or SubprocessRunner()
    parent_dir = temp_parent or os.environ.get("RUNNER_TEMP")
    if parent_dir is not None:
        Path(parent_dir).mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(
        prefix="chaft-macos-signing-", dir=parent_dir
    ) as tmp_name:
        work = Path(tmp_name)
        os.chmod(work, 0o700)
        keychain_path = work / "chaft-signing.keychain-db"
        keychain_password = secrets.token_urlsafe(32)
        p12_path = work / "developer-id.p12"
        mount_dir = work / "mounted"
        stage_dir = work / "dmg-stage"
        signed_dmg = work / package.name
        mount_dir.mkdir(mode=0o700)
        stage_dir.mkdir(mode=0o700)

        existing_keychains: list[str] = []
        keychain_created = False
        mounted = False
        try:
            list_res = run_step(
                exec_runner,
                ["security", "list-keychains", "-d", "user"],
                description="list user keychains",
            )
            existing_keychains = parse_existing_keychains(list_res.stdout)

            p12_path.write_bytes(p12_bytes)
            os.chmod(p12_path, 0o600)

            run_step(
                exec_runner,
                ["security", "create-keychain", "-p", keychain_password, str(keychain_path)],
                description="create temporary signing keychain",
                redact_failure=True,
            )
            keychain_created = True
            run_step(
                exec_runner,
                ["security", "set-keychain-settings", "-lut", "21600", str(keychain_path)],
                description="configure temporary signing keychain timeout",
            )
            run_step(
                exec_runner,
                ["security", "unlock-keychain", "-p", keychain_password, str(keychain_path)],
                description="unlock temporary signing keychain",
                redact_failure=True,
            )
            run_step(
                exec_runner,
                [
                    "security",
                    "import",
                    str(p12_path),
                    "-k",
                    str(keychain_path),
                    "-P",
                    p12_password,
                    "-f",
                    "pkcs12",
                    "-T",
                    "/usr/bin/codesign",
                    "-T",
                    "/usr/bin/security",
                ],
                description="import Developer ID certificate",
                redact_failure=True,
            )
            p12_path.unlink(missing_ok=True)
            run_step(
                exec_runner,
                [
                    "security",
                    "set-key-partition-list",
                    "-S",
                    "apple-tool:,apple:,codesign:",
                    "-s",
                    "-k",
                    keychain_password,
                    str(keychain_path),
                ],
                description="configure keychain partition list",
                redact_failure=True,
            )
            run_step(
                exec_runner,
                [
                    "security",
                    "list-keychains",
                    "-d",
                    "user",
                    "-s",
                    str(keychain_path),
                    *existing_keychains,
                ],
                description="register temporary keychain in user search list",
            )

            identities = run_step(
                exec_runner,
                ["security", "find-identity", "-v", "-p", "codesigning", str(keychain_path)],
                description="discover Developer ID Application identity",
            )
            identity_sha1 = discover_signing_identity(identities.stdout, team_id)

            # Mount original DMG, copy contents to writable staging folder, detach.
            run_step(
                exec_runner,
                [
                    "hdiutil",
                    "attach",
                    "-readonly",
                    "-nobrowse",
                    "-noautoopen",
                    "-mountpoint",
                    str(mount_dir),
                    str(package),
                ],
                description=f"mount unsigned DMG {package.name}",
            )
            mounted = True
            app_source = mount_dir / "Chaft.app"
            if not app_source.is_dir():
                raise MacSigningError(
                    f"unsigned DMG {package.name} does not contain Chaft.app"
                )
            staged_app = stage_dir / "Chaft.app"
            run_step(
                exec_runner,
                ["ditto", "--norsrc", "--noextattr", str(app_source), str(staged_app)],
                description="copy Chaft.app from unsigned DMG without resource forks",
            )
            run_step(
                exec_runner,
                ["xattr", "-cr", str(staged_app)],
                description="strip extended attributes from staged Chaft.app",
            )
            run_step(
                exec_runner,
                ["hdiutil", "detach", str(mount_dir)],
                description=f"detach unsigned DMG {package.name}",
            )
            mounted = False

            nested_machos, nested_bundles, helper_executables = (
                collect_inside_out_sign_targets(staged_app)
            )
            base_codesign = [
                "codesign",
                "--force",
                "--timestamp",
                "--options",
                "runtime",
                "--keychain",
                str(keychain_path),
                "--sign",
                identity_sha1,
            ]
            for path in (*nested_machos, *nested_bundles, *helper_executables):
                run_step(
                    exec_runner,
                    [*base_codesign, str(path)],
                    description=f"codesign nested payload {path.relative_to(staged_app)}",
                )
            run_step(
                exec_runner,
                [
                    *base_codesign,
                    "--entitlements",
                    str(entitlements),
                    str(staged_app),
                ],
                description="codesign Chaft.app with Hardened Runtime and entitlements",
            )
            verify_signed_app_metadata(exec_runner, staged_app, team_id)

            # Store notarization credentials in the temporary keychain so
            # --password is never exposed in process arguments during the wait.
            run_step(
                exec_runner,
                [
                    "xcrun",
                    "notarytool",
                    "store-credentials",
                    NOTARY_KEYCHAIN_PROFILE,
                    "--apple-id",
                    apple_id,
                    "--team-id",
                    team_id,
                    "--password",
                    notary_password,
                    "--keychain",
                    str(keychain_path),
                ],
                description="store temporary Apple notarization credentials",
                redact_failure=True,
            )

            # Notarize and staple Chaft.app itself before packaging so users
            # extracting Chaft.app to /Applications get offline Gatekeeper validation.
            app_notary_zip = stage_dir / "Chaft-app-notary.zip"
            run_step(
                exec_runner,
                [
                    "ditto",
                    "-c",
                    "-k",
                    "--keepParent",
                    str(staged_app),
                    str(app_notary_zip),
                ],
                description="archive signed Chaft.app for Apple notarization",
            )
            try:
                app_notary = run_step(
                    exec_runner,
                    [
                        "xcrun",
                        "notarytool",
                        "submit",
                        str(app_notary_zip),
                        "--keychain-profile",
                        NOTARY_KEYCHAIN_PROFILE,
                        "--keychain",
                        str(keychain_path),
                        "--wait",
                        "--output-format",
                        "json",
                    ],
                    description="notarize Chaft.app",
                    redact_failure=True,
                )
            finally:
                app_notary_zip.unlink(missing_ok=True)
            app_status, app_submission_id = parse_notary_result(app_notary.stdout)
            if app_status != "Accepted":
                raise MacSigningError(
                    f"Apple notarization did not accept Chaft.app: "
                    f"status={app_status or 'unknown'} id={app_submission_id or 'unknown'}"
                )
            run_step(
                exec_runner,
                ["xcrun", "stapler", "staple", str(staged_app)],
                description="staple notarization ticket to Chaft.app",
            )
            run_step(
                exec_runner,
                ["xcrun", "stapler", "validate", str(staged_app)],
                description="validate stapled notarization ticket on Chaft.app",
            )

            # Build the Finder layout around the stapled app, then sign the container.
            build_installer_dmg(
                exec_runner,
                app_path=staged_app,
                volname=package.stem,
                output_dmg=signed_dmg,
            )
            run_step(
                exec_runner,
                [
                    "codesign",
                    "--force",
                    "--timestamp",
                    "--keychain",
                    str(keychain_path),
                    "--sign",
                    identity_sha1,
                    str(signed_dmg),
                ],
                description=f"codesign DMG container {package.name}",
            )
            run_step(
                exec_runner,
                ["codesign", "--verify", "--strict", "--verbose=4", str(signed_dmg)],
                description=f"verify signed DMG container {package.name}",
            )

            # Notarize with Apple notarytool and staple ticket to the DMG.
            notary = run_step(
                exec_runner,
                [
                    "xcrun",
                    "notarytool",
                    "submit",
                    str(signed_dmg),
                    "--keychain-profile",
                    NOTARY_KEYCHAIN_PROFILE,
                    "--keychain",
                    str(keychain_path),
                    "--wait",
                    "--output-format",
                    "json",
                ],
                description=f"notarize {package.name}",
                redact_failure=True,
            )
            status, submission_id = parse_notary_result(notary.stdout)
            if status != "Accepted":
                raise MacSigningError(
                    f"Apple notarization did not accept {package.name}: "
                    f"status={status or 'unknown'} id={submission_id or 'unknown'}"
                )

            run_step(
                exec_runner,
                ["xcrun", "stapler", "staple", str(signed_dmg)],
                description=f"staple notarization ticket to {package.name}",
            )
            run_step(
                exec_runner,
                ["xcrun", "stapler", "validate", str(signed_dmg)],
                description=f"validate stapled notarization ticket on {package.name}",
            )

            # Atomically replace original DMG and refresh metadata AFTER stapling.
            staged_target = directory / f".{package.name}.signed.tmp"
            try:
                shutil.copyfile(signed_dmg, staged_target)
                os.chmod(staged_target, 0o644)
                os.replace(staged_target, package)
            finally:
                staged_target.unlink(missing_ok=True)
            refresh_metadata(directory, target, package)
        finally:
            p12_path.unlink(missing_ok=True)
            if mounted:
                exec_runner.run(
                    ["hdiutil", "detach", "-force", str(mount_dir)],
                    env=command_environment(),
                )
            if keychain_created:
                if existing_keychains:
                    exec_runner.run(
                        [
                            "security",
                            "list-keychains",
                            "-d",
                            "user",
                            "-s",
                            *existing_keychains,
                        ],
                        env=command_environment(),
                    )
                exec_runner.run(
                    ["security", "delete-keychain", str(keychain_path)],
                    env=command_environment(),
                )
    return package


def argument_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package-dir", required=True, type=Path)
    parser.add_argument(
        "--target",
        required=True,
        choices=("macos-arm64", "macos-x86_64"),
    )
    parser.add_argument(
        "--entitlements",
        type=Path,
        default=Path(__file__).resolve().parents[2]
        / "apps"
        / "desktop-qt"
        / "resources"
        / "macos"
        / "Chaft.entitlements",
    )
    parser.add_argument(
        "--expected-team-id",
        help="Optional 10-character Apple Developer Team ID pin cross-checked against CHAFT_APPLE_TEAM_ID",
    )
    parser.add_argument(
        "--staging-root",
        type=Path,
        help="Optional parent directory for the temporary signing keychain and staging files",
    )
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = argument_parser()
    args = parser.parse_args(argv)
    try:
        signed = sign_and_notarize(
            package_dir=args.package_dir,
            target_name=args.target,
            entitlements_path=args.entitlements,
            expected_team_id=args.expected_team_id,
            temp_parent=str(args.staging_root) if args.staging_root is not None else None,
        )
    except (MacSigningError, OSError, release_targets.ReleaseTargetError) as error:
        parser.exit(2, f"macOS release signing failed: {error}\n")
    print(f"signed, notarized, and stapled macOS package: {signed.name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
