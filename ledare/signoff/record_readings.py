# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Records the readings that a pool check's fixtures' generator simulated in
its process (recordings.py): of each of the generator's simulated cases
(`SIMULATED` of `--module`), on each of its PDKs, simulated as the generator
did, into its package's testdata (`--package`, under the tree's root that
it's given), each file then laid out by the repository's textproto
formatter (//tools/format:textproto_format), as `bazel run //:format`
lays it out. Run each package's by hand, on x86, where the recordings are
held exactly, with Bazel's Python and the lockfile's libraries:

    bazel run //ledare/signoff/voltages:record_readings -- "$PWD"
"""

from __future__ import annotations

import argparse
import importlib
import subprocess
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.signoff import recordings

# The repository's textproto formatter, in the runfiles.
FORMATTER = ledare_runfiles.own_path("tools/format/textproto_format")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--module", required=True, help="the generator's module")
    parser.add_argument("--package", required=True, help="the generator's package")
    parser.add_argument("root", type=Path, help="the tree's root")
    known = parser.parse_args()
    simulated = importlib.import_module(known.module).SIMULATED
    paths = []
    for case, made in simulated.items():
        for pdk in made.pdks:
            path = known.root / known.package / "testdata" / recordings.name(case, pdk)
            path.write_text(recordings.written(made.readings(pdk)))
            paths.append(path)
    files = runfiles.Create()
    formatter = files.Rlocation(FORMATTER) if files is not None else None
    assert formatter is not None, f"{FORMATTER} is not in the runfiles"
    subprocess.run([formatter, "fix", *map(str, paths)], check=True)
    for path in paths:
        print(path)


if __name__ == "__main__":
    main()
