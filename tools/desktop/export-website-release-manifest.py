#!/usr/bin/env python3
"""Export verified desktop packages as the website's published release manifest.

The platform-specific metadata verifier remains the authority for package-directory
shape, SBOM, provenance, and checksum coherence. This exporter invokes it for every
selected target, then hashes the package files again when building the website manifest.

Native signing and notarization cannot be re-verified portably by this script. A
published Windows or macOS signed/notarized status therefore requires both the
immutable public platform-verification receipt and a trusted receipt produced by an
independent native rerun. Linux may be published as ``checksummed``; claiming
``signed`` requires the same two-receipt binding.
"""

from __future__ import annotations

import argparse
import os
from pathlib import Path
from typing import Mapping, Sequence
from urllib.parse import quote

import linux_signing_policy as linux_signing
import macos_signing_policy as macos_signing
import release_manifest_helpers as helpers
import release_targets
import unsigned_canary_policy as unsigned_canary

# Re-export helper symbols for callers and unit tests.
from release_manifest_helpers import (  # noqa: F401
    ALLOWED_SIGNING_STATES,
    APPLE_TEAM_ID_PATTERN,
    ARCHITECTURE_ALIASES,
    AUTHENTICODE_THUMBPRINT_PATTERN,
    Artifact,
    CANARY_INVENTORY_SCHEMA,
    CANARY_SIGNING_STATE,
    CANARY_VERSION,
    COMMIT_PATTERN,
    ELF_MACHINE_ARCHITECTURES,
    EvidenceFile,
    MAX_TAR_ENTRIES,
    MAX_TAR_ENTRY_BYTES,
    MAX_TAR_TOTAL_BYTES,
    METADATA_FILENAMES,
    ManifestExportError,
    OPENPGP_FINGERPRINT_PATTERN,
    PACKAGE_SUFFIXES,
    PLATFORMS,
    PLATFORM_LABELS,
    PlatformRelease,
    RELEASE_EVIDENCE_FILENAMES,
    REPOSITORY_PATTERN,
    RFC3339_TIMESTAMP,
    SECURITY_RELEVANT_RECEIPT_FIELDS,
    SEMANTIC_VERSION,
    SHA256_PATTERN,
    SIGNATURE_SUFFIXES,
    STABLE_SIGNING_STATES,
    STABLE_VERSION,
    TARGETS,
    TagResolver,
    VERIFICATION_RECEIPT_FILENAMES,
    VERIFICATION_TYPES,
    ValidatedVerificationReceipt,
    Verifier,
    atomic_write_json,
    compare_semantic_versions,
    elf_architecture_from_header,
    elf_file_architecture,
    evidence_file,
    evidence_json,
    expected_canary_inventory_status,
    fail,
    file_sha256,
    filename_contains_version,
    load_json_object,
    normalize_architecture,
    normalize_github_repository,
    normalize_publisher_identity,
    normalized_timestamp,
    official_verifier,
    package_description,
    parse_checksums,
    read_unsigned_canary_receipt,
    read_verification_receipt,
    release_asset_url,
    require_aware_timestamp,
    require_matching_security_claims,
    require_plain_filename,
    require_string,
    resolve_git_tag_commit,
    signature_description,
    validate_repository,
    validate_signing_state,
    validate_verification_details,
)


def tar_elf_architectures(path: Path) -> list[str]:
    return helpers.tar_elf_architectures(
        path,
        max_entries=MAX_TAR_ENTRIES,
        max_entry_bytes=MAX_TAR_ENTRY_BYTES,
        max_total_bytes=MAX_TAR_TOTAL_BYTES,
    )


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


def _artifact_row_map(
    provenance: Mapping[str, object], platform: str
) -> dict[str, dict[str, object]]:
    rows = provenance.get("artifacts")
    if not isinstance(rows, list) or not rows:
        fail(f"{platform} provenance.artifacts must be a non-empty array")
    result: dict[str, dict[str, object]] = {}
    for index, value in enumerate(rows):
        if not isinstance(value, dict):
            fail(f"{platform} provenance.artifacts[{index}] must be an object")
        name = require_string(value, "name", f"{platform} provenance.artifacts[{index}]")
        if Path(name).name != name or "/" in name or "\\" in name:
            fail(f"{platform} provenance artifact name must be a filename: {name}")
        if name in result:
            fail(f"duplicate {platform} provenance artifact row for {name}")
        result[name] = value
    return result


def read_platform_release(
    package_dir: Path,
    target_name: str,
    source_root: Path,
    expected_commit: str,
    verifier: Verifier = official_verifier,
) -> PlatformRelease:
    try:
        target = release_targets.TARGET_BY_NAME[target_name]
    except KeyError:
        fail(f"unsupported release target: {target_name}")
    platform = target.platform
    context = target.name
    package_dir = package_dir.resolve()
    verifier(package_dir, target.name, source_root, expected_commit)
    if not package_dir.is_dir():
        fail(f"{context} package directory not found: {package_dir}")
    unexpected_directories = sorted(path.name for path in package_dir.iterdir() if path.is_dir())
    if unexpected_directories:
        fail(
            f"{context} package directory contains unexpected directories: "
            + ", ".join(unexpected_directories)
        )

    names = METADATA_FILENAMES[target.name]
    paths = {kind: package_dir / filename for kind, filename in names.items()}
    metadata = {kind: evidence_file(path) for kind, path in paths.items()}
    checksums = parse_checksums(paths["checksums"])
    provenance = load_json_object(paths["provenance"], f"{context} provenance")

    if provenance.get("schemaVersion") != "chaft.desktop.provenance.v2":
        fail(f"{context} provenance schemaVersion is unsupported")
    if provenance.get("profile") != "release":
        fail(f"{platform} provenance profile must be 'release'")
    if provenance.get("packageTarget") != target.name:
        fail(f"{context} provenance packageTarget does not match its directory")
    if provenance.get("packagePlatform") != platform:
        fail(f"{context} provenance packagePlatform does not match its directory")
    if provenance.get("packageArchitecture") != target.architecture:
        fail(
            f"{context} provenance packageArchitecture does not match "
            "its directory"
        )

    version = require_string(provenance, "version", f"{platform} provenance")
    if SEMANTIC_VERSION.fullmatch(version) is None:
        fail(f"{platform} provenance version is not semantic: {version}")
    source = provenance.get("source")
    if not isinstance(source, dict):
        fail(f"{platform} provenance.source must be an object")
    commit = require_string(source, "commit", f"{platform} provenance.source")
    if COMMIT_PATTERN.fullmatch(commit) is None:
        fail(f"{platform} provenance source commit is not a 40-to-64 character hex revision")
    source_repository = require_string(source, "repository", f"{platform} provenance.source")
    if normalize_github_repository(source_repository) is None:
        fail(f"{platform} provenance source repository is not a GitHub repository")
    build_platform = provenance.get("platform")
    provenance_architecture = None
    if isinstance(build_platform, dict):
        machine = build_platform.get("machine")
        if isinstance(machine, str) and machine.strip():
            provenance_architecture = ARCHITECTURE_ALIASES.get(machine.strip().lower())

    if provenance_architecture != target.architecture:
        fail(
            f"{context} provenance host architecture does not match "
            f"native target {target.architecture}"
        )

    rows = _artifact_row_map(provenance, context)
    if set(rows) != set(checksums):
        missing = sorted(set(rows) - set(checksums))
        extra = sorted(set(checksums) - set(rows))
        details = []
        if missing:
            details.append("missing checksums: " + ", ".join(missing))
        if extra:
            details.append("extra checksums: " + ", ".join(extra))
        fail(f"{context} provenance/checksum artifact sets differ ({'; '.join(details)})")

    artifacts: list[Artifact] = []
    signatures: dict[str, EvidenceFile] = {}
    allowed_names = set(names.values()) | set(rows)
    actual_files = {path.name for path in package_dir.iterdir() if path.is_file()}
    if actual_files != allowed_names:
        unexpected = sorted(actual_files - allowed_names)
        missing = sorted(allowed_names - actual_files)
        details = []
        if unexpected:
            details.append("unexpected files: " + ", ".join(unexpected))
        if missing:
            details.append("missing files: " + ", ".join(missing))
        fail(f"{context} package directory shape changed ({'; '.join(details)})")

    for name, row in rows.items():
        path = package_dir / name
        if path.is_symlink():
            fail(f"{context} release artifact must not be a symbolic link: {name}")
        size_bytes = path.stat().st_size
        if size_bytes <= 0:
            fail(f"{context} release artifact is empty: {name}")
        actual_sha256 = file_sha256(path)
        row_sha256 = row.get("sha256")
        row_size = row.get("sizeBytes")
        if row_sha256 != actual_sha256 or checksums[name] != actual_sha256:
            fail(f"{context} verified metadata is stale for {name}")
        if not isinstance(row_size, int) or isinstance(row_size, bool) or row_size != size_bytes:
            fail(f"{context} provenance sizeBytes is stale for {name}")

        package = package_description(name)
        signature = signature_description(name)
        if package is not None:
            artifact_platform, package_format, website_format = package
            if artifact_platform != platform:
                fail(f"{context} directory contains package for {artifact_platform}: {name}")
            if row.get("packageFormat") != package_format:
                fail(f"{context} provenance packageFormat is incoherent for {name}")
            if not filename_contains_version(name, version):
                fail(f"{context} package filename does not contain version {version}: {name}")
            if name != target.package_name(version):
                fail(
                    f"{context} package must be exactly "
                    f"{target.package_name(version)}, got {name}"
                )
            artifacts.append(
                Artifact(
                    name=name,
                    package_format=package_format,
                    website_format=website_format,
                    size_bytes=size_bytes,
                    sha256=actual_sha256,
                )
            )
        elif signature is not None:
            signed_artifact, signature_format = signature
            if row.get("packageFormat") != "detached-signature":
                fail(f"{context} provenance signature packageFormat is incoherent for {name}")
            if row.get("signedArtifact") != signed_artifact:
                fail(f"{context} provenance signedArtifact is incoherent for {name}")
            if row.get("signatureFormat") != signature_format:
                fail(f"{context} provenance signatureFormat is incoherent for {name}")
            if signed_artifact in signatures:
                fail(f"multiple detached signatures found for {signed_artifact}")
            signatures[signed_artifact] = EvidenceFile(
                name=name,
                path=path,
                size_bytes=size_bytes,
                sha256=actual_sha256,
                signature_format=signature_format,
            )
        else:
            fail(f"{context} provenance contains an unsupported artifact: {name}")

    if not artifacts:
        fail(f"{context} package directory contains no installable package")
    package_names = {artifact.name for artifact in artifacts}
    orphaned = sorted(set(signatures) - package_names)
    if orphaned:
        fail(f"{platform} detached signatures reference missing packages: {', '.join(orphaned)}")

    return PlatformRelease(
        target=target.name,
        platform=platform,
        architecture=target.architecture,
        version=version,
        commit=commit.lower(),
        source_repository=source_repository,
        provenance_architecture=provenance_architecture,
        artifacts=tuple(sorted(artifacts, key=lambda artifact: artifact.name)),
        signatures=signatures,
        metadata=metadata,
    )


def read_release_evidence(
    directory: Path,
    *,
    repository: str,
    tag: str,
    version: str,
    commit: str,
    expected_assets: Mapping[str, EvidenceFile],
    selected_targets: Sequence[release_targets.ReleaseTarget] = release_targets.TARGETS,
    signing_states: Mapping[str, str] | None = None,
) -> dict[str, EvidenceFile]:
    directory = Path(directory).resolve()
    if directory.is_symlink() or not directory.is_dir():
        fail(f"canary release evidence directory not found: {directory}")
    actual_names = {
        path.name for path in directory.iterdir() if path.is_file() and not path.is_symlink()
    }
    signed_linux = any(item.name.endswith(".AppImage.asc") for item in expected_assets.values())
    notarized_macos = bool(
        signing_states
        and any(
            target.platform == "macos" and signing_states.get(target.name) == "notarized"
            for target in selected_targets
        )
    )
    expected_names = set(RELEASE_EVIDENCE_FILENAMES.values())
    if signed_linux:
        expected_names.add(linux_signing.PUBLIC_KEY_FILENAME)
    if actual_names != expected_names or any(
        path.is_dir() or path.is_symlink() for path in directory.iterdir()
    ):
        fail(
            "canary release evidence directory must contain exactly the Qt "
            "source bundle/checksum, inventory, and aggregate checksums"
        )
    evidence = {
        key: evidence_file(directory / filename)
        for key, filename in RELEASE_EVIDENCE_FILENAMES.items()
    }
    qt_checksum_rows = parse_checksums(evidence["qtSourceChecksums"].path)
    if qt_checksum_rows != {
        evidence["qtSource"].name: evidence["qtSource"].sha256
    }:
        fail("Qt source checksum does not bind the exact corresponding-source bundle")

    inventory = load_json_object(
        evidence["inventory"].path, "canary release inventory"
    )
    expected_status, expected_warning = expected_canary_inventory_status(
        signed_linux=signed_linux,
        notarized_macos=notarized_macos,
    )
    required_inventory = {
        "schemaVersion": CANARY_INVENTORY_SCHEMA,
        "channel": "canary",
        "signingStatus": expected_status,
        "warning": expected_warning,
        "repository": repository,
        "version": version,
        "tag": tag,
        "commit": commit,
    }
    for key, expected in required_inventory.items():
        if inventory.get(key) != expected:
            fail(f"canary release inventory {key} is incoherent")
    expected_inventory_keys = set(required_inventory) | {
        "releaseId",
        "assetCount",
        "assets",
    }
    if set(inventory) != expected_inventory_keys:
        fail("canary release inventory root keys are malformed")
    release_id = inventory.get("releaseId")
    if (
        not isinstance(release_id, int)
        or isinstance(release_id, bool)
        or release_id <= 0
    ):
        fail("canary release inventory releaseId must be a positive integer")
    rows = inventory.get("assets")
    if not isinstance(rows, list) or inventory.get("assetCount") != len(rows):
        fail("canary release inventory assetCount is incoherent")
    expected_claims: dict[str, dict[str, str]] = {
        RELEASE_EVIDENCE_FILENAMES["qtSource"]: {
            "kind": "qt-corresponding-source",
        },
        RELEASE_EVIDENCE_FILENAMES["qtSourceChecksums"]: {
            "kind": "qt-corresponding-source-checksum",
        },
    }
    metadata_kinds = {
        "checksums": "platform-checksums",
        "sbom": "sbom",
        "provenance": "provenance",
    }
    for target in selected_targets:
        target_claim = {
            "target": target.name,
            "platform": target.platform,
        }
        expected_claims[target.package_name(version)] = {
            "kind": "package",
            **target_claim,
        }
        for key, filename in target.metadata_names.items():
            expected_claims[filename] = {
                "kind": metadata_kinds[key],
                **target_claim,
            }
        target_state = (signing_states or {}).get(target.name)
        if signed_linux and target.platform == "linux":
            receipt_kind = "linux-signature-verification"
        elif target.platform == "macos" and target_state == "notarized":
            receipt_kind = "apple-notarization-verification"
        else:
            receipt_kind = "unsigned-canary-verification"
        expected_claims[target.verification_receipt_name] = {
            "kind": receipt_kind,
            **target_claim,
        }
    if signed_linux:
        expected_claims[
            release_targets.TARGET_BY_NAME["linux-x86_64"].package_name(version) + ".asc"
        ] = {
            "kind": "detached-signature",
            "target": "linux-x86_64",
            "platform": "linux",
        }
        expected_claims[linux_signing.PUBLIC_KEY_FILENAME] = {"kind": "linux-signing-key"}
    inventory_assets: dict[str, tuple[int, str]] = {}
    for index, row in enumerate(rows):
        if not isinstance(row, dict):
            fail(f"canary release inventory assets[{index}] must be an object")
        name = require_plain_filename(
            row.get("filename"), f"canary release inventory assets[{index}].filename"
        )
        expected_claim = expected_claims.get(name)
        if expected_claim is None:
            fail(f"canary release inventory contains unsupported asset {name}")
        expected_row_keys = {
            "filename",
            "sizeBytes",
            "sha256",
            *expected_claim,
        }
        if set(row) != expected_row_keys:
            fail(f"canary release inventory row keys are malformed for {name}")
        for key, expected in expected_claim.items():
            if row.get(key) != expected:
                fail(f"canary release inventory {key} is incoherent for {name}")
        size = row.get("sizeBytes")
        digest = row.get("sha256")
        if (
            not isinstance(size, int)
            or isinstance(size, bool)
            or size <= 0
            or not isinstance(digest, str)
            or SHA256_PATTERN.fullmatch(digest) is None
        ):
            fail(f"canary release inventory metadata is invalid for {name}")
        if name in inventory_assets:
            fail(f"canary release inventory contains duplicate asset {name}")
        inventory_assets[name] = (size, digest)
    expected_inventory_assets = {
        name: (item.size_bytes, item.sha256)
        for name, item in expected_assets.items()
    }
    expected_inventory_assets[evidence["qtSource"].name] = (
        evidence["qtSource"].size_bytes,
        evidence["qtSource"].sha256,
    )
    expected_inventory_assets[evidence["qtSourceChecksums"].name] = (
        evidence["qtSourceChecksums"].size_bytes,
        evidence["qtSourceChecksums"].sha256,
    )
    if signed_linux:
        key = evidence_file(directory / linux_signing.PUBLIC_KEY_FILENAME)
        evidence["linuxSigningKey"] = key
        expected_inventory_assets[key.name] = (key.size_bytes, key.sha256)
    if inventory_assets != expected_inventory_assets:
        fail(
            "canary release inventory does not bind the exact "
            f"{len(expected_inventory_assets)} release assets"
        )

    aggregate_rows = parse_checksums(evidence["aggregateChecksums"].path)
    expected_aggregate = {
        name: digest for name, (_size, digest) in inventory_assets.items()
    }
    expected_aggregate[evidence["inventory"].name] = evidence["inventory"].sha256
    if aggregate_rows != expected_aggregate:
        fail("aggregate checksums do not bind the exact inventory and release assets")
    return evidence


def build_manifest(
    *,
    repository: str,
    tag: str,
    source_root: Path,
    published_at: str,
    channel: str,
    package_directories: Mapping[str, Path],
    architectures: Mapping[str, str],
    signing_states: Mapping[str, str],
    verification_receipts: Mapping[str, Path | None],
    trusted_verification_receipts: Mapping[str, Path | None],
    publisher_identities: Mapping[str, str | None],
    release_evidence_directory: Path | None = None,
    targets: Sequence[str] | str | None = None,
    verifier: Verifier = official_verifier,
    tag_resolver: TagResolver = resolve_git_tag_commit,
) -> dict[str, object]:
    repository = validate_repository(repository)
    if not tag.startswith("v") or SEMANTIC_VERSION.fullmatch(tag[1:]) is None:
        fail("tag must be v followed by a semantic version (for example, v1.2.3)")
    source_root = Path(source_root).resolve()
    if not source_root.is_dir():
        fail(f"source root does not exist: {source_root}")
    tag_commit = tag_resolver(source_root, tag).lower()
    if COMMIT_PATTERN.fullmatch(tag_commit) is None:
        fail("resolved Git tag commit must be a 40-to-64 character hexadecimal revision")
    requested_version = tag[1:]
    published_at = normalized_timestamp(published_at, "published-at")
    if channel not in {"canary", "stable"}:
        fail("channel must be canary or stable")
    if channel == "canary" and CANARY_VERSION.fullmatch(requested_version) is None:
        fail("canary channel requires an exact vX.Y.Z-canary.N tag")
    if channel == "stable" and STABLE_VERSION.fullmatch(requested_version) is None:
        fail("stable channel requires an exact vX.Y.Z tag without a prerelease")

    try:
        selected_targets = release_targets.resolve_target_selection(targets)
    except release_targets.ReleaseTargetError as error:
        fail(str(error))
    selected_target_names = tuple(target.name for target in selected_targets)
    selected_platforms = {target.platform for target in selected_targets}

    for mapping_name, mapping in (
        ("package directories", package_directories),
        ("architectures", architectures),
        ("signing states", signing_states),
        ("public verification receipts", verification_receipts),
        ("trusted verification receipts", trusted_verification_receipts),
    ):
        if set(mapping) != set(selected_target_names):
            fail(f"{mapping_name} must specify exactly: {', '.join(selected_target_names)}")
    if set(publisher_identities) != set(PLATFORMS):
        fail("publisher identities must specify exactly: " + ", ".join(PLATFORMS))
    for platform in PLATFORMS:
        if platform not in selected_platforms and publisher_identities[platform] is not None:
            fail(f"publisher identity for unselected platform {platform} must not be set")

    releases = {
        target_name: read_platform_release(
            Path(package_directories[target_name]),
            target_name,
            source_root,
            tag_commit,
            verifier=verifier,
        )
        for target_name in selected_target_names
    }
    versions = {release.version for release in releases.values()}
    commits = {release.commit for release in releases.values()}
    if len(versions) != 1:
        fail("platform provenance versions do not agree")
    if versions != {requested_version}:
        fail(
            f"requested tag {tag} does not match platform provenance version "
            f"{next(iter(versions))}"
        )
    if len(commits) != 1:
        fail("platform provenance commits do not agree")
    commit = next(iter(commits))
    if commit != tag_commit:
        fail("platform provenance commit does not match the Git tag target commit")

    expected_repository = repository.lower()
    for target_name, release in releases.items():
        provenance_repository = normalize_github_repository(release.source_repository)
        if provenance_repository is None or provenance_repository.lower() != expected_repository:
            fail(
                f"{target_name} provenance repository does not match requested repository "
                f"{repository}"
            )

    normalized_architectures = {
        target_name: normalize_architecture(
            architectures[target_name],
            release_targets.TARGET_BY_NAME[target_name].platform,
        )
        for target_name in selected_target_names
    }
    for target_name, architecture in normalized_architectures.items():
        expected_architecture = release_targets.TARGET_BY_NAME[target_name].architecture
        if architecture != expected_architecture:
            fail(
                f"{target_name} architecture must be "
                f"{expected_architecture}, got {architecture}"
            )

    receipts: dict[str, EvidenceFile | None] = {}
    for target_name, release in releases.items():
        platform = release.platform
        state = signing_states[target_name]
        validate_signing_state(platform, state, channel)
        public_receipt_path = verification_receipts[target_name]
        trusted_receipt_path = trusted_verification_receipts[target_name]
        if channel == "canary" and state == "unsigned-canary":
            if public_receipt_path is None:
                fail(
                    f"{platform} unsigned-canary publication requires a public "
                    "packaged-smoke receipt"
                )
            if trusted_receipt_path is not None:
                fail(
                    f"{platform} unsigned-canary publication must not claim a "
                    "trusted signing receipt"
                )
            if publisher_identities[platform] is not None:
                fail(
                    f"{platform} unsigned-canary publication must not claim a "
                    "publisher identity"
                )
            if release.signatures:
                fail(
                    f"{platform} unsigned-canary publication must not include "
                    "detached signatures"
                )
            if release.provenance_architecture is None:
                fail(
                    f"{target_name} unsigned-canary publication requires provenance "
                    "platform.machine"
                )
            if release.provenance_architecture != normalized_architectures[target_name]:
                fail(
                    f"{target_name} requested architecture does not match provenance "
                    "platform.machine"
                )
            receipts[target_name] = read_unsigned_canary_receipt(
                Path(public_receipt_path),
                release,
                repository=repository,
                tag=tag,
                expected_architecture=normalized_architectures[target_name],
            ).evidence
            continue

        requires_receipt = platform in {"windows", "macos"} or state == "signed"
        if requires_receipt and public_receipt_path is None:
            fail(
                f"{platform} signing state {state!r} requires a public "
                "platform-verification receipt"
            )
        if requires_receipt and trusted_receipt_path is None:
            fail(
                f"{platform} signing state {state!r} requires a trusted native "
                "platform-verification receipt"
            )
        if not requires_receipt and (
            public_receipt_path is not None or trusted_receipt_path is not None
        ):
            fail(
                f"{platform} checksummed state must not include public or trusted "
                "signing receipts"
            )
        raw_publisher_identity = publisher_identities[platform]
        if requires_receipt:
            if not isinstance(raw_publisher_identity, str) or not raw_publisher_identity.strip():
                fail(f"{platform} signed publication requires a protected publisher identity")
            publisher_identity = normalize_publisher_identity(
                raw_publisher_identity, platform
            )
        else:
            if raw_publisher_identity is not None:
                fail(f"{platform} checksummed state must not claim a publisher identity")
            publisher_identity = None
        if not requires_receipt:
            if platform == "linux" and release.signatures:
                fail(
                    "linux checksummed state must not include detached signatures; "
                    "publish a trusted native verification receipt and use signed state"
                )
            if platform == "linux":
                verify_linux_package_architectures(
                    Path(package_directories[target_name]).resolve(),
                    release.artifacts,
                    normalized_architectures[target_name],
                )
            if release.provenance_architecture is None:
                fail(
                    f"{platform} checksummed state requires provenance platform.machine "
                    "to identify a supported architecture"
                )
            if release.provenance_architecture != normalized_architectures[target_name]:
                fail(
                    f"{target_name} requested architecture does not match provenance "
                    "platform.machine"
                )
        if state == "signed" and platform == "linux":
            unsigned = sorted(
                artifact.name
                for artifact in release.artifacts
                if artifact.name not in release.signatures
            )
            if unsigned:
                fail(
                    "linux signed state requires a detached signature for every package: "
                    + ", ".join(unsigned)
                )
        if public_receipt_path is not None and trusted_receipt_path is not None:
            assert publisher_identity is not None
            if channel == "canary":
                try:
                    receipt_doc = load_json_object(
                        Path(public_receipt_path),
                        f"signed {platform} canary receipt",
                    )
                    validator = (
                        macos_signing.validate_canary_receipt
                        if platform == "macos"
                        else linux_signing.validate_canary_receipt
                    )
                    validator(
                        receipt_doc,
                        expected_target=target_name,
                        expected_version=release.version,
                        expected_tag=tag,
                        expected_commit=release.commit,
                        expected_repository=repository,
                        expected_package=unsigned_canary.FileFingerprint(
                            filename=release.artifacts[0].name,
                            size_bytes=release.artifacts[0].size_bytes,
                            sha256=release.artifacts[0].sha256,
                        ),
                    )
                except unsigned_canary.UnsignedCanaryPolicyError as error:
                    fail(str(error))
            public_receipt = read_verification_receipt(
                Path(public_receipt_path),
                release,
                tag,
                VERIFICATION_TYPES[platform],
                normalized_architectures[target_name],
                publisher_identity,
                "public",
            )
            trusted_receipt = read_verification_receipt(
                Path(trusted_receipt_path),
                release,
                tag,
                VERIFICATION_TYPES[platform],
                normalized_architectures[target_name],
                publisher_identity,
                "trusted native",
            )
            if os.path.samefile(
                public_receipt.evidence.path, trusted_receipt.evidence.path
            ):
                fail(
                    f"{platform} public and trusted native verification receipts "
                    "must be separate files"
                )
            require_matching_security_claims(
                public_receipt, trusted_receipt, platform
            )
            receipts[target_name] = public_receipt.evidence
        else:
            receipts[target_name] = None

    if channel == "canary" and release_evidence_directory is None:
        fail("canary publication requires the release-level evidence directory")
    if channel == "stable" and release_evidence_directory is not None:
        fail("stable publication must not consume unsigned-canary release evidence")

    upload_owners: dict[str, str] = {}
    for target_name, release in releases.items():
        files = [artifact.name for artifact in release.artifacts]
        files.extend(signature.name for signature in release.signatures.values())
        files.extend(item.name for item in release.metadata.values())
        if receipts[target_name] is not None:
            files.append(receipts[target_name].name)
        for filename in files:
            previous = upload_owners.get(filename)
            if previous is not None:
                fail(
                    f"release upload filename {filename!r} is shared by "
                    f"{previous} and {target_name}"
                )
            upload_owners[filename] = target_name

    assets: list[dict[str, object]] = []
    asset_ids: set[str] = set()
    asset_urls: set[str] = set()
    for target_name in selected_target_names:
        release = releases[target_name]
        platform = release.platform
        architecture = normalized_architectures[target_name]
        for artifact in release.artifacts:
            asset_id = (
                f"{target_name}-"
                f"{artifact.website_format.replace('.', '-')}"
            )
            if asset_id in asset_ids:
                fail(
                    f"multiple {platform} packages map to website asset id {asset_id!r}"
                )
            asset_ids.add(asset_id)
            url = release_asset_url(repository, tag, artifact.name)
            if url in asset_urls:
                fail(f"multiple packages map to website asset URL {url}")
            asset_urls.add(url)
            signature = release.signatures.get(artifact.name)
            receipt = receipts[target_name]
            assets.append(
                {
                    "id": asset_id,
                    "os": platform,
                    "platformLabel": PLATFORM_LABELS[platform],
                    "arch": architecture,
                    "format": artifact.website_format,
                    "filename": artifact.name,
                    "url": url,
                    "available": True,
                    "sizeBytes": artifact.size_bytes,
                    "sha256": artifact.sha256,
                    "signingStatus": signing_states[target_name],
                    "evidence": {
                        "checksums": evidence_json(
                            release.metadata["checksums"], repository, tag
                        ),
                        "sbom": evidence_json(release.metadata["sbom"], repository, tag),
                        "provenance": evidence_json(
                            release.metadata["provenance"], repository, tag
                        ),
                        "signature": (
                            evidence_json(signature, repository, tag)
                            if signature is not None
                            else None
                        ),
                        "verification": (
                            evidence_json(receipt, repository, tag)
                            if receipt is not None
                            else None
                        ),
                    },
                }
            )

    release_evidence: dict[str, object] | None = None
    if channel == "canary":
        assert release_evidence_directory is not None
        expected_inventory_assets: dict[str, EvidenceFile] = {}
        for target_name, release in releases.items():
            for artifact in release.artifacts:
                expected_inventory_assets[artifact.name] = EvidenceFile(
                    name=artifact.name,
                    path=Path(package_directories[target_name]) / artifact.name,
                    size_bytes=artifact.size_bytes,
                    sha256=artifact.sha256,
                )
            expected_inventory_assets.update(
                {item.name: item for item in release.metadata.values()}
            )
            expected_inventory_assets.update(
                {item.name: item for item in release.signatures.values()}
            )
            receipt = receipts[target_name]
            assert receipt is not None
            expected_inventory_assets[receipt.name] = receipt
        release_evidence_files = read_release_evidence(
            Path(release_evidence_directory),
            repository=repository,
            tag=tag,
            version=requested_version,
            commit=commit,
            expected_assets=expected_inventory_assets,
            selected_targets=selected_targets,
            signing_states=signing_states,
        )
        release_evidence = {
            key: evidence_json(item, repository, tag)
            for key, item in release_evidence_files.items()
        }

    return {
        "schemaVersion": 2,
        "channel": channel,
        "status": "published",
        "version": requested_version,
        "tag": tag,
        "publishedAt": published_at,
        "commit": commit,
        "releaseUrl": f"https://github.com/{repository}/releases/tag/{quote(tag, safe='')}",
        "sourceUrl": f"https://github.com/{repository}",
        "releaseEvidence": release_evidence,
        "assets": assets,
    }


def publish_manifest(
    output: Path,
    manifest: Mapping[str, object],
    history_directory: Path | None = None,
) -> None:
    """Publish without downgrading a channel or displacing stable with canary."""

    output = output.resolve()
    history_directory = (
        history_directory.resolve()
        if history_directory is not None
        else output.parent / "release-history"
    )
    if manifest.get("schemaVersion") != 2 or manifest.get("status") != "published":
        fail("new website release manifest must be a published schemaVersion 2 manifest")
    new_version = manifest.get("version")
    if not isinstance(new_version, str) or SEMANTIC_VERSION.fullmatch(new_version) is None:
        fail("new published website manifest has an invalid version")
    new_channel = manifest.get("channel")
    if new_channel not in {"canary", "stable"}:
        fail("new published website manifest has an invalid channel")

    current: dict[str, object] | None = None
    current_status: object = None
    if output.exists():
        current = load_json_object(output, "current website release manifest")
        if current.get("schemaVersion") != 2:
            fail("current website release manifest has an unsupported schemaVersion")
        current_status = current.get("status")
        if current_status not in {"coming-soon", "published"}:
            fail("current website release manifest has an unsupported status")
        if current_status == "published":
            version = current.get("version")
            if not isinstance(version, str) or SEMANTIC_VERSION.fullmatch(version) is None:
                fail("current published website manifest has an invalid version")
            if version == new_version:
                duplicate_archive = history_directory / f"{new_version}.json"
                if duplicate_archive.exists():
                    fail(
                        f"published website release {new_version} exists as both current and historical"
                    )
                if current != manifest:
                    fail(
                        f"refusing to mutate already-published website release {version}"
                    )
                return

    existing_new_archive = history_directory / f"{new_version}.json"
    if existing_new_archive.exists():
        archived_new = load_json_object(
            existing_new_archive, "historical website release manifest"
        )
        if archived_new != manifest:
            fail(f"refusing to mutate already-published website release {new_version}")
        if current_status == "published":
            return
        fail(
            f"historical website release {new_version} exists without a published current manifest"
        )

    if current_status == "published" and current is not None:
        current_version = current["version"]
        current_channel = current.get("channel")
        if current_channel not in {"canary", "stable"}:
            fail("current published website manifest has an invalid channel")

        if current_channel == "stable" and new_channel == "canary":
            atomic_write_json(existing_new_archive, manifest)
            return
        if current_channel == new_channel and compare_semantic_versions(
            new_version, current_version
        ) <= 0:
            fail(
                f"refusing to replace current {current_channel} release {current_version} "
                f"with non-newer release {new_version}"
            )

        archive = history_directory / f"{current_version}.json"
        if archive.exists():
            archived = load_json_object(archive, "historical website release manifest")
            if archived != current:
                fail(
                    f"historical manifest conflict for published release {current_version}"
                )
        else:
            atomic_write_json(archive, current)
    atomic_write_json(output, manifest)


def argument_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "Export verified desktop packages to the Astro website release manifest."
        )
    )
    parser.add_argument("--repository", required=True, help="GitHub OWNER/REPOSITORY")
    parser.add_argument("--tag", required=True, help="Release tag, exactly v<semantic-version>")
    parser.add_argument(
        "--source-root",
        required=True,
        type=Path,
        help="Git source checkout containing the release tag and provenance inputs",
    )
    parser.add_argument("--published-at", required=True, help="Timezone-aware ISO 8601 timestamp")
    parser.add_argument(
        "--targets",
        help=(
            "Target preset (all, macos-all, macos-arm64) or comma-separated target list "
            "(default: all four canonical targets)"
        ),
    )
    parser.add_argument(
        "--trusted-windows-signer-thumbprint",
        help="Protected SHA-1 or SHA-256 Authenticode signer thumbprint; stable only",
    )
    parser.add_argument(
        "--trusted-apple-team-id",
        help="Protected 10-character Apple Developer Team ID; required when macOS is notarized",
    )
    parser.add_argument(
        "--trusted-linux-signing-fingerprint",
        help="Protected OpenPGP fingerprint; required when Linux is signed",
    )
    parser.add_argument("--channel", required=True, choices=("canary", "stable"))
    parser.add_argument(
        "--release-evidence-dir",
        type=Path,
        help=(
            "Directory containing exact Qt source, release inventory, and "
            "aggregate checksum evidence; required for canary"
        ),
    )
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument(
        "--history-dir",
        type=Path,
        help="Published release archive (defaults to release-history beside --output)",
    )
    for target_name in TARGETS:
        target = release_targets.TARGET_BY_NAME[target_name]
        parser.add_argument(
            f"--{target_name}-package-dir",
            type=Path,
            help=f"Verified {target.display_name} package directory",
        )
        parser.add_argument(
            f"--{target_name}-arch",
            default=target.architecture,
            help=(
                f"Architecture for {target_name}; must remain "
                f"{target.architecture}"
            ),
        )
        parser.add_argument(
            f"--{target_name}-signing-state",
            choices=tuple(sorted(ALLOWED_SIGNING_STATES[target.platform])),
        )
        parser.add_argument(
            f"--{target_name}-verification-receipt",
            type=Path,
            help=(
                f"Immutable public release verification receipt named "
                f"{VERIFICATION_RECEIPT_FILENAMES[target_name]}"
            ),
        )
        parser.add_argument(
            f"--{target_name}-trusted-verification-receipt",
            type=Path,
            help=(
                f"Trusted native-rerun receipt named "
                f"{VERIFICATION_RECEIPT_FILENAMES[target_name]}; required whenever the "
                "public receipt is required"
            ),
        )
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = argument_parser()
    args = parser.parse_args(argv)
    try:
        try:
            selected_targets = release_targets.resolve_target_selection(args.targets)
        except release_targets.ReleaseTargetError as error:
            fail(str(error))
        selected_names = tuple(target.name for target in selected_targets)

        def target_argument(target_name: str, suffix: str):
            return getattr(args, f"{target_name.replace('-', '_')}_{suffix}")

        for unselected in TARGETS:
            if unselected in selected_names:
                continue
            for suffix in (
                "package_dir",
                "signing_state",
                "verification_receipt",
                "trusted_verification_receipt",
            ):
                if target_argument(unselected, suffix) is not None:
                    fail(f"unexpected argument for unselected target {unselected}: {suffix}")

        package_directories: dict[str, Path] = {}
        architectures: dict[str, str] = {}
        signing_states: dict[str, str] = {}
        verification_receipts: dict[str, Path | None] = {}
        trusted_verification_receipts: dict[str, Path | None] = {}
        for target_name in selected_names:
            package_dir = target_argument(target_name, "package_dir")
            signing_state = target_argument(target_name, "signing_state")
            if package_dir is None:
                fail(f"--{target_name}-package-dir is required")
            if signing_state is None:
                fail(f"--{target_name}-signing-state is required")
            package_directories[target_name] = package_dir
            architectures[target_name] = target_argument(target_name, "arch")
            signing_states[target_name] = signing_state
            verification_receipts[target_name] = target_argument(
                target_name, "verification_receipt"
            )
            trusted_verification_receipts[target_name] = target_argument(
                target_name, "trusted_verification_receipt"
            )
        publisher_identities = {
            "windows": args.trusted_windows_signer_thumbprint,
            "macos": args.trusted_apple_team_id,
            "linux": args.trusted_linux_signing_fingerprint,
        }
        manifest = build_manifest(
            repository=args.repository,
            tag=args.tag,
            source_root=args.source_root,
            published_at=args.published_at,
            channel=args.channel,
            package_directories=package_directories,
            architectures=architectures,
            signing_states=signing_states,
            verification_receipts=verification_receipts,
            trusted_verification_receipts=trusted_verification_receipts,
            publisher_identities=publisher_identities,
            release_evidence_directory=args.release_evidence_dir,
            targets=selected_names,
        )
        publish_manifest(args.output, manifest, args.history_dir)
    except ManifestExportError as error:
        parser.exit(2, f"release manifest export failed: {error}\n")
    print(f"website release manifest exported: {args.output}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except BrokenPipeError:
        raise SystemExit(1)
