#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
export PATH="$HOME/.local/bin:$HOME/.elan/bin:$PATH"

REQUIRE_MIRI=0
REQUIRE_KANI=0
REQUIRE_FUZZ=0
FUZZ_RUNS=50000

for arg in "$@"; do
  case "$arg" in
    --require-miri) REQUIRE_MIRI=1 ;;
    --require-kani) REQUIRE_KANI=1 ;;
    --require-fuzz) REQUIRE_FUZZ=1 ;;
    *)
      echo "usage: $0 [--require-miri] [--require-kani] [--require-fuzz]" >&2
      exit 2
      ;;
  esac
done

TLC_METADIR="$(mktemp -d "${TMPDIR:-/tmp}/chaft-tlc-states.XXXXXX")"
trap 'rm -rf "$TLC_METADIR"' EXIT

echo "==> [1/6] Running TLC on all 13 P0/P1 Green TLA+ specifications"
GREEN_SPECS=(
  "formal/tla/p0/PendingCommitCrash.tla:formal/tla/p0/PendingCommitCrash_Green.cfg"
  "formal/tla/p0/OpenMlsLifecycleAndRevocation.tla:formal/tla/p0/OpenMlsLifecycleAndRevocation_Green.cfg"
  "formal/tla/p0/TrustSnapshotAndSync.tla:formal/tla/p0/TrustSnapshotAndSync_Green.cfg"
  "formal/tla/p0/IrohConnectionPool.tla:formal/tla/p0/IrohConnectionPool_Green.cfg"
  "formal/tla/p1/StorageUpgradeAndMigrations.tla:formal/tla/p1/StorageUpgradeAndMigrations_Green.cfg"
  "formal/tla/p1/SearchIndexConsistency.tla:formal/tla/p1/SearchIndexConsistency_Green.cfg"
  "formal/tla/p1/BackupRestoreAtomicity.tla:formal/tla/p1/BackupRestoreAtomicity_Green.cfg"
  "formal/tla/p1/BlobLifecycleAndGC.tla:formal/tla/p1/BlobLifecycleAndGC_Green.cfg"
  "formal/tla/p1/InviteAndCompromise.tla:formal/tla/p1/InviteAndCompromise_Green.cfg"
  "formal/tla/p1/IdentityPersistenceAndCache.tla:formal/tla/p1/IdentityPersistenceAndCache_Green.cfg"
  "formal/tla/p1/JoinAccessEnvelopeProtocol.tla:formal/tla/p1/JoinAccessEnvelopeProtocol_Green.cfg"
  "formal/tla/p1/MirrorReplication.tla:formal/tla/p1/MirrorReplication_Green.cfg"
  "formal/tla/p1/ThresholdGovernance.tla:formal/tla/p1/ThresholdGovernance_Green.cfg"
)

for entry in "${GREEN_SPECS[@]}"; do
  spec="${entry%%:*}"
  cfg="${entry##*:}"
  spec_dir="$(dirname "$ROOT/$spec")"
  spec_file="$(basename "$spec")"
  cfg_path="$ROOT/$cfg"
  name="$(basename "$cfg" .cfg)"
  echo "  - TLC: $name"
  (
    cd "$spec_dir"
    "$ROOT/tools/formal/run-tlc.sh" -workers auto -metadir "$TLC_METADIR/$name" -config "$cfg_path" "$spec_file"
  )
done

echo "==> [2/6] Building Lean 4 formal proofs & verifying zero-sorry / axiom hygiene"
(
  cd "$ROOT/formal/lean"
  lake build
)
python3 - "$ROOT/formal/lean" <<'PY'
import pathlib, re, sys
root = pathlib.Path(sys.argv[1])
pattern = re.compile(r"\b(sorry|admit|axiom|native_decide)\b|@\[[^\]]*\bextern\b|\bextern\b")

def strip_lean_comments(text: str) -> str:
    out = []
    i = 0
    n = len(text)
    depth = 0
    in_line = False
    in_str = False
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if in_str:
            out.append(" " if ch != "\n" else "\n")
            if ch == "\\" and i + 1 < n:
                out.append(" " if nxt != "\n" else "\n")
                i += 2
                continue
            if ch == '"':
                in_str = False
            i += 1
        elif in_line:
            if ch == "\n":
                in_line = False
                out.append("\n")
            i += 1
        elif depth > 0:
            if ch == "/" and nxt == "-":
                depth += 1
                i += 2
            elif ch == "-" and nxt == "/":
                depth -= 1
                i += 2
            else:
                if ch == "\n":
                    out.append("\n")
                i += 1
        elif ch == '"':
            in_str = True
            out.append(" ")
            i += 1
        elif ch == "/" and nxt == "-":
            depth = 1
            i += 2
        elif ch == "-" and nxt == "-":
            in_line = True
            i += 2
        else:
            out.append(ch)
            i += 1
    return "".join(out)

violations = []
lean_files = []
root_file = root / "ChaftFormal.lean"
if root_file.is_file():
    lean_files.append(root_file)
for base in (root / "ChaftFormal", root / "Oracle"):
    lean_files.extend(sorted(base.rglob("*.lean")))

for path in lean_files:
    cleaned = strip_lean_comments(path.read_text(encoding="utf-8"))
    for lineno, line in enumerate(cleaned.splitlines(), start=1):
        for m in pattern.finditer(line):
            tok = m.group(1) or m.group(0)
            if tok == "axiom" and path.name == "CryptoAxioms.lean":
                continue
            violations.append(f"{path.relative_to(root)}:{lineno}: forbidden token '{tok}'")
if violations:
    print("\n".join(violations), file=sys.stderr)
    sys.exit(1)
print("Lean audit clean: 0 sorry, 0 admit, 0 native_decide/extern, axioms strictly isolated to CryptoAxioms.lean.")
PY

echo "==> [3/6] Building Lean 4 chaft-oracle & running Rust proptest differential suites"
(
  cd "$ROOT/formal/lean"
  lake build chaft-oracle
)
(
  cd "$ROOT"
  CHAFT_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p chaft-core --test lean_oracle_diff --test lean_oracle_threshold_diff
  CHAFT_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p chaft-media --test lean_oracle_diff
  CHAFT_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p chaft-crypto --test lean_oracle_diff
  CHAFT_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p chaft-wire --test lean_oracle_diff
)

echo "==> [4/6] Emitting Rust formal traces & validating against TLA+ trace specs (+ negative tests)"
(
  cd "$ROOT"
  cargo test --locked -p chaft-runtime --features formal-trace --test formal_trace_pending_commit
  cargo test --locked -p chaft-net-iroh --features formal-trace --test formal_trace_pool
  cargo test --locked -p chaft-mls --features formal-trace --test formal_trace_mls
  cargo test --locked -p chaft-net-direct --features formal-trace --test formal_trace_trust_sync
  python3 "$ROOT/tools/formal/validate-tla-traces.py" --with-negative-tests
)

echo "==> [5/6] Verifying protobuf schema parity & differential fuzz target"
(
  cd "$ROOT"
  CHAFT_REQUIRE_PROTOC=1 cargo test --locked -p chaft-wire --test proto_parity
  cargo check --manifest-path "$ROOT/fuzz/Cargo.toml" --locked
)
if [[ "$REQUIRE_FUZZ" -eq 1 ]]; then
  RUST_CHANNEL="$(sed -nE 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$ROOT/rust-toolchain.toml" | head -n1)"
  if [[ -z "$RUST_CHANNEL" ]]; then
    echo "error: unable to read channel from rust-toolchain.toml" >&2
    exit 1
  fi
  RUSTC_BOOTSTRAP=1 cargo "+${RUST_CHANNEL}" fuzz run wire_proto_diff --fuzz-dir "$ROOT/fuzz" -- -runs="$FUZZ_RUNS" -max_len=4096
fi

echo "==> [6/6] Running chaft-ffi-abi tests, Miri, and Kani checks"
(
  cd "$ROOT"
  cargo test --locked -p chaft-ffi-abi --lib
)
if cargo +nightly miri --version >/dev/null 2>&1; then
  (cd "$ROOT" && cargo +nightly miri test --locked -p chaft-ffi-abi --lib)
elif [[ "$REQUIRE_MIRI" -eq 1 ]]; then
  echo "error: Miri toolchain required (--require-miri) but unavailable" >&2
  exit 1
else
  echo "note: skipping Miri (nightly + miri not installed on runner)"
fi

if cargo kani --version >/dev/null 2>&1; then
  (cd "$ROOT" && cargo kani -p chaft-ffi-abi --lib)
elif [[ "$REQUIRE_KANI" -eq 1 ]]; then
  echo "error: cargo-kani required (--require-kani) but unavailable" >&2
  exit 1
else
  echo "note: skipping Kani (cargo-kani not installed on runner)"
fi

echo "All formal CI gates completed successfully."
