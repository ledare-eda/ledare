"""Validation and determinism of the persisted solver boundary."""

from __future__ import annotations

import os
import struct
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from ic.ledare.sim import kernel, session_pb2


def _raw(date: str = "today", command: str = "/temporary/deck.cir") -> bytes:
    return (
        f"Title: fixed\nDate: {date}\nCommand: {command}\n"
        "Plotname: Operating Point\nFlags: real\nNo. Variables: 1\n"
        "No. Points: 1\nVariables:\n\t0\tv(out)\tvoltage\nBinary:\n"
    ).encode() + struct.pack("<d", 1.25)


class KernelTest(unittest.TestCase):
    def test_volatile_headers_do_not_change_waveforms(self) -> None:
        first = kernel.normalize_raw(_raw(), "operating point")
        second = kernel.normalize_raw(
            _raw("tomorrow", "/another/deck.cir"), "operating point"
        )
        self.assertEqual(first, second)
        self.assertTrue(first.endswith(struct.pack("<d", 1.25)))

    def test_missing_wrong_truncated_and_multiple_plots_fail(self) -> None:
        for raw in (
            b"",
            _raw().replace(b"Operating Point", b"AC Analysis"),
            _raw()[:-1],
            _raw() + _raw(),
            _raw().replace(b"No. Variables: 1", b"No. Variables: 2"),
        ):
            with self.subTest(raw=raw):
                with self.assertRaises(kernel.SimulationError):
                    kernel.normalize_raw(raw, "operating point")

    def test_execution_substitutes_paths_and_validates_outputs(self) -> None:
        request = session_pb2.SessionRequest(
            deck=f".include {kernel.MODELS}/model.spice\nwrite {kernel.OUTPUT}/point.raw\n",
            spiceinit=["set ngbehavior=hsa"],
            outputs=[
                session_pb2.Output(name="point.raw", plot_prefix="operating point")
            ],
        )

        def solve(
            args: list[str],
            *,
            cwd: Path,
            env: dict[str, str],
            capture_output: bool,
            text: bool,
            check: bool,
            timeout: int | None,
        ) -> subprocess.CompletedProcess[str]:
            self.assertEqual(args[:2], ["ngspice", "-b"])
            self.assertEqual(env["HOME"], str(cwd))
            self.assertEqual(env["MODEL_FLAG"], "value")
            self.assertEqual(timeout, 17)
            self.assertIn("/models/model.spice", Path(args[2]).read_text())
            self.assertIn(str(cwd / "point.raw"), Path(args[2]).read_text())
            self.assertEqual((cwd / ".spiceinit").read_text(), "set ngbehavior=hsa\n")
            (cwd / "point.raw").write_bytes(_raw())
            return subprocess.CompletedProcess(args, 0, "", "")

        with patch("ic.ledare.sim.kernel.subprocess.run", side_effect=solve):
            result = kernel.execute(
                request,
                Path("/models"),
                "ngspice",
                {"MODEL_FLAG": "value"},
                timeout=17,
            )
        self.assertEqual(result.request_digest, kernel.digest(request))
        self.assertEqual(
            result.waveforms[0].raw, kernel.normalize_raw(_raw(), "operating point")
        )
        for name in ("../escape.raw", "/absolute.raw"):
            request.outputs[0].name = name
            with self.assertRaisesRegex(kernel.SimulationError, "basenames"):
                kernel.execute(request, Path("/models"), "ngspice", {}, timeout=17)

    def test_a_simulation_past_its_deadline_is_killed_and_fails(self) -> None:
        """Given a deadline, as a sweep gives it (preparation.local), the
        kernel bounds ngspice's time: past it, ngspice is killed, and the
        kernel fails with what ngspice wrote. (The stand-in execs its sleep,
        as //tools/ngspice's launcher execs ngspice.)"""
        request = session_pb2.SessionRequest(
            deck="* deck\n",
            outputs=[
                session_pb2.Output(name="point.raw", plot_prefix="operating point")
            ],
        )
        with tempfile.TemporaryDirectory() as temporary:
            ngspice = Path(temporary) / "ngspice"
            ngspice.write_text(
                '#!/bin/sh\necho "$$" > "$PID_FILE"\necho started\nexec sleep 60\n'
            )
            ngspice.chmod(0o755)
            pid = Path(temporary) / "pid"
            environment = {"PATH": os.environ["PATH"], "PID_FILE": str(pid)}
            with self.assertRaisesRegex(
                kernel.SimulationError, "exceeded its 5 second timeout:\nstarted"
            ):
                kernel.execute(
                    request, Path(temporary), str(ngspice), environment, timeout=5
                )
            with self.assertRaises(ProcessLookupError):
                os.kill(int(pid.read_text()), 0)

    def test_a_solver_action_gives_ngspice_no_deadline(self) -> None:
        """A solver action has no deadline of its own: the kernel takes
        none, and gives ngspice none."""
        request = session_pb2.SessionRequest(deck="* deck\n")
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "request.binpb"
            path.write_bytes(request.SerializeToString())
            arguments = [
                f"--request={path}",
                f"--output={Path(temporary) / 'result.binpb'}",
                f"--model-root={temporary}",
            ]
            with patch(
                "ic.ledare.sim.kernel.execute",
                return_value=session_pb2.SessionResult(),
            ) as execute:
                self.assertEqual(kernel.main(arguments), 0)
            self.assertEqual(execute.call_args.kwargs, {"timeout": None})
            with patch("sys.stderr"), self.assertRaises(SystemExit):
                kernel.main([*arguments, "--timeout=17"])


if __name__ == "__main__":
    unittest.main()
