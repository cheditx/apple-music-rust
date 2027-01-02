#!/usr/bin/env python3
"""Makes the list of measured headphones and the targets of `crates/am-headphones`.

    python3 scripts/headphone-list.py

Needs git and the network. Of AutoEq it takes the names of the files and the four
targets: the measurements themselves are downloaded by the app, one at a time.

The list is a text file: the commit, a line for each folder ("letter<TAB>folder"),
an empty line, then a line for each name ("name<TAB>letters of the folders it is in").
"""

import collections
import pathlib
import string
import subprocess
import sys
import tempfile

REPOSITORY = "https://github.com/jaakkopasanen/AutoEq"
COMMIT = "7ae0f56d53074872b028649617a22bbb4232feb7"
TARGETS = {
    "Harman in-ear 2019.csv": "harman-in-ear-2019.csv",
    "Harman in-ear 2019 without bass.csv": "harman-in-ear-2019-less-bass.csv",
    "Harman over-ear 2018.csv": "harman-over-ear-2018.csv",
    "Harman over-ear 2018 without bass.csv": "harman-over-ear-2018-less-bass.csv",
}
# Reviewers that aren't used, and those of whom only the in-ears are.
LEFT_OUT = {"rtings", "innerfidelity", "headphone.com legacy"}
LEFT_OUT_OVER_EAR = {"hypethesonics", "dhrme"}
# What git calls a file with nothing in it.
EMPTY = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391"

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "crates/am-headphones/assets"


def wanted(folder):
    """Whether the measurements in `folder` (reviewer, "data", type, rig...) are used."""
    reviewer, kind = folder[0].lower(), folder[2]
    return (
        reviewer not in LEFT_OUT
        and kind in ("in-ear", "over-ear")
        and not (kind == "over-ear" and reviewer in LEFT_OUT_OVER_EAR)
        and not any("5128" in part for part in folder)
    )


def main():
    with tempfile.TemporaryDirectory() as place:

        def git(*words):
            done = subprocess.run(["git", "-C", place, *words], check=True, stdout=subprocess.PIPE)
            return done.stdout

        git("init", "-q")
        git("remote", "add", "origin", REPOSITORY)
        git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", COMMIT)
        tree = git("ls-tree", "-r", "-z", COMMIT, "measurements").decode()
        targets = {ours: git("show", f"{COMMIT}:targets/{name}") for name, ours in TARGETS.items()}

    names = collections.defaultdict(list)
    for line in filter(None, tree.split("\0")):
        about, path = line.split("\t", 1)
        _, *folder, file = path.split("/")
        if len(folder) < 3 or folder[1] != "data" or not file.endswith(".csv"):
            continue
        if wanted(folder) and about.split()[2] != EMPTY:
            names[file.removesuffix(".csv")].append("/".join(folder))

    folders = sorted({folder for all_of_it in names.values() for folder in all_of_it})
    if len(folders) > len(string.ascii_letters):
        sys.exit("more folders than letters")
    letters = dict(zip(folders, string.ascii_letters))
    lines = [COMMIT, *(f"{letters[folder]}\t{folder}" for folder in folders), ""]
    for name in sorted(names):
        if "\t" in name or "\n" in name:
            sys.exit(f"a name the list can't hold: {name!r}")
        lines.append(f"{name}\t{''.join(sorted(letters[folder] for folder in names[name]))}")

    ASSETS.mkdir(parents=True, exist_ok=True)
    (ASSETS / "headphones.txt").write_bytes(("\n".join(lines) + "\n").encode())
    for ours, content in targets.items():
        (ASSETS / ours).write_bytes(content)
    print(f"{sum(map(len, names.values()))} entries, {len(names)} names, {len(folders)} folders")


if __name__ == "__main__":
    main()
