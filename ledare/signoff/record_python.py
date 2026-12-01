# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Records what the Python that step 8 of proposals/done/measurement_api.md
deletes wrote, which the tests that replaced its oracles hold the Rust
programs and the loop of a pool's stages to: of a checkout of a commit that
still has the Python, the source, whose tests are made to write into their
undeclared outputs what the Python wrote (`instrument`), run, and their
outputs converted into the recordings (`convert`):

    SOURCE=39f1a5b42  # main before step 8a, with the Python
    git worktree add /tmp/record "$SOURCE"
    bazel run //ledare/signoff:record_python -- instrument /tmp/record
    (cd /tmp/record && bazel test --jobs=16 --local_resources=cpu=16 \\
        //ledare/signoff:local_pool_test //ledare/spec:preparation_test \\
        //ledare/spec/merge:copy_test \\
        //ledare/signoff/electromigration:simulation_test)
    for test in ledare/signoff/local_pool_test ledare/spec/preparation_test \\
            ledare/spec/merge/copy_test \\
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

- ledare/spec/testdata/stages.txtpb and ledare/spec/merge/testdata/copy.txtpb,
  the stages that the Python catalog planned of preparation_test.py's
  StagesTest's and copy_test.py's declarations, of the results that the
  tests made up (recorded_plans.proto);
- ledare/signoff/testdata/local_pool_mirror_35_samples.txtpb, the stages
  that it planned of local_pool_test.py's mirror's calibration of 35
  Monte Carlo samples, of ngspice's results on the recording's CPU;
- ledare/signoff/testdata/local_pool_{mirror,mirror_unbiased}_gf180mcuD
  .readings.txtpb, the symmetry readings of the mirror under each spec as
  the Python's calibration and readings' program wrote them;
- ledare/signoff/testdata/local_pool_diode_both_<check>_gf180mcuD
  .readings.binpb.gz, each check's readings of the inverter under the spec
  diode_both as the Python read them in process, compressed, whose SHA-256s
  and sizes it prints, which local_pool_test.py pins;
- ledare/signoff/electromigration/testdata/simulated_midway_gf180mcuD
  .readings.txtpb, the inverter's devices' currents at its DC state at the
  first and the last condition of its use, as the Python's operating point
  gave them in process (operating_point.py's `device_currents`), which
  simulated_test.py holds the pool's to.

Each stage holds its plan's SHA-256 and what its planner was handed, the
merged plan of the stage before and the results so far, which a replay
holds (ledare/spec/recorded_plans.py)."""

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
from ledare.sim import kernel, session_pb2
from ledare.spec import recorded_plans_pb2

_SPDX = (
    "# SPDX-FileCopyrightText: Lumiary AB\n# SPDX-License-Identifier: GPL-3.0-only\n\n"
)

# What every instrumented test writes a stage with: its plan, its requests,
# the merged plan of the stage before and the results so far, as its
# planner was handed them.
_RECORDER = '''

def _recorded_stage(out, plan, requests, previous, results):
    """Writes a stage into `out`, as its planner planned it."""
    import shutil

    out.mkdir(parents=True)
    (out / "plan.binpb").write_bytes(plan)
    shutil.copytree(requests, out / "requests")
    if previous is not None:
        (out / "previous.binpb").write_bytes(previous)
    (out / "results").mkdir()
    for directory in results:
        shutil.copytree(directory, out / "results" / directory.name)


def _outputs():
    import os

    return Path(os.environ["TEST_UNDECLARED_OUTPUTS_DIR"])
'''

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
        (
            """        stage.plan.write_bytes(plan.SerializeToString(deterministic=True))
""",
            """        stage.plan.write_bytes(plan.SerializeToString(deterministic=True))
        _recorded_stage(
            _outputs() / "stages" / "mirror_35" / f"stage_{stage.number}",
            stage.plan.read_bytes(),
            stage.requests,
            stage.previous.read_bytes() if stage.previous is not None else None,
            (*stage.results, *stage.mismatch_results),
        )
""",
        ),
    ],
    "ledare/spec/preparation_test.py": [
        (
            """        stage.plan.write_bytes(plan.SerializeToString(deterministic=True))
""",
            """        stage.plan.write_bytes(plan.SerializeToString(deterministic=True))
        _recorded_stage(
            _outputs()
            / "stages"
            / _RECORDING[0]
            / stage.plan.parent.name
            / f"stage_{stage.number}",
            stage.plan.read_bytes(),
            stage.requests,
            stage.previous.read_bytes() if stage.previous is not None else None,
            (*stage.results, *stage.mismatch_results),
        )
""",
        ),
        (
            """        self.simulated: list[tuple[session_pb2.SessionRequest, Path]] = []

        def execute(
""",
            """        self.simulated: list[tuple[session_pb2.SessionRequest, Path]] = []
        _RECORDING[0] = self._testMethodName

        def execute(
""",
        ),
        (
            """class StagesTest(unittest.TestCase):
""",
            """_RECORDING = [""]


class StagesTest(unittest.TestCase):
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
    "ledare/spec/merge/copy_test.py": [
        (
            """        return prep.plan_stage(
            self.catalog,
            previous,
            self.results,
            self.root / f"planned_{stage}",
            _STAGES,
        )
""",
            """        plan = prep.plan_stage(
            self.catalog,
            previous,
            self.results,
            self.root / f"planned_{stage}",
            _STAGES,
        )
        out = _outputs() / self._testMethodName / f"stage_{stage}"
        if not out.exists():
            _recorded_stage(
                out,
                plan.SerializeToString(deterministic=True),
                self.root / f"planned_{stage}",
                previous.SerializeToString(deterministic=True)
                if previous is not None
                else None,
                (*self.results.directories, *self.results.mismatch_directories),
            )
        return plan
""",
        ),
    ],
}


def instrument(checkout: Path) -> None:
    """Makes the source's three tests, in `checkout`, write what the Python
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


def _stage_of(
    directory: Path, requests: dict[str, bytes]
) -> recorded_plans_pb2.RecordedStage:
    """The stage that `directory` holds as an instrumented test wrote it,
    its requests' bytes added to `requests`, by their digests."""
    data = (directory / "plan.binpb").read_bytes()
    stage = recorded_plans_pb2.RecordedStage(
        plan_sha256=hashlib.sha256(data).hexdigest()
    )
    stage.plan.ParseFromString(data)
    if stage.plan.SerializeToString(deterministic=True) != data:
        raise ValueError(f"{directory}'s plan isn't its deterministic bytes")
    for path in sorted((directory / "requests").iterdir()):
        raw = path.read_bytes()
        request = session_pb2.SessionRequest.FromString(raw)
        digest = kernel.digest(request)
        if digest != path.stem or request.SerializeToString(deterministic=True) != raw:
            raise ValueError(f"{path} isn't its digest's deterministic bytes")
        if requests.setdefault(digest, raw) != raw:
            raise ValueError(f"{path} differs from its digest's other copy")
        stage.requests.append(digest)
    previous = directory / "previous.binpb"
    if previous.exists():
        stage.previous_sha256 = hashlib.sha256(previous.read_bytes()).hexdigest()
    for results in sorted((directory / "results").iterdir()):
        for path in sorted(results.iterdir()):
            stage.results.add(
                directory=results.name,
                name=path.name,
                sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
            )
    return stage


def _pools(scenarios: dict[str, Path]) -> recorded_plans_pb2.RecordedPools:
    """Each pool of `scenarios`, by its name, of its stages' directories."""
    found = recorded_plans_pb2.RecordedPools()
    requests: dict[str, bytes] = {}
    for name, directory in scenarios.items():
        pool = found.pools[name]
        numbered = sorted(directory.glob("stage_*"), key=lambda p: int(p.name[6:]))
        for stage in numbered:
            pool.stages.append(_stage_of(stage, requests))
    for digest in sorted(requests):
        found.requests.add().ParseFromString(requests[digest])
    return found


def _same(first: Path, second: Path) -> None:
    """Refuses two directories that hold other files or other bytes."""
    files = sorted(p.relative_to(first) for p in first.rglob("*") if p.is_file())
    others = sorted(p.relative_to(second) for p in second.rglob("*") if p.is_file())
    if files != others or any(
        (first / f).read_bytes() != (second / f).read_bytes() for f in files
    ):
        raise ValueError(f"{first} and {second} differ")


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
    stages = dumps / "ledare/spec/preparation_test/stages"
    sharing = stages / "test_its_files_are_a_pools_and_its_sessions_simulate_once/pool"
    for test, pool in (
        ("test_a_failed_session_of_several_names_their_invocations", "failing"),
        ("test_a_session_that_times_out_is_the_timeout", "timeout"),
    ):
        _same(sharing / "stage_0", stages / test / pool / "stage_0")
    recorded_at = f"recorded at {source} on {platform.machine()}"
    _write(
        checkout / "ledare/spec/testdata/stages.txtpb",
        _pools(
            {
                "sharing": sharing,
                "alone": stages
                / "test_a_failed_session_of_several_names_their_invocations/alone",
                "adaptive": stages
                / "test_a_later_stage_reads_a_request_of_an_earlier_stages_session"
                / "adaptive",
                "same_deck": stages
                / "test_each_session_simulates_with_its_models/twice",
                "two_levels": stages
                / "test_a_failed_session_names_an_invocation_once/twice",
                "dealt": stages
                / "test_a_failed_session_names_the_invocations_of_its_models/models",
            }
        ),
        [
            "The stages that the Python catalog planned (preparation.py's",
            "`plan_stage`) of the declarations of preparation_test.py's",
            f"StagesTest, of results that the test made up, {recorded_at}",
            "before step 8 of proposals/done/measurement_api.md deleted the",
            "catalog: don't edit it, record it again",
            "(ledare/signoff/record_python.py).",
        ],
    )
    copy = dumps / "ledare/spec/merge/copy_test"
    whole = copy / "test_a_round_whose_work_is_done_writes_the_planners_bytes"
    for test in (
        "test_other_rounds_run_the_planner_with_their_arguments",
        "test_a_planner_that_cant_run_fails_the_round",
    ):
        for stage in sorted((copy / test).glob("stage_*")):
            _same(whole / stage.name, stage)
    _write(
        checkout / "ledare/spec/merge/testdata/copy.txtpb",
        _pools({"sources": whole}),
        [
            "The stages that the Python catalog planned (preparation.py's",
            "`plan_stage`) of copy_test.py's sources, of results that the",
            f"test made up, the last its round whose work is done, {recorded_at}",
            "before step 8 of proposals/done/measurement_api.md deleted the",
            "catalog: don't edit it, record it again",
            "(ledare/signoff/record_python.py).",
        ],
    )
    local = dumps / "ledare/signoff/local_pool_test"
    _write(
        checkout / "ledare/signoff/testdata/local_pool_mirror_35_samples.txtpb",
        _pools({"mirror_35": local / "stages/mirror_35"}),
        [
            "The stages that the Python catalog planned (calibration.py's",
            "`catalog`, `plan` of 35 samples) of local_pool_test.py's mirror,",
            f"of ngspice's results, {recorded_at} before step 8 of",
            "proposals/done/measurement_api.md deleted it: don't edit it, record it",
            "again (ledare/signoff/record_python.py).",
        ],
    )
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
