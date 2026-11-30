"""Strict SHA256SUMS parsing and formatting."""

from __future__ import annotations

from pathlib import Path
import re
from typing import Mapping

CHECKSUM_LINE_PATTERN = re.compile(r"([0-9a-f]{64})  ([^/\\\r\n]+)")


def parse_sha256sums(path: Path) -> dict[str, str]:
    rows: dict[str, str] = {}
    lines = path.read_text(encoding="utf-8").splitlines()
    for line_number, line in enumerate(lines, 1):
        if not line.strip():
            continue
        match = CHECKSUM_LINE_PATTERN.fullmatch(line)
        if match is None:
            raise ValueError(f"invalid {path.name} line {line_number}: {line!r}")
        digest, name = match.groups()
        if name in {".", ".."} or Path(name).name != name:
            raise ValueError(f"invalid filename on {path.name} line {line_number}: {name!r}")
        if name in rows:
            raise ValueError(f"duplicate {path.name} row for {name}")
        rows[name] = digest
    if not rows:
        raise ValueError(f"{path.name} must contain at least one artifact checksum")
    return rows


def format_sha256sums(rows: Mapping[str, str]) -> str:
    return "".join(f"{rows[name]}  {name}\n" for name in sorted(rows))
