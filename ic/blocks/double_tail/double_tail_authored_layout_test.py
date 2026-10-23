"""Complete authored variants: physical checks and construction comparisons."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from unittest.mock import patch

from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import draw_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare import parameters
from ic.ledare.layout import check, dummies, gds
from ic.ledare.layout.block_golden import CHANGES
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.inspection import Frame, difference, inspect
from ic.ledare.pdk import pdk as pdks

PDK = MAGIC = NETGEN = KLAYOUT = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    located = files.Rlocation(name)
    assert located is not None
    return Path(located)


class AuthoredTest(unittest.TestCase):
    def test_complete_routing(self) -> None:
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        pdk = pdks.load(PDK)
        p = parameters.parse(
            runfile(f"_main/ic/blocks/double_tail/params/{PDK}.textproto").read_text(),
            DoubleTailParams,
        )
        block = double_tail(p, pdk)
        signals: Counter[Shape] = Counter()
        paired_shapes: tuple[Shape, ...] = ()
        native_shapes: tuple[Shape, ...] = ()
        for paired, feedback in (
            (False, "direct"),
            (True, "direct"),
            (True, "reversed"),
            (True, "balanced"),
        ):
            with self.subTest(paired=paired, feedback=feedback):
                target = Layout(block, pdk)
                with patch.object(
                    Layout, "rows", side_effect=AssertionError("automatic routing")
                ):
                    result = draw_double_tail(
                        p, target, paired_supply=paired, feedback=feedback
                    )
                native = result.native
                self.assertFalse(target.plans)
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "m4") for s in native.shapes)
                )
                if native_shapes:
                    self.assertEqual(native.shapes, native_shapes)
                native_shapes = native.shapes
                frame = Frame("mirror_x", 0, 0)
                snapshot = tuple(target.cell.shapes)
                report = inspect(
                    block,
                    result.drawn,
                    native,
                    net="fn",
                    frame=frame,
                    layers=("m1", "m2", "m3", "m4", "via1", "via2", "via3"),
                    radius_nm=1000,
                )
                self.assertEqual(tuple(target.cell.shapes), snapshot)
                self.assertFalse(report.unmapped_nets)
                self.assertFalse(
                    any(c.differences for c in report.comparisons if c.role == c.ROUTE)
                )
                self.assertEqual(
                    any(c.differences for c in report.comparisons if c.net == "vdd"),
                    not paired,
                )
                crossing_owners = {
                    owner
                    for comparison in report.comparisons
                    if comparison.net in ("outp", "outn")
                    for residual in comparison.differences
                    for owner in residual.owners
                }
                self.assertTrue(crossing_owners & {"cross_p", "cross_n"})
                cell = target.finish()
                self.assertEqual(
                    tuple(cell.shapes[: len(native.shapes)]), native.shapes
                )
                self.assertEqual(
                    {pin.net for pin in cell.pins},
                    set(block.pins),
                )
                self.assertEqual(cell.dummies, list(native.dummies))
                if not paired:
                    signals = Counter(s for s in cell.shapes if s.net != "vdd")
                elif feedback == "direct":
                    self.assertEqual(
                        Counter(s for s in cell.shapes if s.net != "vdd"), signals
                    )
                    paired_shapes = tuple(cell.shapes)
                else:
                    self.assertEqual(
                        Counter(
                            s for s in cell.shapes if s.net not in ("outp", "outn")
                        ),
                        Counter(
                            s for s in paired_shapes if s.net not in ("outp", "outn")
                        ),
                    )
                    for layer in {
                        s.layer for s in cell.shapes if s.net in ("outp", "outn")
                    }:
                        a = [
                            s.rect
                            for s in cell.shapes
                            if s.net == "outp" and s.layer == layer
                        ]
                        b = [
                            s.rect
                            for s in cell.shapes
                            if s.net == "outn" and s.layer == layer
                        ]
                        if feedback == "balanced":
                            self.assertEqual(
                                sum(r.area for r in difference(a)),
                                sum(r.area for r in difference(b)),
                                layer,
                            )
                        else:
                            original = [
                                frame.rect(s.rect)
                                for s in paired_shapes
                                if s.net == "outp" and s.layer == layer
                            ]
                            self.assertFalse(
                                difference(original, b) or difference(b, original),
                                layer,
                            )
                self._verify(target, root / f"paired_{paired}_{feedback}")

    def _verify(self, target: Layout, directory: Path) -> None:
        directory.mkdir(parents=True, exist_ok=True)
        cell = target.finish()
        drawing = directory / "layout.gds"
        spice = directory / "schematic.spice"
        gds.write(cell, target.tech, drawing)
        spice.write_text(
            dummies.netlist(
                target.schematic.package, dummies.by_module(cell), target.pdk.descriptor
            )
        )
        drc = check.drc_report(
            target.pdk, drawing, directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
        )
        self.assertEqual(drc.violations, 0, drc)
        lvs = check.lvs_report(
            runfile(MAGIC),
            runfile(NETGEN),
            target.pdk,
            drawing,
            spice,
            directory / "lvs",
        )
        self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)

    def test_wider_pmos_latch(self) -> None:
        """Clock via pads stay clear of the tail collector as PMOS width grows."""
        pdk = pdks.load(PDK)
        p = parameters.parse(
            runfile(f"_main/ic/blocks/double_tail/params/{PDK}.textproto").read_text(),
            DoubleTailParams,
        )
        p.latch_p.w.um *= 1.5
        p.tail2.w.um *= 1.5
        target = Layout(double_tail(p, pdk), pdk)
        draw_double_tail(p, target)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        self._verify(target, root / "wider_pmos")

    def test_quad_is_explicitly_unsupported(self) -> None:
        pdk = pdks.load(PDK)
        p = parameters.parse(
            runfile(f"_main/ic/blocks/double_tail/params/{PDK}.textproto").read_text(),
            DoubleTailParams,
        )
        p.input_pair = DoubleTailParams.CROSS_COUPLED_QUAD
        target = Layout(double_tail(p, pdk), pdk)
        with self.assertRaisesRegex(LayoutError, "plain input pair"):
            draw_double_tail(p, target)
        self.assertFalse(target.cell.shapes)

    def test_changed_contact_counts_and_feedback_pitch(self) -> None:
        """Review regressions: collected drains, rail extensions and gate
        spines; and the golden's size variants whose routing the metric
        solve's tie order moved, as block_golden makes them."""
        pdk = pdks.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        cases = ["pmos_fingers", "tail_fingers", "pmos_width"]
        varied = {
            "pmos_narrow": ("latch_p", "width*2/3"),
            "tail_width": ("tail2", "width*3/2"),
            "tail_narrow": ("tail2", "width*2/3"),
        }
        cases += varied
        if PDK == "gf180mcuD":
            cases.append("ground_joint")
        for name in cases:
            with self.subTest(case=name):
                p = parameters.parse(
                    runfile(
                        f"_main/ic/blocks/double_tail/params/{PDK}.textproto"
                    ).read_text(),
                    DoubleTailParams,
                )
                if name == "pmos_fingers":
                    p.latch_p.fingers *= 2
                elif name == "tail_fingers":
                    p.tail2.fingers *= 2
                elif name == "pmos_width":
                    p.latch_p.w.um *= 1.5
                elif name in varied:
                    field, change = varied[name]
                    CHANGES[change](getattr(p, field), pdk.grid_nm)
                else:
                    p.tail1.multiplier *= 2
                target = Layout(double_tail(p, pdk), pdk)
                draw_double_tail(p, target)
                self._verify(target, root / name)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN, KLAYOUT = sys.argv[1:5]
    del sys.argv[1:5]
    unittest.main()
