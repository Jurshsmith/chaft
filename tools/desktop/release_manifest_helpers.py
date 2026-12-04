"""Validation, receipt parsing, and ELF/evidence helpers for website release export."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tarfile
import tempfile
from typing import Callable, Mapping, Sequence
from urllib.parse import quote, urlparse

import linux_signing_policy as linux_signing
import macos_signing_policy as macos_signing
import release_targets
import unsigned_canary_policy as unsigned_canary

PLATFORMS = release_targets.PLATFORMS
TARGETS = release_targets.TARGET_NAMES
PLATFORM_LABELS = {
    "windows": "Windows",
    "macos": "macOS",
    "linux": "Linux",
}
PACKAGE_SUFFIXES = (
    (".tar.gz", "linux", "linux-tgz", "tar.gz"),
    (".appimage", "linux", "linux-appimage", "appimage"),
    (".tgz", "linux", "linux-tgz", "tgz"),
    (".dmg", "macos", "macos-dmg", "dmg"),
    (".zip", "windows", "windows-zip", "zip"),
    (".msi", "windows", "windows-msi", "msi"),
    (".exe", "windows", "windows-exe", "exe"),
)
SIGNATURE_SUFFIXES = (".sig", ".asc")
METADATA_FILENAMES = {
    target.name: target.metadata_names for target in release_targets.TARGETS
}
METADATA_FILENAMES.update(
    {
        "windows": METADATA_FILENAMES["windows-x86_64"],
        "macos": METADATA_FILENAMES["macos-x86_64"],
        "linux": METADATA_FILENAMES["linux-x86_64"],
    }
)
VERIFICATION_RECEIPT_FILENAMES = {
    target.name: target.verification_receipt_name
    for target in release_targets.TARGETS
}
VERIFICATION_RECEIPT_FILENAMES.update(
    {
        "windows": VERIFICATION_RECEIPT_FILENAMES["windows-x86_64"],
        "macos": VERIFICATION_RECEIPT_FILENAMES["macos-x86_64"],
        "linux": VERIFICATION_RECEIPT_FILENAMES["linux-x86_64"],
    }
)
VERIFICATION_TYPES = {
    "windows": "authenticode",
    "macos": "apple-notarization",
    "linux": "detached-signature",
}
SECURITY_RELEVANT_RECEIPT_FIELDS = (
    "schemaVersion",
    "target",
    "platform",
    "verificationType",
    "status",
    "version",
    "tag",
    "commit",
    "architecture",
    "verificationPolicy",
    "artifacts",
    "signatures",
    "verificationDetails",
)
ALLOWED_SIGNING_STATES = {
    "windows": {"signed", "unsigned-canary"},
    "macos": {"notarized", "unsigned-canary"},
    "linux": {"checksummed", "signed", "unsigned-canary"},
}
STABLE_SIGNING_STATES = {
    "windows": {"signed"},
    "macos": {"notarized"},
    "linux": {"checksummed", "signed"},
}
CANARY_SIGNING_STATE = "unsigned-canary"
CANARY_VERSION = unsigned_canary.CANARY_VERSION
STABLE_VERSION = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
RELEASE_EVIDENCE_FILENAMES = {
    "qtSource": "Chaft-Qt-6.8.4-corresponding-source.zip",
    "qtSourceChecksums": "Chaft-Qt-6.8.4-corresponding-source.zip.sha256",
    "inventory": "chaft-desktop-release-inventory.json",
    "aggregateChecksums": "chaft-desktop-release-SHA256SUMS",
}
CANARY_INVENTORY_SCHEMA = "chaft.desktop.canary-release-assets.v2"
ARCHITECTURE_ALIASES = {
    "amd64": "x86_64",
    "x64": "x86_64",
    "x86-64": "x86_64",
    "x86_64": "x86_64",
    "aarch64": "arm64",
    "arm64": "arm64",
    "universal": "universal",
    "universal2": "universal",
}
SEMANTIC_VERSION = re.compile(
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-(?:(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)"
    r"(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*))?"
    r"(?:\+(?:[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$"
)
COMMIT_PATTERN = re.compile(r"^[0-9a-fA-F]{40,64}$")
SHA256_PATTERN = re.compile(r"^[0-9a-f]{64}$")
AUTHENTICODE_THUMBPRINT_PATTERN = re.compile(r"^(?:[0-9A-F]{40}|[0-9A-F]{64})$")
APPLE_TEAM_ID_PATTERN = re.compile(r"^[A-Z0-9]{10}$")
OPENPGP_FINGERPRINT_PATTERN = re.compile(r"^(?:[0-9A-F]{40}|[0-9A-F]{64})$")
RFC3339_TIMESTAMP = re.compile(
    r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}"
    r"(?:\.\d{1,9})?(?:Z|[+-]\d{2}:\d{2})$"
)
REPOSITORY_PATTERN = re.compile(
    r"^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})/[A-Za-z0-9._-]{1,100}$"
)
MAX_TAR_ENTRIES = 20_000
MAX_TAR_ENTRY_BYTES = 2 * 1024 * 1024 * 1024
MAX_TAR_TOTAL_BYTES = 4 * 1024 * 1024 * 1024
ELF_MACHINE_ARCHITECTURES = {
    62: "x86_64",  # EM_X86_64
    183: "arm64",  # EM_AARCH64
}


class ManifestExportError(ValueError):
    """A release input cannot be represented as an honest published manifest."""


@dataclass(frozen=True)
class Artifact:
    name: str
    package_format: str
    website_format: str
    size_bytes: int
    sha256: str


@dataclass(frozen=True)
class EvidenceFile:
    name: str
    path: Path
    size_bytes: int
    sha256: str
    signature_format: str | None = None


@dataclass(frozen=True)
class PlatformRelease:
    target: str
    platform: str
    architecture: str
    version: str
    commit: str
    source_repository: str
    provenance_architecture: str | None
    artifacts: tuple[Artifact, ...]
    signatures: Mapping[str, EvidenceFile]
    metadata: Mapping[str, EvidenceFile]


@dataclass(frozen=True)
class ValidatedVerificationReceipt:
    evidence: EvidenceFile
    document: Mapping[str, object]


Verifier = Callable[[Path, str, Path, str], None]
TagResolver = Callable[[Path, str], str]


def fail(message: str) -> None:
    raise ManifestExportError(message)


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def evidence_file(path: Path, signature_format: str | None = None) -> EvidenceFile:
    if path.is_symlink():
        fail(f"release evidence must not be a symbolic link: {path}")
    if not path.is_file():
        fail(f"release evidence file not found: {path}")
    size_bytes = path.stat().st_size
    if size_bytes <= 0:
        fail(f"release evidence file is empty: {path.name}")
    return EvidenceFile(
        name=path.name,
        path=path,
        size_bytes=size_bytes,
        sha256=file_sha256(path),
        signature_format=signature_format,
    )


def load_json_object(path: Path, context: str) -> dict[str, object]:
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        fail(f"cannot read {context} {path}: {error}")
    except json.JSONDecodeError as error:
        fail(f"{context} {path.name} is not valid JSON: {error}")
    if not isinstance(value, dict):
        fail(f"{context} {path.name} must contain a JSON object")
    return value


def require_string(record: Mapping[str, object], key: str, context: str) -> str:
    value = record.get(key)
    if not isinstance(value, str) or not value.strip():
        fail(f"{context}.{key} must be a non-empty string")
    return value


def require_aware_timestamp(value: object, context: str) -> datetime:
    if not isinstance(value, str) or RFC3339_TIMESTAMP.fullmatch(value) is None:
        fail(f"{context} must be an RFC 3339 date-time with an explicit timezone")
    try:
        parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        fail(f"{context} is not a valid ISO 8601 timestamp: {value}")
    if parsed.tzinfo is None or parsed.utcoffset() is None:
        fail(f"{context} must include an explicit timezone")
    return parsed


def normalized_timestamp(value: str, context: str) -> str:
    parsed = require_aware_timestamp(value, context).astimezone(timezone.utc)
    return parsed.isoformat(timespec="seconds").replace("+00:00", "Z")


def compare_semantic_versions(left: str, right: str) -> int:
    """Compare SemVer precedence, deliberately ignoring build metadata."""

    def parts(value: str) -> tuple[tuple[int, int, int], tuple[str, ...] | None]:
        if SEMANTIC_VERSION.fullmatch(value) is None:
            fail(f"cannot compare invalid semantic version {value!r}")
        precedence = value.split("+", 1)[0]
        core, separator, prerelease = precedence.partition("-")
        major, minor, patch = (int(item) for item in core.split("."))
        return (major, minor, patch), tuple(prerelease.split(".")) if separator else None

    left_core, left_prerelease = parts(left)
    right_core, right_prerelease = parts(right)
    if left_core != right_core:
        return 1 if left_core > right_core else -1
    if left_prerelease is None or right_prerelease is None:
        if left_prerelease is right_prerelease:
            return 0
        return 1 if left_prerelease is None else -1

    for left_identifier, right_identifier in zip(left_prerelease, right_prerelease):
        if left_identifier == right_identifier:
            continue
        left_numeric = left_identifier.isdigit()
        right_numeric = right_identifier.isdigit()
        if left_numeric and right_numeric:
            return 1 if int(left_identifier) > int(right_identifier) else -1
        if left_numeric != right_numeric:
            return -1 if left_numeric else 1
        return 1 if left_identifier > right_identifier else -1
    if len(left_prerelease) == len(right_prerelease):
        return 0
    return 1 if len(left_prerelease) > len(right_prerelease) else -1


def normalize_architecture(value: str, platform: str) -> str:
    normalized = ARCHITECTURE_ALIASES.get(value.strip().lower())
    if normalized is None:
        allowed = ", ".join(sorted(ARCHITECTURE_ALIASES))
        fail(f"unsupported {platform} architecture {value!r}; expected one of: {allowed}")
    if normalized == "universal" and platform != "macos":
        fail("universal architecture is supported only for macOS packages")
    return normalized


def elf_architecture_from_header(header: bytes, context: str) -> str:
    if len(header) < 20 or header[:4] != b"\x7fELF":
        fail(f"ELF payload has an invalid header: {context}")
    encoding = header[5]
    if encoding == 1:
        machine = struct.unpack_from("<H", header, 18)[0]
    elif encoding == 2:
        machine = struct.unpack_from(">H", header, 18)[0]
    else:
        fail(f"ELF payload has an invalid byte order: {context}")
    architecture = ELF_MACHINE_ARCHITECTURES.get(machine)
    if architecture is None:
        fail(f"ELF payload {context} uses unsupported machine {machine}")
    return architecture


def elf_file_architecture(path: Path) -> str:
    try:
        with path.open("rb") as handle:
            return elf_architecture_from_header(handle.read(20), path.name)
    except OSError as error:
        fail(f"could not read ELF payload {path.name}: {error}")


def tar_elf_architectures(
    path: Path,
    *,
    max_entries: int = MAX_TAR_ENTRIES,
    max_entry_bytes: int = MAX_TAR_ENTRY_BYTES,
    max_total_bytes: int = MAX_TAR_TOTAL_BYTES,
) -> list[str]:
    """Inspect every ELF payload without extracting an untrusted Linux archive."""

    architectures: list[str] = []
    seen: set[str] = set()
    entry_count = 0
    total_bytes = 0
    try:
        archive_context = tarfile.open(path, mode="r:gz")
    except (OSError, tarfile.TarError) as error:
        fail(
            f"Linux package is not a valid gzip-compressed tar archive "
            f"({path.name}): {error}"
        )
    with archive_context as archive:
        try:
            for member in archive:
                entry_count += 1
                if entry_count > max_entries:
                    fail(f"Linux archive {path.name} has too many entries")
                normalized_name = member.name.replace("\\", "/")
                comparable = (
                    normalized_name[:-1]
                    if normalized_name.endswith("/")
                    else normalized_name
                )
                parts = comparable.split("/")
                if (
                    not normalized_name
                    or normalized_name.startswith("/")
                    or re.match(r"^[A-Za-z]:", normalized_name)
                    or any(part in {"", ".", ".."} for part in parts)
                ):
                    fail(
                        f"Linux archive {path.name} contains unsafe entry "
                        f"{member.name!r}"
                    )
                folded = normalized_name.casefold().rstrip("/")
                if folded in seen:
                    fail(
                        f"Linux archive {path.name} contains duplicate entry "
                        f"{member.name!r}"
                    )
                seen.add(folded)
                if member.isdev() or member.isfifo():
                    fail(
                        f"Linux archive {path.name} contains special entry "
                        f"{member.name!r}"
                    )
                if not member.isfile():
                    continue
                if member.size < 0 or member.size > max_entry_bytes:
                    fail(
                        f"Linux archive {path.name} entry is too large: {member.name}"
                    )
                total_bytes += member.size
                if total_bytes > max_total_bytes:
                    fail(
                        f"Linux archive {path.name} expands beyond the verification limit"
                    )
                handle = archive.extractfile(member)
                if handle is None:
                    fail(f"Linux archive payload could not be read: {member.name}")
                with handle:
                    header = handle.read(20)
                if header.startswith(b"\x7fELF"):
                    architectures.append(
                        elf_architecture_from_header(
                            header, f"{path.name}:{member.name}"
                        )
                    )
        except (OSError, tarfile.TarError) as error:
            fail(f"could not inspect Linux archive {path.name}: {error}")
    if not architectures:
        fail(f"Linux archive contains no ELF payload: {path.name}")
    return architectures


def linux_package_architectures(path: Path) -> list[str]:
    lowered = path.name.lower()
    if lowered.endswith(".appimage"):
        return [elf_file_architecture(path)]
    if lowered.endswith((".tar.gz", ".tgz")):
        return tar_elf_architectures(path)
    fail(f"unsupported Linux package format for architecture inspection: {path.name}")


def verify_linux_package_architectures(
    package_dir: Path,
    artifacts: Sequence[Artifact],
    expected_architecture: str,
) -> None:
    """Bind an unsigned Linux release claim to its actual package payloads."""

    release_architectures: set[str] = set()
    for artifact in artifacts:
        observed = set(linux_package_architectures(package_dir / artifact.name))
        if len(observed) != 1:
            fail(
                f"Linux package {artifact.name} contains mixed payload architectures: "
                + ", ".join(sorted(observed))
            )
        actual = next(iter(observed))
        if actual != expected_architecture:
            fail(
                f"Linux package {artifact.name} payload architecture is {actual}, "
                f"not the requested {expected_architecture}"
            )
        release_architectures.add(actual)
    if release_architectures != {expected_architecture}:
        fail("Linux package set does not establish the requested payload architecture")


def normalize_publisher_identity(value: str, platform: str) -> str:
    normalized = re.sub(r"\s+", "", value).upper()
    if platform == "windows":
        if AUTHENTICODE_THUMBPRINT_PATTERN.fullmatch(normalized) is None:
            fail("Windows publisher identity must be a 40- or 64-hex certificate thumbprint")
    elif platform == "macos":
        if APPLE_TEAM_ID_PATTERN.fullmatch(normalized) is None:
            fail("macOS publisher identity must be a 10-character Apple Developer Team ID")
    elif OPENPGP_FINGERPRINT_PATTERN.fullmatch(normalized) is None:
        fail("Linux publisher identity must be a 40- or 64-hex OpenPGP fingerprint")
    return normalized


def package_description(name: str) -> tuple[str, str, str] | None:
    lowered = name.lower()
    for suffix, platform, package_format, website_format in PACKAGE_SUFFIXES:
        if lowered.endswith(suffix):
            return platform, package_format, website_format
    return None


def signature_description(name: str) -> tuple[str, str] | None:
    lowered = name.lower()
    for suffix in SIGNATURE_SUFFIXES:
        if lowered.endswith(suffix):
            return name[: -len(suffix)], suffix[1:]
    return None


def filename_contains_version(filename: str, version: str) -> bool:
    escaped = re.escape(version)
    return re.search(rf"(?:^|[^0-9A-Za-z]){escaped}(?:$|[^0-9A-Za-z])", filename) is not None


def parse_checksums(path: Path) -> dict[str, str]:
    rows: dict[str, str] = {}
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except OSError as error:
        fail(f"cannot read checksum evidence {path}: {error}")
    for line_number, line in enumerate(lines, 1):
        if not line.strip():
            continue
        match = re.fullmatch(r"([0-9a-f]{64})  ([^/\\\r\n]+)", line)
        if match is None:
            fail(f"invalid {path.name} line {line_number}: {line!r}")
        digest, name = match.groups()
        if name in rows:
            fail(f"duplicate {path.name} row for {name}")
        rows[name] = digest
    if not rows:
        fail(f"{path.name} must contain at least one artifact checksum")
    return rows


def normalize_github_repository(value: str) -> str | None:
    candidate = value.strip()
    if not candidate:
        return None
    if candidate.startswith("git@github.com:"):
        candidate = candidate[len("git@github.com:") :]
    elif "://" in candidate:
        parsed = urlparse(candidate)
        if (parsed.hostname or "").lower() != "github.com":
            return None
        candidate = parsed.path.lstrip("/")
    elif candidate.lower().startswith("github.com/"):
        candidate = candidate[len("github.com/") :]
    if candidate.endswith(".git"):
        candidate = candidate[:-4]
    candidate = candidate.strip("/")
    return candidate if REPOSITORY_PATTERN.fullmatch(candidate) else None


def validate_repository(value: str) -> str:
    if not REPOSITORY_PATTERN.fullmatch(value) or value.endswith(".git"):
        fail("repository must be a GitHub OWNER/REPOSITORY slug")
    return value


def resolve_git_tag_commit(source_root: Path, tag: str) -> str:
    completed = subprocess.run(
        [
            "git",
            "-C",
            str(source_root),
            "rev-parse",
            "--verify",
            f"refs/tags/{tag}^{{commit}}",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if completed.returncode != 0:
        detail = (completed.stderr or completed.stdout).strip()
        suffix = f": {detail}" if detail else ""
        fail(f"cannot resolve Git release tag {tag!r} in source root{suffix}")
    commit = completed.stdout.strip().lower()
    if COMMIT_PATTERN.fullmatch(commit) is None:
        fail(f"Git release tag {tag!r} resolved to an invalid commit revision")
    return commit


def official_verifier(
    package_dir: Path,
    target: str,
    source_root: Path,
    expected_commit: str,
) -> None:
    verifier = Path(__file__).with_name("verify-release-metadata.py")
    command = [
        sys.executable,
        str(verifier),
        "release",
        "--package-dir",
        str(package_dir),
        "--target",
        target,
        "--require-clean",
        "--source-root",
        str(source_root),
        "--expected-commit",
        expected_commit,
    ]
    completed = subprocess.run(
        command,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if completed.returncode != 0:
        detail = (completed.stderr or completed.stdout).strip()
        suffix = f": {detail}" if detail else ""
        fail(f"{target} package metadata verification failed{suffix}")


def release_asset_url(repository: str, tag: str, filename: str) -> str:
    return (
        f"https://github.com/{repository}/releases/download/"
        f"{quote(tag, safe='')}/{quote(filename, safe='')}"
    )


def evidence_json(file: EvidenceFile, repository: str, tag: str) -> dict[str, object]:
    value: dict[str, object] = {
        "filename": file.name,
        "url": release_asset_url(repository, tag, file.name),
        "sizeBytes": file.size_bytes,
        "sha256": file.sha256,
    }
    if file.signature_format is not None:
        value["format"] = file.signature_format
    return value


def require_plain_filename(value: object, context: str) -> str:
    if not isinstance(value, str) or not value:
        fail(f"{context} must be a non-empty filename")
    if Path(value).name != value or "/" in value or "\\" in value:
        fail(f"{context} must be a plain filename")
    return value


def validate_verification_details(
    receipt: Mapping[str, object],
    context: str,
    platform_release: PlatformRelease,
    expected_architecture: str,
    expected_publisher_identity: str,
    policy: Mapping[str, object],
    signature_claims: Mapping[str, Mapping[str, str]],
) -> None:
    raw_details = receipt.get("verificationDetails")
    if not isinstance(raw_details, list) or not raw_details:
        fail(f"{context}.verificationDetails must be a non-empty array")

    detail_rows: dict[str, Mapping[str, object]] = {}
    for index, value in enumerate(raw_details):
        row_context = f"{context}.verificationDetails[{index}]"
        if not isinstance(value, dict):
            fail(f"{row_context} must be an object")
        filename = require_plain_filename(value.get("filename"), f"{row_context}.filename")
        if filename in detail_rows:
            fail(f"{context} has duplicate native verification details for {filename}")
        architecture = require_string(value, "architecture", row_context)
        if (
            normalize_architecture(architecture, platform_release.platform)
            != expected_architecture
        ):
            fail(f"{row_context}.architecture does not match the requested architecture")
        detail_rows[filename] = value

    expected_packages = {artifact.name for artifact in platform_release.artifacts}
    if set(detail_rows) != expected_packages:
        fail(f"{context}.verificationDetails does not cover the exact package set")

    if platform_release.platform == "windows":
        expected_algorithm = (
            "sha1" if len(expected_publisher_identity) == 40 else "sha256"
        )
        for filename, row in detail_rows.items():
            payloads = row.get("verifiedPayloads")
            row_context = f"{context}.verificationDetails[{filename}]"
            if not isinstance(payloads, list) or not payloads:
                fail(f"{row_context}.verifiedPayloads must be a non-empty array")
            for index, value in enumerate(payloads):
                payload_context = f"{row_context}.verifiedPayloads[{index}]"
                if not isinstance(value, dict):
                    fail(f"{payload_context} must be an object")
                require_string(value, "payload", payload_context)
                require_string(value, "signatureType", payload_context)
                thumbprint = require_string(value, "signerThumbprint", payload_context)
                if normalize_publisher_identity(thumbprint, "windows") != (
                    expected_publisher_identity
                ):
                    fail(f"{payload_context}.signerThumbprint does not match release policy")
                if value.get("signerThumbprintAlgorithm") != expected_algorithm:
                    fail(
                        f"{payload_context}.signerThumbprintAlgorithm must be "
                        f"{expected_algorithm}"
                    )
                certificate_sha1 = require_string(
                    value, "signerCertificateSha1", payload_context
                ).upper()
                certificate_sha256 = require_string(
                    value, "signerCertificateSha256", payload_context
                ).upper()
                if re.fullmatch(r"[0-9A-F]{40}", certificate_sha1) is None:
                    fail(f"{payload_context}.signerCertificateSha1 is invalid")
                if re.fullmatch(r"[0-9A-F]{64}", certificate_sha256) is None:
                    fail(f"{payload_context}.signerCertificateSha256 is invalid")
                expected_certificate = (
                    certificate_sha1
                    if expected_algorithm == "sha1"
                    else certificate_sha256
                )
                if expected_certificate != expected_publisher_identity:
                    fail(f"{payload_context} signer certificate does not match release policy")
                payload_architecture = value.get("architecture")
                if payload_architecture is not None:
                    if not isinstance(payload_architecture, str) or (
                        normalize_architecture(payload_architecture, "windows")
                        != expected_architecture
                    ):
                        fail(
                            f"{payload_context}.architecture does not match the requested "
                            "architecture"
                        )
                if "msiTemplate" in value:
                    require_string(value, "msiTemplate", payload_context)
    elif platform_release.platform == "macos":
        for filename, row in detail_rows.items():
            row_context = f"{context}.verificationDetails[{filename}]"
            team_identifier = require_string(row, "teamIdentifier", row_context)
            if normalize_publisher_identity(team_identifier, "macos") != (
                expected_publisher_identity
            ):
                fail(f"{row_context}.teamIdentifier does not match release policy")
            applications = row.get("verifiedApplications")
            if not isinstance(applications, list) or not applications:
                fail(f"{row_context}.verifiedApplications must be a non-empty array")
            for index, value in enumerate(applications):
                application_context = f"{row_context}.verifiedApplications[{index}]"
                if not isinstance(value, dict):
                    fail(f"{application_context} must be an object")
                require_string(value, "application", application_context)
                require_string(value, "executable", application_context)
                application_architecture = require_string(
                    value, "architecture", application_context
                )
                if normalize_architecture(application_architecture, "macos") != (
                    expected_architecture
                ):
                    fail(
                        f"{application_context}.architecture does not match the requested "
                        "architecture"
                    )
                application_team = require_string(
                    value, "teamIdentifier", application_context
                )
                if normalize_publisher_identity(application_team, "macos") != (
                    expected_publisher_identity
                ):
                    fail(
                        f"{application_context}.teamIdentifier does not match release policy"
                    )
    else:
        trusted_keyring = policy["trustedKeyring"]
        assert isinstance(trusted_keyring, dict)
        for filename, row in detail_rows.items():
            row_context = f"{context}.verificationDetails[{filename}]"
            raw_signature = row.get("signature")
            if not isinstance(raw_signature, dict):
                fail(f"{row_context}.signature must be an object")
            signature_claim = signature_claims.get(filename)
            if signature_claim is None:
                fail(f"{row_context}.signature is not bound to detached-signature evidence")
            for key in (
                "filename",
                "sha256",
                "signerFingerprint",
                "trustedFingerprint",
            ):
                value = require_string(raw_signature, key, f"{row_context}.signature")
                if value.upper() != signature_claim[key].upper():
                    fail(f"{row_context}.signature.{key} is incoherent")
            detail_keyring = raw_signature.get("trustedKeyring")
            if not isinstance(detail_keyring, dict) or detail_keyring != trusted_keyring:
                fail(f"{row_context}.signature.trustedKeyring is incoherent")


def read_verification_receipt(
    path: Path,
    platform_release: PlatformRelease,
    expected_tag: str,
    expected_type: str,
    expected_architecture: str,
    expected_publisher_identity: str,
    receipt_role: str = "public",
) -> ValidatedVerificationReceipt:
    expected_name = VERIFICATION_RECEIPT_FILENAMES[platform_release.target]
    if path.name != expected_name:
        fail(
            f"{platform_release.target} {receipt_role} verification receipt must be "
            f"named {expected_name}"
        )
    receipt_file = evidence_file(path)
    context = f"{platform_release.target} {receipt_role} verification receipt"
    receipt = load_json_object(path, context)
    if receipt.get("schemaVersion") != "chaft.desktop.platform-verification.v2":
        fail(f"{context} schemaVersion is unsupported")
    if receipt.get("target") != platform_release.target:
        fail(f"{context} target is incoherent")
    if receipt.get("platform") != platform_release.platform:
        fail(f"{context} platform is incoherent")
    if receipt.get("verificationType") != expected_type:
        fail(f"{context} verificationType must be {expected_type!r}")
    if receipt.get("status") != "verified":
        fail(f"{context} status must be 'verified'")
    if receipt.get("version") != platform_release.version:
        fail(f"{context} version does not match package provenance")
    if receipt.get("tag") != expected_tag:
        fail(f"{context} tag does not match the requested release tag")
    receipt_architecture = require_string(receipt, "architecture", context)
    if (
        normalize_architecture(receipt_architecture, platform_release.platform)
        != expected_architecture
    ):
        fail(f"{context} architecture does not match the requested architecture")
    receipt_commit = require_string(receipt, "commit", context)
    if receipt_commit.lower() != platform_release.commit:
        fail(f"{context} commit does not match package provenance")
    require_aware_timestamp(receipt.get("verifiedAt"), f"{context}.verifiedAt")
    verifier = receipt.get("verifier")
    if not isinstance(verifier, dict):
        fail(f"{context}.verifier must be an object")
    require_string(verifier, "name", f"{context}.verifier")
    require_string(verifier, "version", f"{context}.verifier")
    receipt_generator = receipt.get("receiptGenerator")
    if not isinstance(receipt_generator, dict):
        fail(f"{context}.receiptGenerator must be an object")
    require_string(receipt_generator, "name", f"{context}.receiptGenerator")
    require_string(receipt_generator, "version", f"{context}.receiptGenerator")

    policy = receipt.get("verificationPolicy")
    if not isinstance(policy, dict):
        fail(f"{context}.verificationPolicy must be an object")
    publisher_identity = policy.get("publisherIdentity")
    if not isinstance(publisher_identity, dict):
        fail(f"{context}.verificationPolicy.publisherIdentity must be an object")
    expected_identity_type = {
        "windows": "authenticode-signer-certificate-thumbprint",
        "macos": "apple-developer-team-id",
        "linux": "openpgp-primary-key-fingerprint",
    }[platform_release.platform]
    if publisher_identity.get("type") != expected_identity_type:
        fail(f"{context} publisher identity type must be {expected_identity_type!r}")
    receipt_identity = require_string(
        publisher_identity, "value", f"{context}.verificationPolicy.publisherIdentity"
    )
    if normalize_publisher_identity(receipt_identity, platform_release.platform) != (
        expected_publisher_identity
    ):
        fail(f"{context} publisher identity does not match the protected release policy")
    if platform_release.platform == "windows":
        expected_algorithm = "sha1" if len(expected_publisher_identity) == 40 else "sha256"
        if publisher_identity.get("algorithm") != expected_algorithm:
            fail(f"{context} Authenticode thumbprint algorithm must be {expected_algorithm}")
    if platform_release.platform == "linux":
        trusted_keyring = policy.get("trustedKeyring")
        if not isinstance(trusted_keyring, dict):
            fail(f"{context}.verificationPolicy.trustedKeyring must be an object")
        require_plain_filename(
            trusted_keyring.get("filename"),
            f"{context}.verificationPolicy.trustedKeyring.filename",
        )
        keyring_digest = require_string(
            trusted_keyring, "sha256", f"{context}.verificationPolicy.trustedKeyring"
        )
        if SHA256_PATTERN.fullmatch(keyring_digest) is None:
            fail(f"{context} trusted keyring SHA-256 is invalid")

    rows = receipt.get("artifacts")
    if not isinstance(rows, list) or not rows:
        fail(f"{context}.artifacts must be a non-empty array")
    actual: dict[str, str] = {}
    for index, value in enumerate(rows):
        if not isinstance(value, dict):
            fail(f"{context}.artifacts[{index}] must be an object")
        name = require_plain_filename(
            value.get("filename"), f"{context}.artifacts[{index}].filename"
        )
        digest = require_string(value, "sha256", f"{context}.artifacts[{index}]")
        if SHA256_PATTERN.fullmatch(digest) is None:
            fail(f"{context}.artifacts[{index}].sha256 is invalid")
        if name in actual:
            fail(f"{context} has duplicate artifact receipt for {name}")
        actual[name] = digest
    expected = {
        artifact.name: artifact.sha256 for artifact in platform_release.artifacts
    }
    if actual != expected:
        fail(f"{context} does not cover the exact verified package set")

    raw_signatures = receipt.get("signatures")
    if not isinstance(raw_signatures, list):
        fail(f"{context}.signatures must be an array")
    signature_claims: dict[str, Mapping[str, str]] = {}
    if platform_release.platform != "linux":
        if raw_signatures:
            fail(f"{context}.signatures must be empty for embedded-signature platforms")
    else:
        actual_signatures: dict[str, tuple[str, str]] = {}
        for index, value in enumerate(raw_signatures):
            row_context = f"{context}.signatures[{index}]"
            if not isinstance(value, dict):
                fail(f"{row_context} must be an object")
            filename = require_plain_filename(value.get("filename"), f"{row_context}.filename")
            signed_artifact = require_plain_filename(
                value.get("signedArtifact"), f"{row_context}.signedArtifact"
            )
            digest = require_string(value, "sha256", row_context)
            signer = require_string(value, "signerFingerprint", row_context).upper()
            trusted = require_string(value, "trustedFingerprint", row_context).upper()
            if SHA256_PATTERN.fullmatch(digest) is None:
                fail(f"{row_context}.sha256 is invalid")
            if OPENPGP_FINGERPRINT_PATTERN.fullmatch(signer) is None:
                fail(f"{row_context}.signerFingerprint is invalid")
            if trusted != expected_publisher_identity:
                fail(f"{row_context}.trustedFingerprint does not match release policy")
            if signed_artifact in actual_signatures:
                fail(f"{context} has duplicate signature evidence for {signed_artifact}")
            actual_signatures[signed_artifact] = (filename, digest)
            signature_claims[signed_artifact] = {
                "filename": filename,
                "sha256": digest,
                "signerFingerprint": signer,
                "trustedFingerprint": trusted,
            }
        expected_signatures = {
            signed_artifact: (signature.name, signature.sha256)
            for signed_artifact, signature in platform_release.signatures.items()
        }
        if actual_signatures != expected_signatures:
            fail(f"{context} does not bind the exact detached-signature set")
    validate_verification_details(
        receipt,
        context,
        platform_release,
        expected_architecture,
        expected_publisher_identity,
        policy,
        signature_claims,
    )
    return ValidatedVerificationReceipt(receipt_file, receipt)


def require_matching_security_claims(
    public: ValidatedVerificationReceipt,
    trusted: ValidatedVerificationReceipt,
    platform: str,
) -> None:
    for field in SECURITY_RELEVANT_RECEIPT_FIELDS:
        if public.document.get(field) != trusted.document.get(field):
            fail(
                f"{platform} public verification receipt security-relevant claim "
                f"{field!r} does not match the trusted native verification receipt"
            )


def read_unsigned_canary_receipt(
    path: Path,
    platform_release: PlatformRelease,
    *,
    repository: str,
    tag: str,
    expected_architecture: str,
) -> ValidatedVerificationReceipt:
    expected_name = unsigned_canary.RECEIPT_FILENAMES[platform_release.target]
    if path.name != expected_name:
        fail(
            f"{platform_release.target} unsigned-canary receipt must be named "
            f"{expected_name}"
        )
    if len(platform_release.artifacts) != 1:
        fail(
            f"{platform_release.platform} unsigned canary must contain exactly "
            "one installable package"
        )
    if platform_release.signatures:
        fail(
            f"{platform_release.platform} unsigned canary must not include "
            "detached signatures"
        )
    evidence = evidence_file(path)
    receipt = load_json_object(path, f"{platform_release.platform} unsigned-canary receipt")
    package = platform_release.artifacts[0]
    try:
        unsigned_canary.validate_receipt_document(
            receipt,
            expected_target=platform_release.target,
            expected_platform=platform_release.platform,
            expected_package=unsigned_canary.FileFingerprint(
                filename=package.name,
                size_bytes=package.size_bytes,
                sha256=package.sha256,
            ),
            expected_version=platform_release.version,
            expected_tag=tag,
            expected_commit=platform_release.commit,
            expected_repository=repository,
        )
    except unsigned_canary.UnsignedCanaryPolicyError as error:
        fail(
            f"{platform_release.platform} unsigned-canary receipt is invalid: "
            f"{error}"
        )
    if receipt.get("architecture") != expected_architecture:
        fail(
            f"{platform_release.platform} unsigned-canary receipt architecture "
            "does not match the requested architecture"
        )
    return ValidatedVerificationReceipt(evidence=evidence, document=receipt)


def validate_signing_state(platform: str, state: str, channel: str) -> None:
    if channel == "canary":
        allowed_canary = {CANARY_SIGNING_STATE}
        if platform == "linux":
            allowed_canary.add("signed")
        elif platform == "macos":
            allowed_canary.add("notarized")
        if state not in allowed_canary:
            fail(
                f"{platform} canary signing state must be "
                f"{CANARY_SIGNING_STATE!r}"
            )
        return
    if state not in STABLE_SIGNING_STATES[platform]:
        allowed = ", ".join(sorted(STABLE_SIGNING_STATES[platform]))
        fail(f"{platform} stable signing state must be one of: {allowed}")


def atomic_write_json(path: Path, value: Mapping[str, object]) -> None:
    path = path.resolve()
    path.parent.mkdir(parents=True, exist_ok=True)
    descriptor, temporary_name = tempfile.mkstemp(
        dir=path.parent,
        prefix=f".{path.name}.",
        suffix=".tmp",
        text=True,
    )
    temporary_path = Path(temporary_name)
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
            json.dump(value, handle, indent=2, ensure_ascii=False)
            handle.write("\n")
            handle.flush()
            os.fsync(handle.fileno())
        os.chmod(temporary_path, 0o644)
        os.replace(temporary_path, path)
        try:
            directory_descriptor = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
        except (AttributeError, OSError):
            return
        try:
            os.fsync(directory_descriptor)
        finally:
            os.close(directory_descriptor)
    finally:
        if temporary_path.exists():
            temporary_path.unlink()


def expected_canary_inventory_status(
    *,
    signed_linux: bool,
    notarized_macos: bool,
) -> tuple[str, str]:
    if signed_linux and notarized_macos:
        return "signed-canary", macos_signing.WARNING
    if notarized_macos:
        return "macos-notarized-canary", macos_signing.WARNING
    if signed_linux:
        return "linux-signed-canary", linux_signing.WARNING
    return CANARY_SIGNING_STATE, unsigned_canary.WARNING
