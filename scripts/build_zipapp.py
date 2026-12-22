#!/usr/bin/env python3
"""Build zero-dependency single-file executable `dist/lx` via Python zipapp."""

from __future__ import annotations

import shutil
import stat
import tempfile
import zipapp
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC_PKG = ROOT / "src" / "lx"
PACKS_DIR = ROOT / "packs"
DIST_DIR = ROOT / "dist"
OUT_FILE = DIST_DIR / "lx"


def build() -> Path:
    DIST_DIR.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="lx_build_") as td:
        stage = Path(td)
        shutil.copytree(SRC_PKG, stage / "lx", ignore=shutil.ignore_patterns("__pycache__", "*.pyc"))
        shutil.copytree(PACKS_DIR, stage / "lx_packs")
        zipapp.create_archive(
            stage,
            target=OUT_FILE,
            interpreter="/usr/bin/env python3",
            main="lx.cli:main",
            compressed=True,
        )
    mode = OUT_FILE.stat().st_mode
    OUT_FILE.chmod(mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    return OUT_FILE


if __name__ == "__main__":
    out = build()
    print(f"Built {out} ({out.stat().st_size:,} bytes)")
