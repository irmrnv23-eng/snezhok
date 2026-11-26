#!/usr/bin/env python3
"""Package Snezhok sources into a zip for upload to GitHub.

- restores icons into crates/snow-app/icons if the sandbox lost them
- generates Cargo.lock if missing (reproducible CI builds)
- skips build junk (target/, __pycache__)
"""
from __future__ import annotations

import os
import subprocess
import sys
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)                      # .../download/snezhok
OUT = os.path.abspath(os.path.join(ROOT, "..", "snezhok-src-v0.1.0.zip"))
BACKUP = os.path.abspath(os.path.join(ROOT, "..", "..", "assets_backup", "snezhok-icons"))
ICONS = ("icon.ico", "preview.png")

SKIP_DIRS = {"target", "__pycache__", ".git", "artifacts"}


def restore_icons() -> None:
    dest = os.path.join(ROOT, "crates", "snow-app", "icons")
    os.makedirs(dest, exist_ok=True)
    missing = [n for n in ICONS if not os.path.exists(os.path.join(dest, n))]
    if not missing:
        return
    for name in missing:
        src = os.path.join(BACKUP, name)
        if os.path.exists(src):
            with open(src, "rb") as f:
                data = f.read()
            with open(os.path.join(dest, name), "wb") as f:
                f.write(data)
            print("restored", name)
        else:
            sys.exit(f"icon missing everywhere: {name} — run make_icons.py first")


def ensure_lockfile() -> None:
    lock = os.path.join(ROOT, "Cargo.lock")
    if os.path.exists(lock):
        return
    env = dict(os.environ)
    env.setdefault("CARGO_HOME", "/home/z/my-project/.cargo")
    subprocess.run(["cargo", "generate-lockfile"], cwd=ROOT, check=True, env=env)
    print("Cargo.lock generated")


def collect_files() -> list[str]:
    files: list[str] = []
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for fn in filenames:
            if fn.endswith((".zip", ".pyc")):
                continue
            files.append(os.path.join(dirpath, fn))
    return sorted(files)


def main() -> None:
    restore_icons()
    ensure_lockfile()
    files = collect_files()
    if os.path.exists(OUT):
        os.remove(OUT)
    with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED) as z:
        for path in files:
            arc = os.path.join("snezhok", os.path.relpath(path, ROOT))
            z.write(path, arc)
    size = os.path.getsize(OUT)
    print(f"{OUT}: {len(files)} files, {size / 1024:.0f} KiB")


if __name__ == "__main__":
    main()
