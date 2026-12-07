# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Records what the Python that step 8 of proposals/done/measurement_api.md
deletes wrote, which the tests that replaced its oracles hold the Rust
programs to: of a checkout of a commit that still has the Python, the
source, whose tests are made to write into their undeclared outputs what
the Python wrote (`instrument`), run, and their outputs converted into the
recordings (`convert`):

    SOURCE=39f1a5b42  # main before step 8a, with the Python
    git worktree add /tmp/record "$SOURCE"
    bazel run //ledare/signoff:record_python -- instrument /tmp/record
    (cd /tmp/record && bazel test --jobs=16 --local_resources=cpu=16 \\
        //ledare/signoff:local_pool_test \\
        //ledare/signoff/electromigration:simulation_test)
    for test in ledare/signoff/local_pool_test \\
            ledare/signoff/electromigration/simulation_test; do
        mkdir -p "/tmp/dumps/$test"
        cp -rL --no-preserve=mode "/tmp/record/bazel-testlogs/$test/test.outputs/." \\
            "/tmp/dumps/$test"
    done
    bazel run //ledare/signoff:record_python -- convert /tmp/dumps "$PWD" "$SOURCE"
    bazel run //:format -- $(git status --porcelain --untracked-files=all | \\
        awk '/testdata.*txtpb$/ {print $2}')
    git worktree remove --force /tmp/record

It writes, in this checkout:

- ledare/signoff/testdata/local_pool_{mirror,mirror_unbiased}_gf180mcuD
  .readings.txtpb, the symmetry readings of the mirror under each spec as
  the Python's calibration and readings' program wrote them, but for their
  netlist's head and its cards' lines, which step 6.3 of
  proposals/done/pdk_packages.md edited for the mirror's typed extraction (their
  header says how), and which a new recording would undo;
- ledare/signoff/testdata/local_pool_diode_both_<check>_gf180mcuD
  .readings.binpb.gz, each check's readings of the inverter under the spec
  diode_both as the Python read them in process, compressed, whose SHA-256s
  and sizes it prints, which fixture_pools_test.py pins;
- ledare/signoff/electromigration/testdata/simulated_midway_gf180mcuD
  .readings.txtpb, the inverter's devices' currents at its DC state at the
  first and the last condition of its use, as the Python's operating point
  gave them in process (operating_point.py's `device_currents`), which
  simulated_test.py holds the pool's to.

It recorded the stages that the Python catalog planned of the planning
tool's test too, until step 6 of proposals/done/pdk_packages.md, whose plans
hold no request, deleted the test and the recording."""

from __future__ import annotations

import argparse
import gzip
import hashlib
import platform
import sys
from collections.abc import Callable, Sequence
from pathlib import Path

from google.protobuf import message as message_lib
from google.protobuf import text_format

from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry.symmetry_readings_pb2 import SymmetryReadings

_SPDX = (
    "# SPDX-FileCopyrightText: Lumiary AB\n# SPDX-License-Identifier: GPL-3.0-only\n\n"
)

# Where every instrumented test writes what the Python wrote.
_RECORDER = """

def _outputs():
    import os

    return Path(os.environ["TEST_UNDECLARED_OUTPUTS_DIR"])
"""

# The source's code that each instrumented file holds once, each by what
# replaces it, by the file.
_EDITS: dict[str, list[tuple[str, str]]] = {
    "ledare/signoff/local_pool_test.py": [
        (
            """                whole = (
                    python.whole()
                    if isinstance(python, ChannelReadings)
                    else python.complete()
                )
""",
            """                whole = (
                    python.whole()
                    if isinstance(python, ChannelReadings)
                    else python.complete()
                )
                (_outputs() / "diode_both").mkdir(exist_ok=True)
                (_outputs() / "diode_both" / f"{check}.binpb").write_bytes(
                    whole.SerializeToString(deterministic=True)
                )
""",
        ),
        (
            """        return readings.read_bytes()
""",
            """        (_outputs() / "symmetry").mkdir(exist_ok=True)
        (_outputs() / "symmetry" / f"{name}.binpb").write_bytes(
            readings.read_bytes()
        )
        return readings.read_bytes()
""",
        ),
    ],
    "ledare/signoff/electromigration/simulation_test.py": [
        (
            """            direct = operating_point.device_currents(
                state.testbench(spec, condition), spec.dut, condition
            )
""",
            """            direct = operating_point.device_currents(
                state.testbench(spec, condition), spec.dut, condition
            )
            from ledare.signoff.readings import currents_part
            from ledare.signoff.readings_pb2 import PoolReadings

            (_outputs() / "dc_currents").mkdir(exist_ok=True)
            by_name = {
                device: {t: direct[device][t] for t in sorted(direct[device])}
                for device in sorted(direct)
            }
            recorded = PoolReadings(
                read=True,
                currents=currents_part(
                    {At("midway", condition.describe()): by_name}
                ),
            )
            (
                _outputs()
                / "dc_currents"
                / f"{conditions.index(condition)}.binpb"
            ).write_bytes(recorded.SerializeToString(deterministic=True))
""",
        ),
    ],
}


def instrument(checkout: Path) -> None:
    """Makes the source's two tests, in `checkout`, write what the Python
    wrote into their undeclared outputs: each edit's code, which the file
    holds once, replaced, and the recorder before its main."""
    main = 'if __name__ == "__main__":'
    for name, edits in _EDITS.items():
        path = checkout / name
        text = path.read_text()
        for code, replaced in edits:
            if text.count(code) != 1:
                raise ValueError(f"{path} doesn't hold this once:\n{code}")
            text = text.replace(code, replaced)
        if text.count(main) != 1:
            raise ValueError(f"{path} has no main to record before")
        path.write_text(text.replace(main, _RECORDER.lstrip("\n") + "\n\n" + main))


def _write(path: Path, message: message_lib.Message, head: Sequence[str]) -> None:
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        _SPDX
        + f"# proto-file: {descriptor.file.name}\n"
        + f"# proto-message: {descriptor.full_name}\n"
        + "".join(f"# {line}\n" for line in head)
        + text_format.MessageToString(message, as_utf8=True)
    )


def convert(dumps: Path, checkout: Path, source: str) -> None:
    """The recordings in `checkout`, of what the instrumented tests of the
    commit `source` wrote into `dumps`."""
    recorded_at = f"recorded at {source} on {platform.machine()}"
    local = dumps / "ledare/signoff/local_pool_test"
    for name in ("mirror", "mirror_unbiased"):
        _write(
            checkout
            / f"ledare/signoff/testdata/local_pool_{name}_gf180mcuD.readings.txtpb",
            SymmetryReadings.FromString(
                (local / "symmetry" / f"{name}.binpb").read_bytes()
            ),
            [
                "The symmetry readings of local_pool_test.py's mirror under the",
                f"spec {name}, as the Python wrote them (calibration.py's",
                "`catalog`, preparation.py's `local` and symmetry/read.py),",
                f"{recorded_at} before step 8 of proposals/done/measurement_api.md",
                "deleted them: don't edit it, record it again",
                "(ledare/signoff/record_python.py).",
            ],
        )
    dc = dumps / "ledare/signoff/electromigration/simulation_test/dc_currents"
    midway = PoolReadings(read=True)
    for path in sorted(dc.iterdir(), key=lambda p: int(p.stem)):
        midway.currents.extend(PoolReadings.FromString(path.read_bytes()).currents)
    _write(
        checkout / "ledare/signoff/electromigration/testdata/simulated_midway_gf180mcuD"
        ".readings.txtpb",
        midway,
        [
            "The inverter's devices' currents at its DC state midway, at the",
            "first and the last condition of its use at 125 \u00b0C, as the",
            "Python's operating point gave them in process",
            f"(operating_point.py's `device_currents`), {recorded_at} before",
            "step 8 of proposals/done/measurement_api.md deleted it: don't edit it,",
            "record it again (ledare/signoff/record_python.py).",
        ],
    )
    for path in sorted((local / "diode_both").iterdir()):
        data = path.read_bytes()
        name = f"local_pool_diode_both_{path.stem}_gf180mcuD.readings.binpb.gz"
        (checkout / "ledare/signoff/testdata" / name).write_bytes(
            gzip.compress(data, compresslevel=9, mtime=0)
        )
        print(f'"{path.stem}": ("{hashlib.sha256(data).hexdigest()}", {len(data)}),')


_COMMANDS: dict[str, Callable[[argparse.Namespace], None]] = {
    "instrument": lambda args: instrument(Path(args.paths[0])),
    "convert": lambda args: convert(
        Path(args.paths[0]), Path(args.paths[1]), args.paths[2]
    ),
}


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("command", choices=sorted(_COMMANDS))
    parser.add_argument("paths", nargs="+")
    args = parser.parse_args(argv)
    expected = {"instrument": 1, "convert": 3}[args.command]
    if len(args.paths) != expected:
        parser.error(f"{args.command} takes {expected} arguments")
    _COMMANDS[args.command](args)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
