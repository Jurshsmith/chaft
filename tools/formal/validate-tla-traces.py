#!/usr/bin/env python3
"""Validate Rust formal-trace JSONL outputs against P0 TLA+ trace specs via TLC."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
P0_DIR = ROOT / "formal" / "tla" / "p0"
TRACE_SPEC_DIR = ROOT / "formal" / "tla" / "trace_specs"
RUN_TLC = ROOT / "tools" / "formal" / "run-tlc.sh"

STATES_RE = re.compile(
    r"(\d+)\s+states generated,\s+(\d+)\s+distinct states found"
)


@dataclass(frozen=True)
class TraceSpecTarget:
    name: str
    trace_file: str
    base_tla: str
    trace_tla: str
    trace_cfg: str


TARGETS: tuple[TraceSpecTarget, ...] = (
    TraceSpecTarget(
        name="PendingCommitCrash",
        trace_file="pending_commit.jsonl",
        base_tla="PendingCommitCrash.tla",
        trace_tla="PendingCommitCrashTrace.tla",
        trace_cfg="PendingCommitCrashTrace.cfg",
    ),
    TraceSpecTarget(
        name="IrohConnectionPool",
        trace_file="iroh_pool.jsonl",
        base_tla="IrohConnectionPool.tla",
        trace_tla="IrohConnectionPoolTrace.tla",
        trace_cfg="IrohConnectionPoolTrace.cfg",
    ),
    TraceSpecTarget(
        name="OpenMlsLifecycle",
        trace_file="openmls.jsonl",
        base_tla="OpenMlsLifecycleAndRevocation.tla",
        trace_tla="OpenMlsLifecycleTrace.tla",
        trace_cfg="OpenMlsLifecycleTrace.cfg",
    ),
    TraceSpecTarget(
        name="TrustSnapshotAndSync",
        trace_file="trust_sync.jsonl",
        base_tla="TrustSnapshotAndSync.tla",
        trace_tla="TrustSnapshotAndSyncTrace.tla",
        trace_cfg="TrustSnapshotAndSyncTrace.cfg",
    ),
)


def to_tla_literal(value: object) -> str:
    if isinstance(value, bool):
        return "TRUE" if value else "FALSE"
    if isinstance(value, int):
        return str(value)
    if isinstance(value, str):
        out: list[str] = ['"']
        for ch in value:
            code = ord(ch)
            if ch == "\\":
                out.append("\\\\")
            elif ch == '"':
                out.append('\\"')
            elif ch == "\n":
                out.append("\\n")
            elif ch == "\r":
                out.append("\\r")
            elif ch == "\t":
                out.append("\\t")
            elif ch == "\f":
                out.append("\\f")
            elif code < 0x20 or code == 0x7F:
                raise ValueError(f"Unsupported control character 0x{code:02x} in TLA+ string trace value")
            else:
                out.append(ch)
        out.append('"')
        return "".join(out)
    if isinstance(value, list):
        items = ", ".join(to_tla_literal(item) for item in value)
        return f"<<{items}>>"
    if isinstance(value, dict):
        fields = ", ".join(f"{k} |-> {to_tla_literal(v)}" for k, v in value.items())
        return f"[{fields}]"
    raise TypeError(f"Unsupported JSON value in trace: {type(value).__name__}")


def to_tla_set(items: list[str]) -> str:
    unique_sorted = sorted(set(items))
    return "{" + ", ".join(to_tla_literal(item) for item in unique_sorted) + "}"


def load_jsonl(path: Path) -> list[dict[str, object]]:
    if not path.is_file():
        raise FileNotFoundError(f"Missing trace file: {path}")
    records: list[dict[str, object]] = []
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        line = raw.strip()
        if not line:
            continue
        parsed = json.loads(line)
        if not isinstance(parsed, dict) or "action" not in parsed:
            raise ValueError(f"{path}:{lineno}: trace record must be a JSON object with 'action'")
        records.append(parsed)
    if not records:
        raise ValueError(f"{path}: trace file is empty")
    return records


def render_trace_data_tla(target: TraceSpecTarget, records: list[dict[str, object]]) -> str:
    tla_records = ",\n    ".join(to_tla_literal(rec) for rec in records)
    lines = [
        "----------------------------- MODULE TraceData -----------------------------",
        "EXTENDS Sequences, Integers",
        "",
        "Trace == <<",
        f"    {tla_records}",
        ">>",
        "",
    ]
    if target.name == "PendingCommitCrash":
        writers = [str(r["writer"]) for r in records if "writer" in r] or ["w1"]
        lines.append(f"TraceWriters == {to_tla_set(writers)}")
        lines.append(f"TraceMaxOps == {max(2, len(records) + 1)}")
    elif target.name == "IrohConnectionPool":
        endpoints = [str(r["ep"]) for r in records if r.get("ep") not in (None, "NONE")]
        if not endpoints:
            endpoints = ["ep1"]
        tasks = [str(r["task"]) for r in records if "task" in r] or ["t1"]
        conn_ids = [
            r["connId"]
            for r in records
            if isinstance(r.get("connId"), int) and not isinstance(r.get("connId"), bool)
        ]
        max_conn = max([2] + conn_ids)
        cache_limits = [
            r["cacheLimit"]
            for r in records
            if isinstance(r.get("cacheLimit"), int)
            and not isinstance(r.get("cacheLimit"), bool)
            and r["cacheLimit"] >= 1
        ]
        max_cache = max([1] + cache_limits)
        lines.append(f"TraceEndpoints == {to_tla_set(endpoints)}")
        lines.append(f"TraceTasks == {to_tla_set(tasks)}")
        lines.append(f"TraceMaxCache == {max_cache}")
        lines.append(f"TraceMaxConnId == {max_conn + 1}")
    elif target.name == "OpenMlsLifecycle":
        epochs = [
            r["epoch"]
            for r in records
            if isinstance(r.get("epoch"), int) and not isinstance(r.get("epoch"), bool)
        ]
        max_epoch = max([6, len(records) + 2] + epochs)
        lines.append(f"TraceMaxEpoch == {max_epoch}")
    lines.append(
        "============================================================================="
    )
    return "\n".join(lines) + "\n"


def run_tlc_on_records(
    target: TraceSpecTarget,
    records: list[dict[str, object]],
) -> tuple[int, str]:
    with tempfile.TemporaryDirectory(prefix=f"chaft-tla-{target.name}-") as tmp:
        tmp_dir = Path(tmp)
        metadir = tmp_dir / "states"
        metadir.mkdir(parents=True, exist_ok=True)

        shutil.copy2(P0_DIR / target.base_tla, tmp_dir / target.base_tla)
        shutil.copy2(TRACE_SPEC_DIR / target.trace_tla, tmp_dir / target.trace_tla)
        shutil.copy2(TRACE_SPEC_DIR / target.trace_cfg, tmp_dir / target.trace_cfg)
        (tmp_dir / "TraceData.tla").write_text(
            render_trace_data_tla(target, records),
            encoding="utf-8",
        )

        # Invoke TLC WITHOUT -deadlock so any illegal or out-of-order transition fails!
        proc = subprocess.run(
            [
                str(RUN_TLC),
                "-workers",
                "1",
                "-metadir",
                str(metadir),
                "-config",
                target.trace_cfg,
                target.trace_tla,
            ],
            cwd=tmp_dir,
            capture_output=True,
            text=True,
            check=False,
        )
        combined = (proc.stdout or "") + "\n" + (proc.stderr or "")
        return proc.returncode, combined


def parse_tlc_stats(output: str) -> str:
    match = STATES_RE.search(output)
    if match:
        return f"{match.group(1)} states generated, {match.group(2)} distinct"
    return "state count unavailable"


def build_negative_trace(
    target: TraceSpecTarget,
    records: list[dict[str, object]],
) -> tuple[str, list[dict[str, object]]]:
    mutated = [dict(rec) for rec in records]
    if target.name == "PendingCommitCrash":
        # Drop AcquireLockReadAndBegin so WriteKeyFile executes without lock.
        filtered = [rec for rec in mutated if not (rec.get("action") == "AcquireLockReadAndBegin" and rec.get("op") == 1)]
        if len(filtered) == len(mutated):
            filtered.insert(0, {"action": "WriteKeyFile", "writer": "w1", "op": 1, "epoch": 1, "rawEpoch": 2})
        return "WriteKeyFile without AcquireLockReadAndBegin/lock", filtered
    if target.name == "IrohConnectionPool":
        # Mutate RemoveAfterStreamError to close a wrong connId while claiming removed=true.
        for rec in mutated:
            if rec.get("action") == "RemoveAfterStreamError":
                rec["connId"] = 99
                rec["removed"] = True
                return "RemoveIfStableId closing wrong connId", mutated
        mutated.append({"action": "RemoveAfterStreamError", "task": "t1", "ep": "ep1", "connId": 99, "removed": True})
        return "RemoveIfStableId closing wrong connId", mutated
    if target.name == "OpenMlsLifecycle":
        # Insert duplicate AddMlsMember("alice", "bob") while bob already has a leaf.
        for idx, rec in enumerate(mutated):
            if rec.get("action") == "AddMlsMember":
                dup = dict(rec)
                dup["epoch"] = int(rec.get("epoch", 2)) + 1
                mutated.insert(idx + 1, dup)
                return "Duplicate AddMlsMember leaf added", mutated
        mutated.append({"action": "AddMlsMember", "actor": "alice", "target": "bob", "epoch": 2, "memberCount": 2})
        return "Duplicate AddMlsMember leaf added", mutated
    if target.name == "TrustSnapshotAndSync":
        # Forge acceptance of forged-root snapshot by Attacker.
        mutated.append({"action": "AttackerPublishesWithSnapshot"})
        return "Forged-root snapshot accepted", mutated
    raise ValueError(f"Unknown target {target.name}")


def is_expected_tlc_verification_failure(rc: int, output: str) -> bool:
    if rc not in {10, 11, 12, 13}:
        return False
    expected_markers = (
        "Error: Deadlock reached.",
        "Error: Invariant ",
        "Error: Temporal properties were violated.",
        "Error: Action property ",
        "Error: The following behavior constitutes a counter-example",
    )
    return any(marker in output for marker in expected_markers)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Validate formal-trace JSONL outputs with TLC")
    parser.add_argument(
        "--trace-dir",
        type=Path,
        default=ROOT / "target" / "formal-traces",
        help="Directory containing generated *.jsonl trace files",
    )
    parser.add_argument(
        "--with-negative-tests",
        action="store_true",
        help="Also generate one illegal trace per spec and assert TLC rejects it",
    )
    args = parser.parse_args(argv)
    trace_dir: Path = args.trace_dir
    if not trace_dir.is_absolute():
        trace_dir = (ROOT / trace_dir).resolve()

    failures: list[str] = []

    for target in TARGETS:
        trace_path = trace_dir / target.trace_file
        records = load_jsonl(trace_path)
        rc, output = run_tlc_on_records(target, records)
        stats = parse_tlc_stats(output)
        if rc == 0:
            print(f"[PASS] {target.name}: len={len(records)}, {stats}")
        else:
            print(f"[FAIL] {target.name}: len={len(records)}, rc={rc}\n{output}", file=sys.stderr)
            failures.append(f"positive:{target.name}")

        if args.with_negative_tests:
            reason, neg_records = build_negative_trace(target, records)
            neg_rc, neg_output = run_tlc_on_records(target, neg_records)
            neg_stats = parse_tlc_stats(neg_output)
            if is_expected_tlc_verification_failure(neg_rc, neg_output):
                print(
                    f"[PASS-NEG] {target.name} ({reason}): rejected by TLC (rc={neg_rc}, {neg_stats})"
                )
            else:
                print(
                    f"[FAIL-NEG] {target.name} ({reason}): expected TLC counterexample failure (rc={neg_rc})!\n{neg_output}",
                    file=sys.stderr,
                )
                failures.append(f"negative:{target.name}")

    if failures:
        print(f"Trace validation failed: {', '.join(failures)}", file=sys.stderr)
        return 1
    print("All TLA+ trace checks passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
