#!/usr/bin/env python3
"""Canonical native desktop release targets and artifact names."""

from __future__ import annotations

import os
import platform
import re
from dataclasses import dataclass
from typing import Iterable


_BUNDLE_SEMVER_RE = re.compile(
    r"^(?P<major>0|[1-9]\d*)\.(?P<minor>0|[1-9]\d*)\.(?P<patch>0|[1-9]\d*)"
    r"(?:-(?P<prerelease>[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?"
    r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$"
)


def macos_bundle_version(distribution_version: str, build_number: int = 0) -> str:
    """Compute a strictly monotonic numeric macOS CFBundleVersion from SemVer.

    Layout: ``X * 100_000_000 + Y * 100_000 + Z * 1_000 + offset`` where:
    - ``canary.<N>`` (1..499): ``offset = N``
    - ``beta.<N>`` (1..199): ``offset = 500 + N``
    - ``rc.<N>`` (1..199): ``offset = 700 + N``
    - stable (no prerelease): ``offset = 900 + build_number`` (0..99)
    """
    if isinstance(build_number, bool) or not isinstance(build_number, int) or not (0 <= build_number <= 99):
        raise ValueError(f"build_number must be in 0..99, got {build_number!r}")
    match = _BUNDLE_SEMVER_RE.fullmatch(distribution_version.strip())
    if match is None:
        raise ValueError(f"invalid SemVer for macOS bundle version: {distribution_version!r}")
    major = int(match.group("major"))
    minor = int(match.group("minor"))
    patch = int(match.group("patch"))
    if not (0 <= major <= 9999 and 0 <= minor <= 999 and 0 <= patch <= 99):
        raise ValueError(
            f"SemVer core out of bounds for macOS bundle version: {major}.{minor}.{patch}"
        )
    base = major * 100_000_000 + minor * 100_000 + patch * 1_000
    prerelease = match.group("prerelease")
    if prerelease is None:
        offset = 900 + build_number
    else:
        parts = prerelease.split(".")
        if len(parts) != 2 or not parts[1].isdigit():
            raise ValueError(
                f"unsupported prerelease format for macOS bundle version: {distribution_version!r}"
            )
        channel, num_str = parts[0], parts[1]
        if num_str.startswith("0"):
            raise ValueError(
                f"prerelease number must not have leading zeros: {distribution_version!r}"
            )
        num = int(num_str)
        if channel == "canary" and 1 <= num <= 499:
            offset = num
        elif channel == "beta" and 1 <= num <= 199:
            offset = 500 + num
        elif channel == "rc" and 1 <= num <= 199:
            offset = 700 + num
        else:
            raise ValueError(
                f"unsupported prerelease channel/number for macOS bundle version: {distribution_version!r}"
            )
    return str(base + offset)


ARCHITECTURE_ALIASES = {
    "aarch64": "arm64",
    "amd64": "x86_64",
    "arm64": "arm64",
    "x64": "x86_64",
    "x86-64": "x86_64",
    "x86_64": "x86_64",
}
PLATFORM_ALIASES = {
    "darwin": "macos",
    "linux": "linux",
    "mac": "macos",
    "macos": "macos",
    "osx": "macos",
    "win32": "windows",
    "windows": "windows",
}


class ReleaseTargetError(ValueError):
    """A requested platform/architecture pair is outside the release contract."""


@dataclass(frozen=True)
class ReleaseTarget:
    name: str
    platform: str
    architecture: str
    display_name: str
    runner: str
    package_template: str

    def package_name(self, version: str) -> str:
        return self.package_template.format(version=version)

    @property
    def canonical_package_suffix(self) -> str:
        return self.package_template.format(version="")

    @property
    def metadata_prefix(self) -> str:
        return f"chaft-desktop-{self.name}"

    @property
    def metadata_names(self) -> dict[str, str]:
        return {
            "checksums": f"{self.metadata_prefix}-SHA256SUMS",
            "sbom": f"{self.metadata_prefix}-sbom.cdx.json",
            "provenance": f"{self.metadata_prefix}-provenance.json",
        }

    @property
    def verification_receipt_name(self) -> str:
        return f"{self.metadata_prefix}-verification.json"


TARGETS = (
    ReleaseTarget(
        name="windows-x86_64",
        platform="windows",
        architecture="x86_64",
        display_name="Windows x86-64",
        runner="windows-2022",
        package_template="Chaft-{version}-Windows-x86_64.zip",
    ),
    ReleaseTarget(
        name="macos-x86_64",
        platform="macos",
        architecture="x86_64",
        display_name="macOS Intel",
        runner="macos-15-intel",
        package_template="Chaft-{version}-macOS-x86_64.dmg",
    ),
    ReleaseTarget(
        name="macos-arm64",
        platform="macos",
        architecture="arm64",
        display_name="macOS Apple Silicon",
        runner="macos-15",
        package_template="Chaft-{version}-macOS-arm64.dmg",
    ),
    ReleaseTarget(
        name="linux-x86_64",
        platform="linux",
        architecture="x86_64",
        display_name="Linux x86-64",
        runner="ubuntu-22.04",
        package_template="Chaft-{version}-Linux-x86_64.AppImage",
    ),
)
TARGET_BY_NAME = {target.name: target for target in TARGETS}
TARGET_NAMES = tuple(target.name for target in TARGETS)
PLATFORMS = ("windows", "macos", "linux")
TARGET_PRESETS: dict[str, tuple[str, ...]] = {
    "all": TARGET_NAMES,
    "macos-all": ("macos-x86_64", "macos-arm64"),
    "macos-arm64": ("macos-arm64",),
}
TARGET_PRESET_NAMES = tuple(TARGET_PRESETS)


def normalize_platform(value: object) -> str:
    candidate = str(value or "").strip().lower()
    normalized = PLATFORM_ALIASES.get(candidate, candidate)
    if normalized not in PLATFORMS:
        raise ReleaseTargetError(
            f"unsupported desktop platform {value!r}; expected Linux, macOS, or Windows"
        )
    return normalized


def normalize_architecture(value: object) -> str:
    candidate = str(value or "").strip().lower()
    normalized = ARCHITECTURE_ALIASES.get(candidate)
    if normalized is None:
        raise ReleaseTargetError(
            f"unsupported desktop architecture {value!r}; expected x86_64 or arm64"
        )
    return normalized


def targets_for_platform(platform_name: object) -> tuple[ReleaseTarget, ...]:
    normalized = normalize_platform(platform_name)
    return tuple(target for target in TARGETS if target.platform == normalized)


def target_for(
    platform_name: object,
    architecture: object,
) -> ReleaseTarget:
    normalized_platform = normalize_platform(platform_name)
    normalized_architecture = normalize_architecture(architecture)
    name = f"{normalized_platform}-{normalized_architecture}"
    try:
        return TARGET_BY_NAME[name]
    except KeyError:
        raise ReleaseTargetError(
            "unsupported native desktop release target "
            f"{normalized_platform}/{normalized_architecture}"
        ) from None


def current_platform() -> str:
    return normalize_platform(os.environ.get("RUNNER_OS") or platform.system())


def current_architecture() -> str:
    return normalize_architecture(
        os.environ.get("RUNNER_ARCH") or platform.machine()
    )


def current_target() -> ReleaseTarget:
    return target_for(current_platform(), current_architecture())


def resolve_target(
    *,
    target_name: str | None = None,
    platform_name: str | None = None,
    architecture: str | None = None,
) -> ReleaseTarget:
    """Resolve one exact target without allowing contradictory selectors."""

    if target_name:
        try:
            target = TARGET_BY_NAME[target_name.strip().lower()]
        except KeyError:
            raise ReleaseTargetError(
                f"unsupported desktop release target {target_name!r}; "
                f"expected one of {', '.join(TARGET_NAMES)}"
            ) from None
        if platform_name and normalize_platform(platform_name) != target.platform:
            raise ReleaseTargetError(
                f"target {target.name} contradicts platform {platform_name!r}"
            )
        if architecture and normalize_architecture(architecture) != target.architecture:
            raise ReleaseTargetError(
                f"target {target.name} contradicts architecture {architecture!r}"
            )
        return target

    resolved_platform = (
        normalize_platform(platform_name)
        if platform_name is not None
        else current_platform()
    )
    resolved_architecture = (
        normalize_architecture(architecture)
        if architecture is not None
        else current_architecture()
    )
    return target_for(resolved_platform, resolved_architecture)


def metadata_names(target: ReleaseTarget | str) -> dict[str, str]:
    resolved = (
        TARGET_BY_NAME[target]
        if isinstance(target, str)
        else target
    )
    return resolved.metadata_names


def target_names(targets: Iterable[ReleaseTarget] = TARGETS) -> tuple[str, ...]:
    return tuple(target.name for target in targets)


def resolve_target_selection(
    selection: str | Iterable[str] | None = None,
) -> tuple[ReleaseTarget, ...]:
    """Resolve a target preset name or comma/iterable target list into canonical order."""

    if selection is None:
        return TARGETS
    if isinstance(selection, str):
        raw = selection.strip().lower()
        if not raw:
            raise ReleaseTargetError("release target selection must not be empty")
        if raw in TARGET_PRESETS:
            chosen = TARGET_PRESETS[raw]
        else:
            chosen = tuple(item.strip().lower() for item in raw.split(",") if item.strip())
    else:
        chosen = tuple(str(item).strip().lower() for item in selection if str(item).strip())
        if len(chosen) == 1 and chosen[0] in TARGET_PRESETS:
            chosen = TARGET_PRESETS[chosen[0]]

    if not chosen:
        raise ReleaseTargetError("release target selection must contain at least one target")
    seen: set[str] = set()
    for name in chosen:
        if name not in TARGET_BY_NAME:
            raise ReleaseTargetError(
                f"unsupported desktop release target {name!r}; expected a preset "
                f"({', '.join(TARGET_PRESET_NAMES)}) or targets from {', '.join(TARGET_NAMES)}"
            )
        if name in seen:
            raise ReleaseTargetError(f"duplicate desktop release target {name!r}")
        seen.add(name)
    # Return targets in canonical TARGETS order for deterministic manifests/matrices.
    return tuple(target for target in TARGETS if target.name in seen)


def preset_for_targets(targets: Iterable[ReleaseTarget | str]) -> str | None:
    resolved_names = tuple(
        item.name if isinstance(item, ReleaseTarget) else str(item).strip().lower()
        for item in targets
    )
    ordered = tuple(name for name in TARGET_NAMES if name in set(resolved_names))
    if len(ordered) != len(resolved_names):
        return None
    for preset_name, preset_targets in TARGET_PRESETS.items():
        if ordered == preset_targets:
            return preset_name
    return None


def canary_asset_counts(
    targets: Iterable[ReleaseTarget | str] = TARGETS,
    *,
    signed_linux: bool = False,
) -> dict[str, int]:
    """Compute exact base, prefinal, and complete asset counts for a canary release."""

    resolved = resolve_target_selection(
        tuple(item.name if isinstance(item, ReleaseTarget) else str(item) for item in targets)
    )
    target_count = len(resolved)
    has_linux = any(target.name == "linux-x86_64" for target in resolved)
    linux_extras = 2 if (signed_linux and has_linux) else 0
    base = (target_count * 4) + 2 + linux_extras
    prefinal = base + target_count
    complete = prefinal + 2
    return {
        "base": base,
        "prefinal": prefinal,
        "complete": complete,
    }
