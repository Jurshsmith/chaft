#!/usr/bin/env python3
"""Repository structural guardrails for Chaft.

Usage:
    python3 tools/ci/guardrails.py            # verify against baseline
    python3 tools/ci/guardrails.py --update   # update baseline (ratchet)
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BASELINE_PATH = Path(__file__).resolve().with_name("guardrails-baseline.json")

DEFAULT_MAX_SOURCE_LOC = 1500
SOURCE_EXTENSIONS = {".rs", ".cpp", ".cc", ".h", ".hpp", ".qml", ".py", ".ts", ".mjs"}
FORBIDDEN_TRACKED_SEGMENTS = {"target", "node_modules", "__pycache__", ".astro", "dist"}
FORBIDDEN_TRACKED_SUFFIXES = (".log", ".pyc", ".pyo", ".o", ".obj", ".DS_Store")
ALLOWED_UNSAFE_PREFIXES = (
    "bindings/ffi/",
    "apps/chaft-cli/src/secret_input.rs",
    "benchmarks/",
)
FORBIDDEN_RUST_MACROS = re.compile(r"\b(?:todo|unimplemented|dbg)!\s*\(")
RELEASE_OUTPUT_REF_RE = re.compile(r"steps\.release\.outputs\.([a-zA-Z0-9_]+)")
RELEASE_VERSION_OUTPUT_KEY_RE = re.compile(r'\(\s*"([a-zA-Z0-9_]+)"\s*,\s*"[a-zA-Z0-9_]+"')


def git_tracked_files(root: Path = ROOT) -> list[str]:
    result = subprocess.run(
        ["git", "ls-files", "-z"],
        cwd=root,
        check=True,
        capture_output=True,
    )
    raw = result.stdout.decode("utf-8")
    return [entry for entry in raw.split("\0") if entry]


def check_tracked_artifacts(files: list[str], root: Path = ROOT) -> list[str]:
    findings: list[str] = []
    for rel in files:
        path = root / rel
        if path.is_symlink():
            findings.append(f"tracked-artifacts: symlink committed: {rel}")
        parts = set(Path(rel).parts)
        if parts & FORBIDDEN_TRACKED_SEGMENTS:
            findings.append(f"tracked-artifacts: build output committed: {rel}")
        if rel.endswith(FORBIDDEN_TRACKED_SUFFIXES) or Path(rel).name == ".DS_Store":
            findings.append(f"tracked-artifacts: forbidden artifact committed: {rel}")
    return findings


def collect_oversized_files(
    files: list[str],
    root: Path = ROOT,
    max_loc: int = DEFAULT_MAX_SOURCE_LOC,
) -> dict[str, int]:
    oversized: dict[str, int] = {}
    for rel in files:
        path = root / rel
        if path.suffix not in SOURCE_EXTENSIONS or not path.is_file():
            continue
        with path.open("rb") as handle:
            loc = sum(1 for _ in handle)
        if loc > max_loc:
            oversized[rel] = loc
    return dict(sorted(oversized.items()))


def check_rust_production_hygiene(files: list[str], root: Path = ROOT) -> list[str]:
    findings: list[str] = []
    for rel in files:
        if not rel.endswith(".rs"):
            continue
        if "/tests/" in f"/{rel}" or rel.endswith("/tests.rs") or rel.startswith("benchmarks/"):
            continue
        path = root / rel
        if not path.is_file():
            continue
        lines = path.read_text(encoding="utf-8").splitlines()
        in_test_mod = False
        for lineno, line in enumerate(lines, start=1):
            stripped = line.strip()
            if stripped == "#[cfg(test)]":
                in_test_mod = True
                continue
            if in_test_mod:
                continue
            if stripped.startswith("//"):
                continue
            if FORBIDDEN_RUST_MACROS.search(line):
                findings.append(
                    f"rust-panic-hygiene: forbidden macro in production code: {rel}:{lineno}"
                )
            if (
                not rel.startswith(ALLOWED_UNSAFE_PREFIXES)
                and re.search(r"\bunsafe\s*(\{|fn\b|impl\b|trait\b|extern\b)", stripped)
            ):
                findings.append(
                    f"rust-unsafe-boundary: unsafe outside allowed boundary: {rel}:{lineno}"
                )
    return findings


def check_workflow_release_outputs(files: list[str], root: Path = ROOT) -> list[str]:
    release_version_path = root / "tools/desktop/release-version.py"
    if not release_version_path.is_file():
        return []
    script_emitted = set(
        RELEASE_VERSION_OUTPUT_KEY_RE.findall(release_version_path.read_text(encoding="utf-8"))
    )
    findings: list[str] = []
    for rel in files:
        if not rel.startswith(".github/workflows/") or not rel.endswith((".yml", ".yaml")):
            continue
        path = root / rel
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        if "tools/desktop/release-version.py" not in text:
            continue
        emitted = set(script_emitted)
        for match in re.finditer(r'([a-zA-Z0-9_]+)=[^\n]*>>\s*"?\$?\{?GITHUB_OUTPUT\}?"?', text):
            emitted.add(match.group(1))
        for match in re.finditer(r'echo\s+"([a-zA-Z0-9_]+)=', text):
            emitted.add(match.group(1))
        for lineno, line in enumerate(text.splitlines(), start=1):
            for match in RELEASE_OUTPUT_REF_RE.finditer(line):
                key = match.group(1)
                if key not in emitted:
                    findings.append(
                        f"workflow-outputs: {rel}:{lineno} references steps.release.outputs.{key}, "
                        f"but workflow emits {sorted(emitted)}"
                    )
    return findings


def compare_oversized_against_baseline(
    current: dict[str, int],
    baseline: dict[str, int],
) -> list[str]:
    findings: list[str] = []
    for rel, loc in current.items():
        allowed = baseline.get(rel)
        if allowed is None:
            findings.append(
                f"file-size: new file exceeds {DEFAULT_MAX_SOURCE_LOC} LOC ({loc} LOC): {rel}"
            )
        elif loc > allowed:
            findings.append(
                f"file-size: oversized file grew from {allowed} to {loc} LOC: {rel}"
            )
    return findings


def run_checks(root: Path = ROOT, baseline_path: Path = BASELINE_PATH) -> tuple[list[str], dict[str, int]]:
    files = git_tracked_files(root)
    findings: list[str] = []
    findings.extend(check_tracked_artifacts(files, root))
    findings.extend(check_rust_production_hygiene(files, root))
    findings.extend(check_workflow_release_outputs(files, root))
    wire_sync_script = root / "tools/ci/check-wire-proto-sync.py"
    if wire_sync_script.is_file():
        import importlib.util

        spec = importlib.util.spec_from_file_location("check_wire_proto_sync", wire_sync_script)
        if spec and spec.loader:
            module = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(module)
            findings.extend(
                module.check_parity(
                    root / "proto/chaft/v1/event.proto",
                    root / "network/wire/src/messages.rs",
                )
            )
    ffi_header_script = root / "tools/ci/check-ffi-header.py"
    if ffi_header_script.is_file() and (root / "bindings/ffi/src/lib.rs").is_file():
        import importlib.util

        spec = importlib.util.spec_from_file_location("check_ffi_header", ffi_header_script)
        if spec and spec.loader:
            module = importlib.util.module_from_spec(spec)
            sys.modules[spec.name] = module
            spec.loader.exec_module(module)
            try:
                exports = module.collect_all_exports()
                findings.extend(
                    module.check_text_matches(
                        root / "bindings/ffi/ffi-exports.txt",
                        module.render_exports_txt(exports),
                        "ffi-exports.txt",
                    )
                )
                findings.extend(
                    module.check_text_matches(
                        root / "bindings/ffi/include/chaft_ffi.h",
                        module.render_header(exports),
                        "chaft_ffi.h",
                    )
                )
            except Exception as exc:  # noqa: BLE001
                findings.append(f"ffi-header: {exc}")
    oversized = collect_oversized_files(files, root)
    if baseline_path.is_file():
        baseline_doc = json.loads(baseline_path.read_text(encoding="utf-8"))
        baseline_files = baseline_doc.get("oversizedSourceFiles", {})
        findings.extend(compare_oversized_against_baseline(oversized, baseline_files))
    else:
        findings.append(f"file-size: missing baseline file {baseline_path}")
    return findings, oversized


def write_baseline(oversized: dict[str, int], baseline_path: Path = BASELINE_PATH) -> None:
    payload = {
        "schemaVersion": 1,
        "defaultMaxSourceLoc": DEFAULT_MAX_SOURCE_LOC,
        "oversizedSourceFiles": oversized,
    }
    baseline_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Chaft structural guardrails")
    parser.add_argument(
        "--update",
        action="store_true",
        help="Write current oversized-file line counts to the ratchet baseline",
    )
    args = parser.parse_args(argv)

    if args.update:
        files = git_tracked_files(ROOT)
        oversized = collect_oversized_files(files, ROOT)
        write_baseline(oversized, BASELINE_PATH)
        print(f"Updated {BASELINE_PATH.relative_to(ROOT)} ({len(oversized)} tracked oversized files).")
        return 0

    findings, _ = run_checks(ROOT, BASELINE_PATH)
    if findings:
        for finding in findings:
            print(finding, file=sys.stderr)
        print(f"Guardrails failed with {len(findings)} finding(s).", file=sys.stderr)
        return 1
    print("Guardrails passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
