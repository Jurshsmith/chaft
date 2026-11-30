"""Crash-safe atomic file and JSON writers with fsync."""

from __future__ import annotations

import json
import os
from pathlib import Path
import tempfile
from typing import Mapping


def _fsync_parent_directory(parent: Path) -> None:
    flags = os.O_RDONLY
    if hasattr(os, "O_DIRECTORY"):
        flags |= os.O_DIRECTORY
    try:
        directory_fd = os.open(parent, flags)
    except OSError:
        return
    try:
        os.fsync(directory_fd)
    except OSError:
        pass
    finally:
        os.close(directory_fd)


def atomic_write_bytes(path: Path, content: bytes, *, mode: int = 0o644) -> None:
    target = Path(path).resolve()
    target.parent.mkdir(parents=True, exist_ok=True)
    descriptor, temporary_name = tempfile.mkstemp(
        dir=target.parent,
        prefix=f".{target.name}.",
        suffix=".tmp",
    )
    temporary = Path(temporary_name)
    try:
        with os.fdopen(descriptor, "wb") as handle:
            handle.write(content)
            handle.flush()
            os.fsync(handle.fileno())
        os.chmod(temporary, mode)
        os.replace(temporary, target)
        _fsync_parent_directory(target.parent)
    finally:
        if temporary.exists():
            temporary.unlink()


def atomic_write_json(
    path: Path,
    value: Mapping[str, object],
    *,
    sort_keys: bool = False,
    mode: int = 0o644,
) -> None:
    encoded = (
        json.dumps(value, indent=2, ensure_ascii=False, sort_keys=sort_keys) + "\n"
    ).encode("utf-8")
    atomic_write_bytes(path, encoded, mode=mode)
