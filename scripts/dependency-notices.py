#!/usr/bin/env python3
"""Regenerate the release inventory from pinned local packages. No downloads."""
import argparse
import json
import re
import subprocess
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-unknown-linux-gnu"


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def collect():
    packages = json.loads(command(
        "cargo", "metadata", "--format-version", "1", "--offline", "--locked",
        "--filter-platform", TARGET, "--manifest-path", "rivet/core/Cargo.toml",
        "--no-default-features", "--features", "server",
    ))["packages"]
    versions = sorted((p for p in packages if p["source"]), key=lambda p: (p["name"], p["version"]))
    texts = {}
    index = []

    def link(label, text):
        if not text.strip():
            raise ValueError("Missing license text for " + label)
        content = text.strip()
        seq = texts.setdefault(content, len(texts) + 1)
        return f"{label} [{seq}]"

    rust = Path(command("rustc", "--print", "sysroot")) / "share/doc/rust"
    for pkg in versions:
        base = Path(pkg["manifest_path"]).parent
        notices = []
        for f in sorted(base.iterdir()):
            if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "PATENTS")):
                text = f.read_text()
                if f.stat().st_size == 0 and pkg["name"] == "sha2-const-stable" and pkg["version"] == "0.1.0":
                    if "Apache-2.0" not in pkg["license"]:
                        raise ValueError("Unexpected crate license")
                    text = (rust / "licenses/Apache-2.0.txt").read_text()
                    notices.append(link("Apache-2.0 (declared in Cargo.toml, empty upstream LICENSE.md)", text))
                else:
                    notices.append(link(f.name, text))
        if not notices or not pkg["license"]:
            raise ValueError("Review required for " + pkg["name"])
        name, version = pkg["name"], pkg["version"]
        index.append(f"{name} {version}   {pkg['license']}\n  https://crates.io/crates/{name}/{version}\n  " + ", ".join(notices))
    marked = ROOT / "docs/node_modules/marked"
    locked = json.loads((ROOT / "docs/package-lock.json").read_text())["packages"]["node_modules/marked"]
    if json.loads((marked / "package.json").read_text())["version"] != locked["version"]:
        raise ValueError("Check the marked version")
    index.append("marked " + locked["version"] + " (manual build)   " + link("LICENSE", (marked / "LICENSE").read_text()))
    class NoticeText(HTMLParser):
        def __init__(self):
            super().__init__()
            self.items = []
        def handle_data(self, data):
            self.items.append(data)
        def handle_starttag(self, tag, attrs):
            if tag in {"p", "li", "div", "h1", "h2", "h3", "br", "pre"}:
                self.items.append("\n")
    std = NoticeText()
    std.feed((rust / "COPYRIGHT-library.html").read_text())
    std.close()
    index.append(command("rustc", "-V") + "   " + link("Rust standard library notices",
        re.sub(r"\n[ \t]*\n(?:[ \t]*\n)+", "\n\n", "".join(std.items))))
    result = [f"RIVET build notices for {TARGET}\n{len(versions)} locked Cargo dependencies including build and test dependencies.",
              "\n".join(index)]
    result.extend(f"[{n}]\n{text}" for text, n in texts.items())
    return re.sub(r"[ \t]+\n", "\n", "\n\n".join(result)) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    opts = parser.parse_args()
    target = ROOT / "DEPENDENCIES.txt"
    text = collect()
    if opts.check:
        if target.read_text() != text:
            raise SystemExit("Regenerate dependency notices with the release toolchain.")
    else:
        target.write_text(text)
    print(text.splitlines()[1])
