"""Shared path constants and parsers for Chaft workflow contract tests."""

from __future__ import annotations

import importlib.util
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import types
import unittest


ROOT = Path(__file__).resolve().parents[2]
GIT_ATTRIBUTES_PATH = ROOT / ".gitattributes"
WORKFLOWS = ROOT / ".github/workflows"
CI_PATH = WORKFLOWS / "ci.yml"
WEBSITE_PATH = WORKFLOWS / "website.yml"
WEBSITE_PREVIEW_PATH = WORKFLOWS / "website-preview.yml"
DEPLOY_WEBSITE_PREVIEW_PATH = WORKFLOWS / "deploy-website-preview.yml"
RESET_WEBSITE_PREVIEW_PATH = WORKFLOWS / "reset-website-preview.yml"
RELEASE_INPUTS_PATH = WORKFLOWS / "build-desktop-release-inputs.yml"
PROMOTION_PATH = WORKFLOWS / "promote-desktop-release.yml"
CANARY_PUBLISH_PATH = WORKFLOWS / "publish-desktop-canary.yml"
CANARY_PROMOTION_PATH = WORKFLOWS / "promote-desktop-canary.yml"
CACHE_CLEANUP_PATH = WORKFLOWS / "cleanup-pull-request-caches.yml"
DUPLICATE_CHECK = Path(__file__).with_name("check-yaml-duplicates.rb")
REQUIRED_CHECK = Path(__file__).with_name("required-check.py")
RELEASE_TARGETS_PATH = ROOT / "tools" / "desktop" / "release_targets.py"
RUST_CACHE_ACTION = (
    "Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0"
)
QT_CACHE_ACTION = (
    "actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9"
)
QT_CACHE_RESTORE_ACTION = (
    "actions/cache/restore@55cc8345863c7cc4c66a329aec7e433d2d1c52a9"
)
QT_CACHE_KEY = "chaft-qt-sdk-${{ steps.qt-sdk.outputs.identity }}"
QT_COMPATIBILITY_TOOL = "tools/ci/qt-toolchain-compatibility.py"
QT_COMPATIBILITY_TEST = "tools/ci/qt-toolchain-compatibility-test.py"
LINUX_DEPENDENCIES = "tools/qt/install-linux-dependencies.sh"
LINUX_DEPENDENCIES_PATH = ROOT / LINUX_DEPENDENCIES
LINUX_PACKAGE_DEPENDENCIES = (
    "tools/desktop/install-linux-package-dependencies.sh"
)
LINUX_PACKAGE_DEPENDENCIES_PATH = ROOT / LINUX_PACKAGE_DEPENDENCIES
QT_XCB_RUNTIME_PACKAGES = {
    "libfontconfig1",
    "libfreetype6",
    "libglib2.0-0",
    "libice6",
    "libsm6",
    "libx11-6",
    "libx11-xcb1",
    "libxcb1",
    "libxcb-cursor0",
    "libxcb-glx0",
    "libxcb-icccm4",
    "libxcb-image0",
    "libxcb-keysyms1",
    "libxcb-randr0",
    "libxcb-render0",
    "libxcb-render-util0",
    "libxcb-shape0",
    "libxcb-shm0",
    "libxcb-sync1",
    "libxcb-util1",
    "libxcb-xfixes0",
    "libxcb-xkb1",
    "libxext6",
    "libxkbcommon0",
    "libxkbcommon-x11-0",
    "libxrender1",
}
QT_SOURCE_BUNDLE = "Chaft-Qt-6.8.4-corresponding-source.zip"
QT_SOURCE_CHECKSUM = f"{QT_SOURCE_BUNDLE}.sha256"
MAIN_CACHE_WRITER = (
    "${{ github.event_name != 'pull_request' && "
    "github.ref == 'refs/heads/main' }}"
)
RUST_VERSION = "1.97.1"


def load_required_check() -> types.ModuleType:
    spec = importlib.util.spec_from_file_location(
        "workflow_required_check", REQUIRED_CHECK
    )
    if spec is None or spec.loader is None:
        raise RuntimeError(f"unable to load {REQUIRED_CHECK}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


required = load_required_check()


def load_release_targets() -> types.ModuleType:
    spec = importlib.util.spec_from_file_location(
        "workflow_release_targets", RELEASE_TARGETS_PATH
    )
    if spec is None or spec.loader is None:
        raise RuntimeError(f"unable to load {RELEASE_TARGETS_PATH}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


release_targets = load_release_targets()


def workflow_job_ids(text: str) -> set[str]:
    jobs = text.split("\njobs:\n", 1)[1]
    return set(re.findall(r"^  ([a-zA-Z0-9_-]+):\s*$", jobs, re.MULTILINE))


def job_block(text: str, job: str) -> str:
    jobs = text.split("\njobs:\n", 1)[1]
    match = re.search(
        rf"^  {re.escape(job)}:\s*$\n(?P<body>.*?)(?=^  [a-zA-Z0-9_-]+:\s*$|\Z)",
        jobs,
        re.MULTILINE | re.DOTALL,
    )
    if match is None:
        raise AssertionError(f"workflow job not found: {job}")
    return match.group("body")


def action_inputs(block: str, action: str) -> dict[str, str]:
    match = re.search(
        rf"^        uses: {re.escape(action)}(?:\s+#.*)?$\n"
        r"^        with:$\n"
        r"(?P<inputs>(?:^          [a-z][a-z-]*:.*$\n?)+)",
        block,
        re.MULTILINE,
    )
    if match is None:
        raise AssertionError(f"action inputs not found: {action}")

    inputs = {}
    for line in match.group("inputs").splitlines():
        key, value = line.strip().split(":", 1)
        inputs[key] = value.strip()
    return inputs


def release_target_matrix(block: str) -> list[dict[str, str]]:
    match = re.search(
        r"^      matrix:$\n"
        r"^        include:$\n"
        r"(?P<rows>.*?)"
        r"(?=^    steps:$)",
        block,
        re.MULTILINE | re.DOTALL,
    )
    if match is None:
        raise AssertionError("release target matrix not found")
    rows = []
    for row in re.finditer(
        r"^          - target: (?P<target>[^\s]+)$\n"
        r"(?P<body>(?:^            .*$\n?)+)",
        match.group("rows"),
        re.MULTILINE,
    ):
        values = {"target": row.group("target")}
        for line in row.group("body").splitlines():
            field = re.match(r"\s{12}([a-z-]+):\s*(.*)$", line)
            if field is not None:
                values[field.group(1)] = field.group(2).strip('"')
        rows.append(values)
    return rows


