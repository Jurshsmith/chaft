#!/usr/bin/env python3
"""Verifies 100% schema parity between proto/chaft/v1/event.proto and network/wire/src/lib.rs."""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROTO_PATH = ROOT / "proto/chaft/v1/event.proto"
WIRE_RS_PATH = ROOT / "network/wire/src/messages.rs"


def parse_proto(text: str) -> tuple[dict[str, dict[int, str]], dict[str, dict[int, str]]]:
    messages: dict[str, dict[int, str]] = {}
    enums: dict[str, dict[int, str]] = {}
    stack: list[tuple[str, str]] = []
    for raw_line in text.splitlines():
        line = raw_line.split("//", 1)[0].strip()
        if not line:
            continue
        msg_match = re.match(r"^message\s+(\w+)\s*\{(.*)$", line)
        if msg_match:
            name = msg_match.group(1)
            messages[name] = {}
            if not msg_match.group(2).strip().endswith("}"):
                stack.append(("message", name))
            continue
        enum_match = re.match(r"^enum\s+(\w+)\s*\{$", line)
        if enum_match:
            name = enum_match.group(1)
            enums[name] = {}
            stack.append(("enum", name))
            continue
        if re.match(r"^oneof\s+\w+\s*\{$", line):
            stack.append(("oneof", stack[-1][1] if stack else ""))
            continue
        if line == "}":
            if stack:
                stack.pop()
            continue
        if not stack:
            continue
        kind, owner = stack[-1]
        if kind in ("message", "oneof"):
            field_match = re.match(
                r"^(?:optional\s+|repeated\s+)?[\w.]+\s+(\w+)\s*=\s*(\d+)\s*;$",
                line,
            )
            if field_match:
                messages[owner][int(field_match.group(2))] = field_match.group(1)
        elif kind == "enum":
            val_match = re.match(r"^(\w+)\s*=\s*(\d+)\s*;$", line)
            if val_match:
                enums[owner][int(val_match.group(2))] = val_match.group(1)
    return messages, enums


def parse_rust_wire(text: str) -> tuple[dict[str, dict[int, str]], dict[str, dict[int, str]]]:
    messages: dict[str, dict[int, str]] = {}
    enums: dict[str, dict[int, str]] = {}
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        line = lines[i].strip()
        struct_match = re.match(r"^pub struct Wire(\w+)\s*(\{\})?", line)
        if struct_match:
            name = struct_match.group(1)
            messages[name] = {}
            if struct_match.group(2) == "{}":
                i += 1
                continue
            i += 1
            pending_tag: int | None = None
            while i < len(lines):
                inner = lines[i].strip()
                if inner == "}":
                    break
                tag_match = re.search(r'tag\s*=\s*"(\d+)"', inner)
                if tag_match:
                    pending_tag = int(tag_match.group(1))
                field_match = re.match(r"^pub\s+(\w+)\s*:", inner)
                if field_match and pending_tag is not None:
                    messages[name][pending_tag] = field_match.group(1)
                    pending_tag = None
                i += 1
            i += 1
            continue

        enum_match = re.match(r"^pub enum Wire(\w+)\s*\{", line)
        if enum_match:
            name = enum_match.group(1)
            if name == "Error":
                i += 1
                continue
            enums[name] = {}
            i += 1
            while i < len(lines):
                inner = lines[i].strip()
                if inner == "}":
                    break
                val_match = re.match(r"^(\w+)\s*=\s*(\d+)\s*,?$", inner)
                if val_match:
                    enums[name][int(val_match.group(2))] = val_match.group(1)
                i += 1
            i += 1
            continue

        if re.match(r"^pub mod wire_(\w+)\s*\{", line):
            mod_name = re.match(r"^pub mod wire_(\w+)\s*\{", line).group(1)
            owner = "".join(part.capitalize() for part in mod_name.split("_"))
            messages.setdefault(owner, {})
            i += 1
            pending_tag = None
            depth = 1
            while i < len(lines) and depth > 0:
                inner = lines[i].strip()
                depth += inner.count("{") - inner.count("}")
                tag_match = re.search(r'tag\s*=\s*"(\d+)"', inner)
                if tag_match:
                    pending_tag = int(tag_match.group(1))
                var_match = re.match(r"^(\w+)\s*\(", inner)
                if var_match and pending_tag is not None:
                    messages[owner][pending_tag] = var_match.group(1)
                    pending_tag = None
                i += 1
            continue
        i += 1
    return messages, enums


def check_parity(
    proto_path: Path = PROTO_PATH,
    wire_rs_path: Path = WIRE_RS_PATH,
) -> list[str]:
    findings: list[str] = []
    proto_msgs, proto_enums = parse_proto(proto_path.read_text(encoding="utf-8"))
    rust_msgs, rust_enums = parse_rust_wire(wire_rs_path.read_text(encoding="utf-8"))

    for name in sorted(set(proto_msgs) ^ set(rust_msgs)):
        if name not in proto_msgs:
            findings.append(f"proto-sync: message {name} exists in Rust wire but missing in event.proto")
        else:
            findings.append(f"proto-sync: message {name} exists in event.proto but missing in Rust wire")

    for name in sorted(set(proto_msgs) & set(rust_msgs)):
        p_tags = set(proto_msgs[name].keys())
        r_tags = set(rust_msgs[name].keys())
        if p_tags != r_tags:
            findings.append(
                f"proto-sync: message {name} tag mismatch: proto={sorted(p_tags)} vs rust={sorted(r_tags)}"
            )

    for name in sorted(set(proto_enums) ^ set(rust_enums)):
        if name not in proto_enums:
            findings.append(f"proto-sync: enum {name} exists in Rust wire but missing in event.proto")
        else:
            findings.append(f"proto-sync: enum {name} exists in event.proto but missing in Rust wire")

    for name in sorted(set(proto_enums) & set(rust_enums)):
        p_vals = set(proto_enums[name].keys())
        r_vals = set(rust_enums[name].keys())
        if p_vals != r_vals:
            findings.append(
                f"proto-sync: enum {name} values mismatch: proto={sorted(p_vals)} vs rust={sorted(r_vals)}"
            )

    return findings


def main() -> int:
    findings = check_parity()
    if findings:
        for finding in findings:
            print(finding, file=sys.stderr)
        return 1
    print("Wire/proto schema parity verified.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
