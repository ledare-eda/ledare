# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""gf180mcuD's `ngspice_session_deck` on a pool that its programs compiled
and solved (BUILD.bazel, `pool`), with the bundled ngspice: `list` names each
session's simulations; an unedited deck's run gives its session's plots, bit
for bit, its vectors mapped through the request's tables; a deck of a control
section of its own runs; an aborted transient's partial plot is converted; an
unknown prefix says how a pool's requests come to disk; the program finds
ngspice and the models beside itself, as when it is run from bazel-bin; and
the documented reader reads a run's Arrow file.
"""

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

import pyarrow as pa
import pyarrow.ipc as ipc
from python.runfiles import runfiles

from ledare.sim import vector_pb2
from ledare.toolbox.ngspice import request_pb2

_PACKAGE = "ledare/toolbox/ngspice/session_deck"

# The schema's and a field's metadata keys (waveforms_write).
_NAME = b"ledare.waveforms.name"
_KIND = b"ledare.waveforms.kind"
_UNIT = b"ledare.waveforms.unit"

# The analysis of the analysis status test's deck that aborts at 0.5 us,
# where its circuit loses its solution, with a control section of its own
# (third_party/ngspice/analysis_status_test.py).
_ABORTING = """an abort
V1 a 0 1
R1 a b 1k
B1 b 0 I = (time > 0.5u ? 1 : 0) * (1 + v(b) * v(b))
R2 b 0 1k
.control
set filetype=binary
tran 1n 1u
write my_transient.raw v(b) v(a)
.endc
.end
"""


def _files() -> runfiles.Runfiles:
    found = runfiles.Create()
    assert found is not None
    return found


def _runfiles_root() -> Path:
    root = os.environ.get("RUNFILES_DIR") or os.environ["TEST_SRCDIR"]
    return Path(root)


def _main() -> Path:
    """The main repository's runfiles, where the pool's requests and its
    results both are."""
    return _runfiles_root() / "_main" / "ledare"


def _program() -> str:
    found = _files().Rlocation(os.environ["SESSION_DECK_RLOCATION"])
    assert found is not None
    return found


def _environment() -> dict[str, str]:
    environment = dict(os.environ)
    environment.pop("RUNFILES_MANIFEST_FILE", None)
    environment.pop("BUILD_WORKING_DIRECTORY", None)
    return environment


def _run(
    arguments: list[str],
    *,
    program: str | None = None,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [program or _program(), *arguments],
        env=_environment() if env is None else env,
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )


def _requests() -> list[Path]:
    directory = _main() / "toolbox/ngspice/session_deck/pool/ordinary_requests_0"
    return sorted(directory.glob("*.binpb"))


def _request(path: Path) -> request_pb2.SessionRequest:
    request = request_pb2.SessionRequest()
    request.ParseFromString(path.read_bytes())
    return request


def _escaped(component: str) -> str:
    """A path's component as a vector's label escapes it."""
    return "".join(f"\\{c}" if c in "\\/()[]" else c for c in component)


def _label(vector: vector_pb2.Vector) -> str:
    """A vector's label, as ledare/sim/names/label.rs writes it: its
    quantity alone without a path; `v(<path>)` or `i(<path>)` of a voltage
    or a current; else `<path>[<quantity>]`, the path's components joined
    by `/`."""
    if not vector.path:
        return vector.quantity
    path = "/".join(_escaped(component) for component in vector.path)
    if vector.quantity == "voltage":
        return f"v({path})"
    if vector.quantity == "current":
        return f"i({path})"
    return f"{path}[{vector.quantity}]"


def _read(path: Path) -> pa.Table:
    with ipc.open_file(path) as reader:
        return reader.read_all()


class SessionDeckTest(unittest.TestCase):
    def setUp(self) -> None:
        self.scratch = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))

    def test_list_names_each_session_and_its_simulations(self) -> None:
        listed = _run(["list", str(_main())])
        self.assertEqual(listed.returncode, 0, listed.stderr)
        printed = listed.stdout
        self.assertIn(f"pool {_PACKAGE}/pool\n", printed)
        requests = _requests()
        self.assertEqual(len(requests), 2)
        names = {}
        for path in requests:
            digest = path.stem
            match = re.search(
                rf"^  {digest}  ordinary stage 0  (\d+) bytes  result\n((?:      .*\n)+)",
                printed,
                re.MULTILINE,
            )
            assert match is not None, printed
            self.assertEqual(int(match.group(1)), path.stat().st_size)
            names[digest] = match.group(2).strip()
        self.assertEqual(sorted(names.values()), ['"a step" (rc #0)', "rc #1"])

    def test_list_reports_missing_indexes_and_download_command(self) -> None:
        pool = self.scratch / "pool"
        requests_dir = pool / "ordinary_requests_0"
        requests_dir.mkdir(parents=True)
        for source in _requests():
            (requests_dir / source.name).write_bytes(source.read_bytes())
        listed = _run(["list", str(self.scratch)])
        self.assertEqual(listed.returncode, 0, listed.stderr)
        self.assertIn(
            f"  index: {pool / 'compiled_0.binpb'}: not on disk\n",
            listed.stdout,
        )
        self.assertIn(
            f"  index: {pool / 'simulations_0.binpb'}: not on disk\n",
            listed.stdout,
        )
        self.assertIn("      stage 0's index is not on disk\n", listed.stdout)
        self.assertIn("bazel build --remote_download_regex=", listed.stdout)

    def test_an_unedited_deck_gives_its_sessions_plots_bit_for_bit(self) -> None:
        results = _main() / "sim/sessions/solve/ordinary_results"
        compared = 0
        for path in _requests():
            digest = path.stem
            request = _request(path)
            directory = self.scratch / digest
            written = _run(["deck", "--in", str(_main()), digest[:12], str(directory)])
            self.assertEqual(written.returncode, 0, written.stderr)
            self.assertIn(f"session {digest} of pool {_PACKAGE}/pool", written.stdout)
            self.assertEqual(
                (directory / ".spiceinit").read_text(),
                "".join(f"{line}\n" for line in request.spiceinit),
            )
            deck = (directory / "deck.cir").read_text()
            self.assertNotIn("@LEDARE_", deck)
            ran = _run(["run", str(directory)])
            self.assertEqual(ran.returncode, 0, ran.stderr)
            self.assertIn("ngspice exited with status 0", ran.stdout)
            self.assertIn("ledare-status: ", ran.stdout)
            for output in request.outputs:
                if output.kind != request_pb2.Output.PLOT:
                    continue
                ours = _read(directory / "out" / output.name.replace(".raw", ".arrow"))
                pools = _read(results / digest / output.result)
                table = {
                    named.ngspice: named.vector
                    for named in request.tables[output.table].vectors
                }
                self.assertEqual(ours.num_columns, pools.num_columns)
                self.assertEqual(ours.num_rows, pools.num_rows)
                self.assertGreater(ours.num_rows, 0)
                for column in range(ours.num_columns):
                    field = ours.schema.field(column)
                    pooled = pools.schema.field(column)
                    vector = table[field.metadata[_NAME].decode()]
                    self.assertEqual(pooled.metadata[_NAME].decode(), _label(vector))
                    self.assertEqual(pooled.metadata[_KIND].decode(), vector.kind)
                    self.assertEqual(pooled.metadata[_UNIT].decode(), vector.unit)
                    self.assertEqual(
                        ours.column(column).to_numpy().tobytes(),
                        pools.column(column).to_numpy().tobytes(),
                        f"{digest} {output.name} {field.name}",
                    )
                compared += 1
        # Each session's analysis and its operating point.
        self.assertEqual(compared, 4)

    def test_a_deck_of_a_control_section_of_its_own_runs(self) -> None:
        directory = self.scratch / "own"
        digest = _requests()[0].stem
        written = _run(["deck", "--in", str(_main()), digest, str(directory)])
        self.assertEqual(written.returncode, 0, written.stderr)
        deck = (directory / "deck.cir").read_text()
        netlist = deck[: deck.index(".control")]
        (directory / "deck.cir").write_text(
            netlist + ".control\ntran 1n 20n\nwrite a_name_of_mine.raw v(out) v(in)\n"
            "op\nwrite another.raw all\n.endc\n.end\n"
        )
        ran = _run(["run", str(directory)])
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn(
            "wrote out/a_name_of_mine.arrow of a_name_of_mine.raw", ran.stdout
        )
        self.assertIn("wrote out/another.arrow of another.raw", ran.stdout)
        transient = _read(directory / "out/a_name_of_mine.arrow")
        self.assertEqual(transient.column_names, ["time", "v(out)", "v(in)"])
        self.assertAlmostEqual(transient.column("time").to_numpy()[-1], 20e-9)
        # A deck written again over the edited one, with --force alone.
        again = _run(["deck", "--in", str(_main()), digest, str(directory)])
        self.assertEqual(again.returncode, 1)
        self.assertIn("isn't empty", again.stderr)

    def test_a_rerun_converts_only_the_plots_that_it_appended(self) -> None:
        directory = self.scratch / "appended"
        directory.mkdir()
        deck = (
            "appended plots\nV1 a 0 {volts}\nR1 a 0 1k\n.control\n"
            "set filetype=binary\nset appendwrite\nop\nwrite combined.raw v(a)\n"
            "dc V1 0 1 0.5\nwrite combined.raw v(a)\n.endc\n.end\n"
        )
        (directory / "deck.cir").write_text(deck.format(volts=1))
        first = _run(["run", str(directory)])
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertIn("wrote out/combined.0.arrow of combined.raw", first.stdout)
        self.assertIn("wrote out/combined.1.arrow of combined.raw", first.stdout)
        (directory / "deck.cir").write_text(deck.format(volts=2))
        second = _run(["run", str(directory)])
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertIn(
            "combined.raw: this run appended its plots; plots 0 to 1 are an earlier run's",
            second.stdout,
        )
        self.assertEqual(
            sorted(path.name for path in (directory / "out").glob("*.arrow")),
            ["combined.2.arrow", "combined.3.arrow"],
        )
        # The operating point's plot, of the 2 V source; ngspice writes its
        # v(a) as the plot's scale too.
        point = _read(directory / "out/combined.2.arrow")
        self.assertEqual(set(point.column_names), {"v(a)"})
        for column in point.columns:
            self.assertEqual(column.to_pylist(), [2.0])

    def test_an_unchanged_rerun_converts_its_plots_again(self) -> None:
        directory = self.scratch / "again"
        directory.mkdir()
        (directory / "deck.cir").write_text(_ABORTING)
        for _ in range(2):
            ran = _run(["run", str(directory)])
            self.assertEqual(ran.returncode, 0, ran.stderr)
            self.assertIn(
                "wrote out/my_transient.arrow of my_transient.raw", ran.stdout
            )
        self.assertTrue((directory / "out/my_transient.arrow").is_file())

    def test_an_aborted_transient_is_a_result_and_its_plot_converted(self) -> None:
        directory = self.scratch / "aborted"
        directory.mkdir()
        (directory / "deck.cir").write_text(_ABORTING)
        ran = _run(["run", "--timeout-s", "50", str(directory)])
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("ledare-status: tran aborted 106\n", ran.stdout)
        self.assertIn("ngspice exited with status 1", ran.stdout)
        transient = _read(directory / "out/my_transient.arrow")
        times = transient.column("time").to_numpy()
        self.assertGreater(len(times), 10)
        self.assertLess(times[-1], 0.6e-6)
        self.assertGreater(times[-1], 0.4e-6)

    def test_a_request_copied_out_of_its_pool_takes_the_models_given(self) -> None:
        source = _requests()[0]
        copied = self.scratch / "copied.binpb"
        copied.write_bytes(source.read_bytes())
        refused = _run(["deck", str(copied), str(self.scratch / "refused")])
        self.assertEqual(refused.returncode, 1)
        self.assertIn("give the set's directory with --models", refused.stderr)
        models = _files().Rlocation(os.environ["MODELS_RLOCATION"])
        assert models is not None
        directory = self.scratch / "copied"
        written = _run(["deck", "--models", models, str(copied), str(directory)])
        self.assertEqual(written.returncode, 0, written.stderr)
        self.assertIn(f"the request {copied}", written.stdout)
        ran = _run(["run", str(directory)])
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("ngspice exited with status 0", ran.stdout)

    def test_an_unknown_prefix_says_how_the_requests_come_to_disk(self) -> None:
        ran = _run(["deck", "--in", str(_main()), "f" * 20, str(self.scratch / "none")])
        self.assertEqual(ran.returncode, 1)
        self.assertIn("no request under", ran.stderr)
        self.assertIn("bazel build --remote_download_regex=", ran.stderr)

    def test_the_program_finds_ngspice_and_the_models_beside_itself(self) -> None:
        # As bazel-bin lays out a program built with --build_runfile_links:
        # the program, and its runfiles beside it.
        bin_directory = self.scratch / "bin"
        bin_directory.mkdir()
        program = bin_directory / "ngspice_session_deck"
        program.symlink_to(os.path.realpath(_program()))
        (bin_directory / "ngspice_session_deck.runfiles").symlink_to(_runfiles_root())
        bare = {"PATH": "/usr/bin:/bin"}
        directory = self.scratch / "beside"
        digest = _requests()[0].stem
        written = _run(
            ["deck", "--in", str(_main()), digest, str(directory)],
            program=str(program),
            env=bare,
        )
        self.assertEqual(written.returncode, 0, written.stderr)
        ran = _run(["run", str(directory)], program=str(program), env=bare)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("ngspice exited with status 0", ran.stdout)

    def test_the_documented_reader_reads_a_runs_arrow_file(self) -> None:
        directory = self.scratch / "read"
        directory.mkdir()
        (directory / "deck.cir").write_text(_ABORTING)
        self.assertEqual(_run(["run", str(directory)]).returncode, 0)
        python = _files().Rlocation(os.environ["PYTHON_RLOCATION"])
        assert python is not None
        read = subprocess.run(
            [
                python,
                str(directory),
                "-c",
                "import sys, pyarrow.ipc as ipc\n"
                "t = ipc.open_file(sys.argv[1] + '/out/my_transient.arrow').read_all()\n"
                "print(t.column('v(a)').to_numpy()[0])",
            ],
            env=_environment(),
            capture_output=True,
            text=True,
            check=False,
            timeout=60,
        )
        self.assertEqual(read.returncode, 0, read.stderr)
        self.assertEqual(read.stdout.strip(), "1.0")


if __name__ == "__main__":
    unittest.main()
