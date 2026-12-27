#!/usr/bin/env python3
"""Compare Cargo's local build inputs with the reviewed release list."""
import os
from pathlib import Path
import re
import shlex
import sys

root = Path(__file__).resolve().parents[1]
if sys.argv[1:] == ["--source"]:
    manifest = root / "SOURCE-SHA256SUMS"
    entries = manifest.read_text().splitlines()
    if not entries or any(not re.fullmatch(r"[0-9a-f]{64}  [\w./-]+", s) for s in entries):
        raise SystemExit("Malformed source manifest")
    expected = [s[66:] for s in entries]
    if sorted(set(expected)) != expected:
        raise SystemExit("Source manifest must list each file once")
    # Cargo output and manual dependencies are created after extraction.
    generated = {".git", "dist", "rivet/core/target", "examples/rust-consumer/target", "docs/node_modules"}
    actual = set()
    for directory, folders, files in os.walk(root):
        p = Path(directory)
        for folder in folders.copy():
            subdir = p / folder
            if subdir.is_symlink():
                raise SystemExit("Expected a regular directory in the source snapshot")
            if subdir.relative_to(root).as_posix() in generated:
                folders.remove(folder)
        for filename in files:
            item = p / filename
            if not item.is_file() or item.is_symlink():
                raise SystemExit("Expected regular source files")
            if item != manifest:
                actual.add(item.relative_to(root).as_posix())
    if actual != set(expected):
        print("Unexpected files:", sorted(actual - set(expected)), file=sys.stderr)
        print("Missing files:", sorted(set(expected) - actual), file=sys.stderr)
        raise SystemExit("Use a fresh source snapshot for packaging.")
    print(f"{len(actual)} payload files match the source manifest.")
    raise SystemExit(0)

allowed = (root / "scripts/release-inputs.txt").read_text().splitlines()
if allowed != sorted(set(allowed)):
    raise SystemExit("Expected a sorted list of unique release inputs.")
line = Path(sys.argv[1]).read_text().splitlines()[0]
deps = set()
for entry in shlex.split(line.split(": ", 1)[1]):
    path = Path(entry).resolve(strict=True)
    if not path.is_relative_to(root):
        raise SystemExit("An undeclared file outside the release tree was included.")
    deps.add(path.relative_to(root).as_posix())
if deps != set(allowed):
    print("Unexpected inputs:", sorted(deps - set(allowed)), file=sys.stderr)
    print("Missing inputs:", sorted(set(allowed) - deps), file=sys.stderr)
    raise SystemExit("Build inputs changed. Review them before packaging.")
print(f"{len(deps)} local build inputs matched the release list.")
