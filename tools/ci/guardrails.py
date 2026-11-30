#!/usr/bin/env python3
"""Repository structural guardrails for Chaft.

Usage:
    python3 tools/ci/guardrails.py            # verify against baseline
    python3 tools/ci/guardrails.py --update   # update baseline (ratchet)
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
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


@dataclass
class _RustScanState:
    block_comment_depth: int = 0
    in_string: bool = False
    raw_string_hashes: int | None = None


def _strip_rust_comments_and_literals(
    line: str, state: _RustScanState
) -> tuple[str, _RustScanState]:
    out: list[str] = []
    i = 0
    n = len(line)
    block_comment_depth = state.block_comment_depth
    in_string = state.in_string
    raw_string_hashes = state.raw_string_hashes

    while i < n:
        if block_comment_depth > 0:
            if line[i] == "/" and i + 1 < n and line[i + 1] == "*":
                block_comment_depth += 1
                i += 2
            elif line[i] == "*" and i + 1 < n and line[i + 1] == "/":
                block_comment_depth -= 1
                i += 2
            else:
                i += 1
            continue

        if raw_string_hashes is not None:
            closing = '"' + ("#" * raw_string_hashes)
            end = line.find(closing, i)
            if end == -1:
                break
            raw_string_hashes = None
            i = end + len(closing)
            continue

        if in_string:
            if line[i] == "\\":
                i += 2 if i + 1 < n else 1
            elif line[i] == '"':
                in_string = False
                i += 1
            else:
                i += 1
            continue

        ch = line[i]
        if ch == "/" and i + 1 < n and line[i + 1] == "/":
            break
        if ch == "/" and i + 1 < n and line[i + 1] == "*":
            block_comment_depth = 1
            i += 2
            continue
        # Raw string literal (single- or multi-line): r"...", r#"..."#, br#"..."#, cr#"..."#
        if ch in ("r", "b", "c") and (i == 0 or not (line[i - 1].isalnum() or line[i - 1] == "_")):
            j = i + 1 if ch == "r" else (i + 2 if i + 1 < n and line[i + 1] == "r" else -1)
            if j != -1:
                hashes = 0
                while j < n and line[j] == "#":
                    hashes += 1
                    j += 1
                if j < n and line[j] == '"':
                    raw_string_hashes = hashes
                    i = j + 1
                    continue
        if ch == '"':
            in_string = True
            i += 1
            continue
        if ch == "'" and i + 2 < n:
            if line[i + 1] == "\\":
                close_quote = line.find("'", i + 3)
                if close_quote != -1:
                    i = close_quote + 1
                    continue
            if line[i + 1] != "\\" and line[i + 2] == "'":
                i += 3
                continue
        out.append(ch)
        i += 1

    return "".join(out), _RustScanState(
        block_comment_depth=block_comment_depth,
        in_string=in_string,
        raw_string_hashes=raw_string_hashes,
    )


def _consume_cfg_test_item_header(code: str) -> tuple[bool, int]:
    """Return (still_pending, brace_depth) after scanning a line of a #[cfg(test)] item."""
    stripped = code.strip()
    if not stripped or stripped.startswith("#["):
        return True, 0
    if "{" in stripped:
        depth = stripped.count("{") - stripped.count("}")
        return False, max(0, depth)
    if stripped.endswith(";"):
        return False, 0
    return True, 0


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
        scan_state = _RustScanState()
        pending_cfg_test = False
        test_brace_depth = 0
        for lineno, line in enumerate(lines, start=1):
            code, scan_state = _strip_rust_comments_and_literals(line, scan_state)
            stripped = code.strip()
            if test_brace_depth > 0:
                test_brace_depth = max(0, test_brace_depth + code.count("{") - code.count("}"))
                continue
            if pending_cfg_test:
                pending_cfg_test, test_brace_depth = _consume_cfg_test_item_header(code)
                continue
            if stripped.startswith("#[cfg(test)]"):
                remainder = stripped[len("#[cfg(test)]") :].strip()
                if remainder:
                    pending_cfg_test, test_brace_depth = _consume_cfg_test_item_header(remainder)
                else:
                    pending_cfg_test = True
                continue
            if not stripped:
                continue
            if FORBIDDEN_RUST_MACROS.search(code):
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
                exports = module.collect_all_exports(root / "bindings" / "ffi" / "src")
                findings.extend(
                    module.check_text_matches(
                        root / "bindings/ffi/ffi-exports.txt",
                        module.render_exports_txt(exports),
                        "ffi-exports.txt",
                        repo_root=root,
                    )
                )
                findings.extend(
                    module.check_text_matches(
                        root / "bindings/ffi/include/chaft_ffi.h",
                        module.render_header(exports),
                        "chaft_ffi.h",
                        repo_root=root,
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
