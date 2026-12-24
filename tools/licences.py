#!/usr/bin/env python3
"""Collect the licence texts of everything linked into a program we ship.

    ./tools/licences.py <package> <output file> [--manifest-path Cargo.toml]
                        [--check]

MIT, BSD, ISC, Apache and the font licences all ask for one thing: that their
text travels with the copy. This reads which crates the shipped targets link
(`cargo tree`, so dev and build tools are left out), takes the licence files
from each crate's own source, and writes one file with every distinct text
once, under the crates it covers.

It fails rather than guessing: a crate with neither a licence file nor a
standard text for its licence is named and nothing is written. `--check`
writes nothing and fails when the committed file is out of date.
"""
import argparse
import collections
import json
import pathlib
import re
import subprocess
import sys

TARGETS = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-gnu"]
NAMES = re.compile(r"^(licen[sc]e|copying|copyright|notice|ofl|ufl|unlicense)", re.I)
# Folders in which a crate keeps the terms of what it carries, fonts included.
FOLDERS = ("licenses", "LICENSES", "license", "fonts")
HERE = pathlib.Path(__file__).resolve().parent


def cargo(*args):
    done = subprocess.run(["cargo", *args], capture_output=True, text=True)
    if done.returncode:
        sys.exit(done.stderr)
    return done.stdout


def linked(package, manifest):
    """Name and version of each crate in the shipped binaries."""
    found = set()
    for target in TARGETS:
        out = cargo("tree", "--locked", "--manifest-path", manifest, "-p", package,
                    "--target", target, "-e", "normal", "--prefix", "none",
                    "--format", "{p}")
        for line in out.splitlines():
            words = line.split()
            if len(words) >= 2:
                found.add((words[0], words[1].lstrip("v")))
    return found


def texts_of(folder):
    """The licence files of one crate, as text."""
    places = [folder, *(folder / name for name in FOLDERS)]
    for place in places:
        if not place.is_dir():
            continue
        for path in sorted(place.iterdir()):
            named = NAMES.match(path.name) or (place.name != "fonts" and place != folder)
            named = named or (place.name == "fonts" and path.suffix == ".txt")
            if named and path.is_file() and path.stat().st_size < 200_000 \
                    and path.suffix not in (".rs", ".toml", ".html", ".py", ".ttf"):
                yield path.read_text(encoding="utf-8", errors="replace").strip()


def standard(licence, authors, name):
    """The published text, for a crate that names a licence but ships none."""
    for choice in ("MIT", "Apache-2.0", "Zlib", "ISC", "BSD-3-Clause", "BSL-1.0", "CC0-1.0"):
        if re.search(rf"(^|[^\w.-]){re.escape(choice)}($|[^\w.-])", licence or ""):
            path = HERE / "licence-texts" / f"{choice}.txt"
            if path.is_file():
                who = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in authors)
                return path.read_text(encoding="utf-8").strip().replace(
                    "{holder}", who or f"the {name} authors")
    return None


def main():
    ask = argparse.ArgumentParser()
    ask.add_argument("package")
    ask.add_argument("output", type=pathlib.Path)
    ask.add_argument("--manifest-path", default="Cargo.toml")
    ask.add_argument("--extra", type=pathlib.Path, action="append", default=[],
                     help="a folder of notices for things that are not crates")
    ask.add_argument("--check", action="store_true")
    args = ask.parse_args()

    meta = json.loads(cargo("metadata", "--locked", "--format-version", "1",
                            "--manifest-path", args.manifest_path))
    ours = set(meta["workspace_members"])
    wanted = linked(args.package, args.manifest_path)
    covers = collections.defaultdict(list)
    crates, silent = 0, []
    for package in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        key = (package["name"], package["version"])
        if key not in wanted or package["id"] in ours or package["source"] is None:
            continue
        crates += 1
        texts = list(texts_of(pathlib.Path(package["manifest_path"]).parent))
        if not texts:
            text = standard(package["license"], package["authors"], package["name"])
            texts = [text] if text else []
        if not texts:
            silent.append(f"{key[0]} {key[1]} ({package['license']})")
        label = f"{key[0]} {key[1]}  [{package['license'] or 'see the text'}]"
        for text in dict.fromkeys(texts):
            covers[text].append(label)
    if silent:
        sys.exit("no licence text for:\n  " + "\n  ".join(silent))

    rule = "=" * 78
    out = [f"Third-party software in {args.package}", "",
           f"{crates} libraries are built into this program. Each is the work of its",
           "own authors and is used under the terms below."]
    for folder in args.extra:
        for path in sorted(folder.glob("*.txt")):
            out += ["", rule, path.read_text(encoding="utf-8").strip()]
    for text, labels in sorted(covers.items(), key=lambda kv: (-len(kv[1]), kv[1])):
        out += ["", rule, *labels, "-" * 78, text]
    whole = "\n".join(line.rstrip() for line in "\n".join(out).splitlines()) + "\n"

    if args.check:
        same = args.output.is_file() and args.output.read_text(encoding="utf-8") == whole
        sys.exit(0 if same else f"{args.output} is out of date: run this without --check")
    args.output.write_text(whole, encoding="utf-8")
    print(f"{args.output}: {crates} libraries, {len(covers)} texts, {len(whole) // 1024} KiB")


if __name__ == "__main__":
    main()
