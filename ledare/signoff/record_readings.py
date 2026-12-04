# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Records the readings of a pool check's fixtures (recordings.py): of each
of its package's simulated cases on a PDK, the readings of its check
(`--check`) that its pools' targets wrote (`--simulated`, recordings.py's
`Simulated`), into its package's testdata (`--package`, under the tree's
root that it's given), each file then laid out by the repository's
textproto formatter (//tools/format:textproto_format), as
`bazel run //:format` lays it out. Run each package's by hand, on x86,
where the recordings are held exactly, which builds the pools' targets
first:

    bazel run //ledare/toolbox/signoff/voltages:record_readings -- "$PWD"
"""

from __future__ import annotations

import argparse
import subprocess
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.signoff import recordings

# The repository's textproto formatter, in the runfiles.
FORMATTER = ledare_runfiles.own_path("tools/format/textproto_format")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--package", required=True, help="the fixtures' package")
    parser.add_argument("--check", required=True, help="the readings' check")
    parser.add_argument(
        "--simulated",
        action="append",
        default=[],
        type=recordings.Simulated.parse,
        help="a case's readings, <case>:<pdk>:<path in the runfiles>",
    )
    parser.add_argument("root", type=Path, help="the tree's root")
    known = parser.parse_args()
    paths = []
    for simulated in known.simulated:
        path = (
            known.root
            / known.package
            / "testdata"
            / recordings.name(simulated.case, simulated.pdk)
        )
        path.write_text(recordings.written(simulated.readings(known.check)))
        paths.append(path)
    files = runfiles.Create()
    formatter = files.Rlocation(FORMATTER) if files is not None else None
    assert formatter is not None, f"{FORMATTER} is not in the runfiles"
    subprocess.run([formatter, "fix", *map(str, paths)], check=True)
    for path in paths:
        print(path)


if __name__ == "__main__":
    main()
