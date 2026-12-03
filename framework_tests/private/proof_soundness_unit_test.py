# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Seeded-failure and unit tests for `framework_tests/private/proof_soundness_test.py`.

Exercises the real `inverter` layout on `gf180mcuD` through `draw` and
`lower_proxy` to prove each check of `proof_soundness_test` catches real faults
rather than passing vacuously:
- an injected narrow metal shape triggers `_NARROW` and exits 1;
- an injected unspaced metal pair triggers `_UNSPACED` and exits 1;
- an injected tight 5x5 `via4` array triggers `_ARRAYS` and exits 1;
- a stand-in that forgets to rewrite `completion` fails the `REVERSED` check,
  including when the layout later refuses;
- a bypassed stand-in fails the non-empty-requests check;
- a refusal still checks every recorded `Drawn` (so a subcell defect is not
  hidden behind a parent refusal);
- a shard with zero intercepted requests fails unless every layout matches its
  expected pre-draw `DiagramError`;
- `DrawingRefused.stage` separates `finish` holes from lowering pass refusals;
- a baseline narrow-metal finding on `RULE` does not suppress a `REVERSED`
  `finish` refusal.
"""

from __future__ import annotations

import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any, cast
from unittest import mock

from framework_tests.private import proof_soundness_test
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers.diagram_drawer import DrawingRefused
from ledare.layout.routing.lowering import lower_stand_in
from ledare.layout.stick.diagram import DiagramError
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path

_INVERTER_ARGS = "@" + own_path(
    "framework_tests/private/inverter_proof_soundness_arguments.args"
)

# Fault-injecting wrapper around the real `lower` binary: forwards the request
# to `real_lower`, then appends a seeded defect (narrow, unspaced, or array) to
# `Result.drawn.shapes` in a way that still passes `draw`'s `finish` (connected
# to existing nets, no shorts, above min area), so only `proof_soundness_test`'s
# post-draw checks (`narrow`, `unspaced`, `read_arrays`) catch it.
_FAULT_INJECTOR = """import subprocess, sys
sys.path[:0] = {sys_path!r}

from ledare.layout import cell_pb2
from ledare.layout.routing.lowering import lowering_pb2

real_lower = {real_lower!r}
mode = {mode!r}

req_bytes = sys.stdin.buffer.read()
ran = subprocess.run(
    [real_lower, *sys.argv[1:]],
    input=req_bytes,
    capture_output=True,
    check=False,
)
sys.stderr.buffer.write(ran.stderr)
sys.stderr.buffer.flush()
if ran.returncode != 0:
    sys.stdout.buffer.write(ran.stdout)
    sys.stdout.buffer.flush()
    sys.exit(ran.returncode)

result = lowering_pb2.Result.FromString(ran.stdout)
if result.WhichOneof("result") == "drawn":
    req = lowering_pb2.LoweringRequest.FromString(req_bytes)
    placed_shapes = (
        req.first.placed.shapes
        if req.WhichOneof("request") == "first"
        else req.drawing.shapes
    )
    all_shapes = [*placed_shapes, *(o.shape for o in result.drawn.shapes)]
    def add_shape(layer, net, x0, y0, x1, y1):
        owned = result.drawn.shapes.add(owner="seeded_fault")
        owned.shape.CopyFrom(
            cell_pb2.Shape(
                layer=layer,
                net=net,
                rect=cell_pb2.Rect(x0=x0, y0=y0, x1=x1, y1=y1),
                source=cell_pb2.Shape.GENERATED,
            )
        )

    # All seeded defects are placed on m4/via3/via4/m5 (unused by inverter) and
    # kept strictly inside inverter's bounding box so edge-pin and abutment
    # checks in `finish` still pass cleanly.
    m3_by_net = {{}}
    for s in all_shapes:
        if s.layer == "m3" and s.net:
            prev = m3_by_net.get(s.net)
            if prev is None or (s.rect.y1 - s.rect.y0) > (prev.y1 - prev.y0):
                m3_by_net[s.net] = s.rect
    # Sort nets by their m3 column x0 (leftmost to rightmost).
    ordered = sorted(m3_by_net.items(), key=lambda item: item[1].x0)
    left_net, left_r = ordered[0]
    right_net, right_r = ordered[-1]
    vx_l = ((left_r.x0 + left_r.x1) // 2 // 5) * 5 - 130
    vx_r = ((right_r.x0 + right_r.x1) // 2 // 5) * 5 - 130
    vy = 2000

    if mode == "narrow":
        # 100 nm wide m1 stub (< gf180mcuD 230 nm m1 min width) attached to an
        # existing m1 shape inside inverter's bbox so finish passes and only
        # connectivity.narrow refuses it.
        m1_by_net = {{}}
        for s in all_shapes:
            if s.layer == "m1" and s.net and s.net not in m1_by_net:
                m1_by_net[s.net] = s.rect
        net_a = sorted(m1_by_net)[0]
        rect_a = m1_by_net[net_a]
        add_shape("m1", net_a, rect_a.x0, rect_a.y1, rect_a.x0 + 100, rect_a.y1 + 2000)
    elif mode == "unspaced":
        # Two 400 nm tall m4 bars on left_net and right_net meeting 100 nm
        # apart (< 280 nm m4 min space, non-touching so finish passes).
        mid_x = (((left_r.x1 + right_r.x0) // 2) // 5) * 5
        add_shape("via3", left_net, vx_l, vy, vx_l + 260, vy + 260)
        add_shape("m4", left_net, vx_l - 70, vy - 70, mid_x - 50, vy + 330)
        add_shape("via3", right_net, vx_r, vy, vx_r + 260, vy + 260)
        add_shape("m4", right_net, mid_x + 50, vy - 70, vx_r + 330, vy + 330)
    elif mode == "arrays":
        # 5x5 grid of 260x260 nm via4 cuts spaced 260 nm apart (2340 nm span >
        # 1860 nm array_narrow_nm, 260 nm space < 360 nm array_space_nm) inside
        # 2600x2600 nm m4/m5 pads strictly within inverter's bbox (-1800..1710,
        # -160..7350), tied to left_net via via3.
        add_shape("via3", left_net, vx_l, vy, vx_l + 260, vy + 260)
        add_shape("m4", left_net, vx_l - 70, vy - 70, -1300, vy + 330)
        add_shape("m4", left_net, -1300, 1500, 1300, 4100)
        add_shape("m5", left_net, -1300, 1500, 1300, 4100)
        for ix in range(5):
            for iy in range(5):
                cx = -1170 + ix * 520
                cy = 1630 + iy * 520
                add_shape("via4", left_net, cx, cy, cx + 260, cy + 260)
    elif mode == "finish_vs_rule_narrow":
        # Under REVERSED, add a floating 400x400 nm m4 island on left_net inside
        # inverter's bbox (passes narrow/unspaced/arrays cleanly, fails finish
        # as an open net). Under RULE, add the 100 nm narrow m1 stub (draws and
        # finishes cleanly, triggers connectivity.narrow).
        req_completion = (
            req.first.completion
            if req.WhichOneof("request") == "first"
            else req.drawing.first.completion
        )
        if req_completion == lowering_pb2.Request.REVERSED:
            add_shape("m4", left_net, 0, 2000, 400, 2400)
        else:
            m1_by_net = {{}}
            for s in all_shapes:
                if s.layer == "m1" and s.net and s.net not in m1_by_net:
                    m1_by_net[s.net] = s.rect
            net_a = sorted(m1_by_net)[0]
            rect_a = m1_by_net[net_a]
            add_shape(
                "m1", net_a, rect_a.x0, rect_a.y1, rect_a.x0 + 100, rect_a.y1 + 2000
            )

sys.stdout.buffer.write(result.SerializeToString())
sys.stdout.buffer.flush()
sys.exit(0)
"""


def _write_fault_lower(work: Path, mode: str) -> Path:
    real_lower = lower_stand_in._runfile(lower_stand_in.LOWER_RLOCATION)  # noqa: SLF001
    script = work / f"fault_{mode}.py"
    script.write_text(
        _FAULT_INJECTOR.format(
            sys_path=list(sys.path),
            real_lower=str(real_lower),
            mode=mode,
        )
    )
    wrapper = work / f"fault_{mode}.sh"
    wrapper.write_bytes(
        b"#!/bin/sh\nexec "
        + lower_stand_in._quote_bytes(os.fsencode(sys.executable))  # noqa: SLF001
        + b" "
        + lower_stand_in._quote_bytes(os.fsencode(script))  # noqa: SLF001
        + b' "$@"\n'
    )
    wrapper.chmod(0o755)
    return wrapper


def _run_inverter_gf_shard() -> tuple[int, str]:
    buf = io.StringIO()
    with (
        mock.patch.dict(
            os.environ,
            {"TEST_TOTAL_SHARDS": "2", "TEST_SHARD_INDEX": "0"},
            clear=False,
        ),
        contextlib.redirect_stdout(buf),
    ):
        rc = proof_soundness_test.main([_INVERTER_ARGS])
    return rc, buf.getvalue()


class ProofSoundnessSeedsTest(unittest.TestCase):
    def _run_with_fault(self, mode: str) -> tuple[int, str]:
        real_proxy = lower_stand_in.proxy
        with tempfile.TemporaryDirectory() as directory:
            fault_lower = _write_fault_lower(Path(directory), mode)

            def patched_proxy(
                files: Path,
                record_dir: Path,
                *,
                completion: lower_stand_in.CompletionName | None = None,
                proxy_bin: Path | None = None,
                real_lower: Path | None = None,
            ) -> Path:
                return real_proxy(
                    files,
                    record_dir,
                    completion=completion,
                    proxy_bin=proxy_bin,
                    real_lower=fault_lower if real_lower is None else real_lower,
                )

            with mock.patch.object(lower_stand_in, "proxy", patched_proxy):
                return _run_inverter_gf_shard()

    def test_injected_narrow_fails_shard(self) -> None:
        rc, output = self._run_with_fault("narrow")
        self.assertEqual(rc, 1, output)
        self.assertIn(proof_soundness_test._NARROW, output)  # noqa: SLF001

    def test_injected_unspaced_fails_shard(self) -> None:
        rc, output = self._run_with_fault("unspaced")
        self.assertEqual(rc, 1, output)
        self.assertIn(proof_soundness_test._UNSPACED, output)  # noqa: SLF001

    def test_injected_array_fault_fails_shard(self) -> None:
        rc, output = self._run_with_fault("arrays")
        self.assertEqual(rc, 1, output)
        self.assertIn(proof_soundness_test._ARRAYS, output)  # noqa: SLF001

    def test_forgetting_to_rewrite_completion_fails_reversed_assertion(self) -> None:
        real_proxy = lower_stand_in.proxy

        def unrewritten_proxy(
            files: Path,
            record_dir: Path,
            *,
            completion: lower_stand_in.CompletionName | None = None,
            proxy_bin: Path | None = None,
            real_lower: Path | None = None,
        ) -> Path:
            del completion
            return real_proxy(
                files,
                record_dir,
                completion=None,
                proxy_bin=proxy_bin,
                real_lower=real_lower,
            )

        with (
            mock.patch.object(lower_stand_in, "proxy", unrewritten_proxy),
            self.assertRaisesRegex(
                AssertionError,
                "^stand-in expected REVERSED completion, recorded 1$",
            ),
        ):
            _run_inverter_gf_shard()

    def test_bypassed_stand_in_fails_non_empty_assertion(self) -> None:
        with (
            mock.patch.object(
                proof_soundness_test,
                "_with_stand_in",
                lambda generator, work, files: generator,
            ),
            self.assertRaisesRegex(
                AssertionError,
                "^stand-in intercepted no lowering requests for a drawn layout$",
            ),
        ):
            _run_inverter_gf_shard()

    def test_drawing_refused_stage_classification_and_baseline_suppression(
        self,
    ) -> None:
        gf = pdk_testing.load("gf180mcuD")

        class _FakeDrawer:
            def __init__(self, outcomes: list[Exception | None]) -> None:
                self._outcomes = list(outcomes)

            def draw(self, params: Any, pdk: Any) -> None:
                outcome = self._outcomes.pop(0)
                if outcome is not None:
                    raise outcome

        # Finish refusal under REVERSED while RULE succeeds -> reports _FINISH.
        finish_err = DrawingRefused("short at m1", stage=DrawFailure.FINISH)
        fake = _FakeDrawer([finish_err, None])
        with (
            mock.patch.object(
                proof_soundness_test,
                "_with_stand_in",
                lambda generator, work, files: generator,
            ),
            mock.patch.object(lower_stand_in, "proxy", lambda *a, **k: Path("/tmp/x")),
            mock.patch.object(lower_stand_in, "recorded_requests", lambda *a, **k: []),
            mock.patch.object(lower_stand_in, "recorded_drawn", lambda *a, **k: []),
        ):
            why, _ = proof_soundness_test.unsound(
                cast(Any, fake),
                cast(Any, lambda: None),
                gf,
            )
        self.assertEqual(
            why,
            f"{proof_soundness_test._FINISH}: LayoutError: short at m1",  # noqa: SLF001
        )

        # Lowering refusal under REVERSED while RULE succeeds -> reports _PASSES.
        pass_err = DrawingRefused(
            "infeasible", stage=DrawFailure.LOWERING, refusal_class="Unproven"
        )
        fake_pass = _FakeDrawer([pass_err, None])
        with (
            mock.patch.object(
                proof_soundness_test,
                "_with_stand_in",
                lambda generator, work, files: generator,
            ),
            mock.patch.object(lower_stand_in, "proxy", lambda *a, **k: Path("/tmp/x")),
            mock.patch.object(lower_stand_in, "recorded_requests", lambda *a, **k: []),
            mock.patch.object(lower_stand_in, "recorded_drawn", lambda *a, **k: []),
        ):
            why_pass, _ = proof_soundness_test.unsound(
                cast(Any, fake_pass),
                cast(Any, lambda: None),
                gf,
            )
        self.assertEqual(
            why_pass,
            f"{proof_soundness_test._PASSES}: Unproven: infeasible",  # noqa: SLF001
        )

        # Lowering refusal under REVERSED while RULE also fails -> suppressed.
        fake_both = _FakeDrawer([pass_err, pass_err])
        with (
            mock.patch.object(
                proof_soundness_test,
                "_with_stand_in",
                lambda generator, work, files: generator,
            ),
            mock.patch.object(lower_stand_in, "proxy", lambda *a, **k: Path("/tmp/x")),
            mock.patch.object(lower_stand_in, "recorded_requests", lambda *a, **k: []),
            mock.patch.object(lower_stand_in, "recorded_drawn", lambda *a, **k: []),
        ):
            why_both, _ = proof_soundness_test.unsound(
                cast(Any, fake_both),
                cast(Any, lambda: None),
                gf,
            )
        self.assertEqual(why_both, "")

    def test_refusal_still_checks_recorded_drawn_and_completion(self) -> None:
        # Simulates a subcell lowering (recording a Drawn result) followed by a
        # parent refusal under both REVERSED and RULE: both the narrow-metal
        # check and the REVERSED completion check must still run.
        real_with_stand_in = proof_soundness_test._with_stand_in  # noqa: SLF001

        class _RefusingAfterDraw:
            def __init__(self, inner: Any) -> None:
                self._inner = inner

            def draw(self, params: Any, pdk: Any) -> None:
                self._inner.draw(params, pdk)
                raise DrawingRefused("parent infeasible", stage=DrawFailure.LOWERING)

        def refusing_stand_in(generator: Any, work: Path, files: Path) -> Any:
            return _RefusingAfterDraw(real_with_stand_in(generator, work, files))

        with mock.patch.object(
            proof_soundness_test, "_with_stand_in", refusing_stand_in
        ):
            rc, output = self._run_with_fault("narrow")
        self.assertEqual(rc, 1, output)
        self.assertIn(proof_soundness_test._NARROW, output)  # noqa: SLF001

        real_proxy = lower_stand_in.proxy

        def unrewritten_proxy(
            files: Path,
            record_dir: Path,
            *,
            completion: lower_stand_in.CompletionName | None = None,
            proxy_bin: Path | None = None,
            real_lower: Path | None = None,
        ) -> Path:
            del completion
            return real_proxy(
                files,
                record_dir,
                completion=None,
                proxy_bin=proxy_bin,
                real_lower=real_lower,
            )

        with (
            mock.patch.object(
                proof_soundness_test, "_with_stand_in", refusing_stand_in
            ),
            mock.patch.object(lower_stand_in, "proxy", unrewritten_proxy),
            self.assertRaisesRegex(
                AssertionError,
                "^stand-in expected REVERSED completion, recorded 1$",
            ),
        ):
            _run_inverter_gf_shard()

    def test_zero_interception_shard_requires_expected_diagram_error(self) -> None:
        # Unlisted block refusing before draw under both REVERSED and RULE (0
        # intercepted requests) must fail rather than passing vacuously.
        class _PreDrawRefusal:
            def draw(self, params: Any, pdk: Any) -> None:
                raise DiagramError(
                    "declarations", "//blocks/inverter:inverter", "synthetic require"
                )

        with (
            mock.patch.object(
                proof_soundness_test,
                "_with_stand_in",
                lambda generator, work, files: _PreDrawRefusal(),
            ),
            self.assertRaisesRegex(
                AssertionError,
                "shard intercepted 0 lowering requests and is not an expected pre-draw DiagramError",
            ),
        ):
            _run_inverter_gf_shard()

        # Allowlisted entry passes with exact DiagramError and fails on mismatch.
        (block, name), (stage, diag) = next(
            iter(proof_soundness_test._EXPECTED_NO_LOWERING_DIAGRAM_ERRORS.items())  # noqa: SLF001
        )
        matching = proof_soundness_test._Outcome(  # noqa: SLF001
            refusal="passes",
            drc="",
            intercepted=0,
            exception=DiagramError(stage, block, diag),
        )
        proof_soundness_test._check_zero_interceptions(block, [(name, matching)])  # noqa: SLF001

        wrong_diag = proof_soundness_test._Outcome(  # noqa: SLF001
            refusal="passes",
            drc="",
            intercepted=0,
            exception=DiagramError(stage, block, "other diagnostic"),
        )
        with self.assertRaisesRegex(AssertionError, "expected DiagramError"):
            proof_soundness_test._check_zero_interceptions(block, [(name, wrong_diag)])  # noqa: SLF001

    def test_baseline_drc_finding_does_not_hide_reversed_finish_refusal(self) -> None:
        # Real inverter on gf180mcuD: REVERSED refuses at FINISH (floating m4
        # island, zero DRC findings) while RULE draws and finishes with a real
        # narrow-metal finding (100 nm m1 stub). The REVERSED FINISH refusal
        # must still fail the shard.
        real_proxy = lower_stand_in.proxy
        with tempfile.TemporaryDirectory() as directory:
            fault_lower = _write_fault_lower(Path(directory), "finish_vs_rule_narrow")

            def patched_proxy(
                files: Path,
                record_dir: Path,
                *,
                completion: lower_stand_in.CompletionName | None = None,
                proxy_bin: Path | None = None,
                real_lower: Path | None = None,
            ) -> Path:
                return real_proxy(
                    files,
                    record_dir,
                    completion=completion,
                    proxy_bin=proxy_bin,
                    real_lower=fault_lower if real_lower is None else real_lower,
                )

            with mock.patch.object(lower_stand_in, "proxy", patched_proxy):
                # Confirm the seed really triggers RULE narrow (finished) and
                # REVERSED FINISH (no DRC finding) on inverter / gf180mcuD.
                inv_args_path = proof_soundness_test._runfile(  # noqa: SLF001
                    _INVERTER_ARGS.removeprefix("@")
                )
                arg_lines = inv_args_path.read_text().splitlines()
                layout_flag = next(
                    line.removeprefix("--layout=")
                    for line in arg_lines
                    if line.startswith("--layout=")
                )
                gf_param_rloc = next(
                    line.removeprefix("--parameters-file=gf180mcuD=")
                    for line in arg_lines
                    if line.startswith("--parameters-file=gf180mcuD=")
                )
                gen = proof_soundness_test.references.resolve(
                    layout_flag,
                    proof_soundness_test._runfile,  # noqa: SLF001
                )
                gf_params = proof_soundness_test.parameters.read_file(
                    proof_soundness_test._runfile(gf_param_rloc),  # noqa: SLF001
                    gen.schematic.parameters_type,
                    gf_param_rloc,
                )
                gf = pdk_testing.load("gf180mcuD")
                baseline = proof_soundness_test._run_layout(  # noqa: SLF001
                    gen,
                    lambda: gf_params,
                    gf,
                    completion=None,
                )
                self.assertEqual(baseline.refusal, "")
                self.assertTrue(
                    baseline.drc.startswith(proof_soundness_test._NARROW),  # noqa: SLF001
                    baseline,
                )
                perturbed = proof_soundness_test._run_layout(  # noqa: SLF001
                    gen,
                    lambda: gf_params,
                    gf,
                    completion="reversed",
                )
                self.assertTrue(
                    perturbed.refusal.startswith(proof_soundness_test._FINISH),  # noqa: SLF001
                    perturbed,
                )
                self.assertEqual(perturbed.drc, "", perturbed)

                rc, output = _run_inverter_gf_shard()
        self.assertEqual(rc, 1, output)
        self.assertIn(proof_soundness_test._FINISH, output)  # noqa: SLF001


if __name__ == "__main__":
    unittest.main()
