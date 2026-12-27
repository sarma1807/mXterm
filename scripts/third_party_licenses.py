#!/usr/bin/env python3
"""Prints the licences of everything compiled into the program.

  scripts/third_party_licenses.py >FILE

build_app.sh puts the result into the archive. It fails when a library has no
licence text, so that none is left out unnoticed.
"""

import html
import json
import os
import re
import subprocess
import sys
from pathlib import Path

os.chdir(Path(__file__).resolve().parent.parent)
TARGET = f"{os.uname().machine}-unknown-linux-gnu"
LICENSE_FILE = re.compile(r"(licen[sc]e|copying|copyright|notice|unlicense)", re.IGNORECASE)
RUST = Path("/usr/share/licenses/rust")
RUST_DOC = Path("/usr/share/doc/rust")
RUST_LIBRARY = [
    RUST_DOC / "COPYRIGHT-library.html",
    Path("/usr/share/licenses/rust-std-static/cargo-vendor.txt"),
    RUST / "LICENSE-MIT",
    RUST / "LICENSE-APACHE",
    RUST_DOC / "licenses/Unicode-3.0.txt",
]
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""
LINE = "=" * 78


def cargo(*arguments):
    return subprocess.run(
        ["cargo", *arguments], check=True, stdout=subprocess.PIPE, text=True
    ).stdout


def linked_packages():
    """The libraries in the release build, without build tools and test helpers."""
    metadata = json.loads(
        cargo("metadata", "--locked", "--format-version=1", f"--filter-platform={TARGET}")
    )
    known = {(p["name"], p["version"]): p for p in metadata["packages"]}
    tree = cargo(
        "tree", "--locked", "--edges=normal,no-proc-macro", f"--target={TARGET}",
        "--prefix=none", "--format={p}",
    )  # fmt: skip
    names = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    packages = [known[name, version.removeprefix("v")] for name, version in names]
    # This project itself is the only one without a source.
    return sorted((p for p in packages if p["source"]), key=lambda p: (p["name"], p["version"]))


def read(path):
    text = path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n")
    if path.suffix == ".html":
        text = html.unescape(re.sub(r"<style.*?</style>|<[^>]*>", "", text, flags=re.DOTALL))
        text = re.sub(r"\n\s*\n+", "\n\n", text)
    return text.strip("\n").rstrip()


def own_texts(package):
    folder = Path(package["manifest_path"]).parent
    files = {f for f in folder.iterdir() if f.is_file() and LICENSE_FILE.match(f.name)}
    if package["license_file"]:
        files.add(folder / package["license_file"])
    return [text for text in map(read, sorted(files)) if text]


def texts(package, packages):
    if found := own_texts(package):
        return found
    # Some projects publish the text with only one of their libraries.
    for other in packages:
        if package["repository"] and other["repository"] == package["repository"]:
            if other["license"] == package["license"] and (found := own_texts(other)):
                return found
    if "MIT" in re.split(r"\W+OR\W+|/", package["license"] or ""):
        authors = [re.sub(r"\s*<.*?>", "", author) for author in package["authors"]]
        holder = ", ".join(authors) or f"the {package['name']} authors"
        return [f"MIT License\n\nCopyright (c) {holder}\n\n{MIT}"]
    sys.exit(f"error: no licence text found for {package['name']} {package['version']}")


def main():
    packages = linked_packages()
    if len(packages) < 10:
        sys.exit("error: the list of libraries is implausibly short")
    missing = [str(path) for path in RUST_LIBRARY if not path.is_file()]
    if missing:
        sys.exit(f"error: Rust's own licence files are missing: {', '.join(missing)}")

    # Every different text once, with the libraries that use it.
    sections = []
    numbers = {}
    rows = []
    for package in packages:
        name = f"{package['name']} {package['version']}"
        source = package["repository"] or f"https://crates.io/crates/{package['name']}"
        used = []
        for text in texts(package, packages):
            # Copies often differ only in line breaks and indentation.
            key = " ".join(text.split())
            if key not in numbers:
                sections.append(([], text))
                numbers[key] = len(sections)
            if numbers[key] not in used:
                used.append(numbers[key])
                sections[numbers[key] - 1][0].append(f"{name}  {source}")
        rows.append((name, package["license"] or "see its text", used))
    first = len(sections) + 1
    for path in RUST_LIBRARY:
        sections.append(([f"The Rust Standard Library ({path.stem})"], read(path)))
    rust = "Apache-2.0 OR MIT, and others"
    rows.insert(0, ("Rust Standard Library", rust, list(range(first, len(sections) + 1))))

    print("THIRD-PARTY LICENCES\n")
    print("This program contains the open-source libraries in this summary. The numbers")
    print("in the last column refer to the full licence texts below it.\n")
    print("GTK, libadwaita, VTE, libsecret and other system libraries are not part of")
    print("this program or its archive. It uses the copies installed on your computer.\n")
    print(f"{LINE}\nSUMMARY: {len(rows)} libraries\n{LINE}\n")
    rows.insert(0, ("Library", "Licence", ["Full text"]))
    wide = [max(len(row[column]) for row in rows) for column in (0, 1)]
    for name, license_name, used in rows:
        print(f"{name:{wide[0]}}  {license_name:{wide[1]}}  {', '.join(map(str, used))}")
    print(f"\n{LINE}\nFULL LICENCE TEXTS\n{LINE}")
    for number, (users, text) in enumerate(sections, 1):
        print(f"\n{LINE}\n[{number}] Used by:")
        print("\n".join(f"  {user}" for user in users))
        print(f"{LINE}\n\n{text}")

main()
