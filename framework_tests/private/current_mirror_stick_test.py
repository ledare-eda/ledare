# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's stick diagrams, their expansion and the lowering on the current
mirror (blocks/current_mirror), which draws from its own diagram,
current_mirror.stk: the counterparts on Stick of what its picture's test
held (proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the diagram
or from a copy changed in memory, at the block's and its variants'
parameters or at others that no target declares:

- its rows, M2 M1 M2 over its tap, placed natively, which draw none of the
  routing's layers, with a dummy at each end where the parameters ask for
  them, and a pin of each of its ports;
- its diode, which joins every gate bar of the row at odd finger counts,
  and the rows' placement's refusal of an output that its places can't
  split evenly, at its place in the diagram;
- a pin written on another net than its port's, which the front end
  refuses where it is written, as the picture's expansion refused a port
  named on another net's straps;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell in every variant, with its output collected on m2, as
  it draws it, and on m3, as current_mirror_case.py's variant collects it,
  as its picture's test renamed both collectors.

What it says elsewhere is held elsewhere: its routing as expanded by
stick_expansions_golden, the cells that the harness lowers, with DRC and
LVS, by stick_current_mirror_check_test_<pdk>, the expansions and
declarations of the build's actions by stick_chain_test, its cells at its
derived gaps against those gaps by derived_gaps_test, its layouts drawn
with the order completion perturbed by its proof's soundness tests, and its
layout's cells by the block's own golden. Its diagram declares no symmetry,
as its picture declared none, so stick_diagrams_test pins no point without
an image (stick/current_mirror_unpaired.commented.txt).

    current_mirror_stick_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import functools
import importlib
import re
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.current_mirror import current_mirror_parameters
from blocks.current_mirror.current_mirror import current_mirror
from blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParameters
from framework_tests.private import current_mirror_case
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks

_BLOCK = "//blocks/current_mirror:current_mirror"

# The block and its variants, by their targets' names
# (blocks/current_mirror/BUILD.bazel).
_VARIANTS = (
    "current_mirror",
    "current_mirror_length0p9",
    "current_mirror_length1p1",
    "current_mirror_ratio1",
    "current_mirror_width3p6",
    "current_mirror_width4p4",
)


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments, and a directory for the
    diagram's changed copies."""

    diagram: Path
    descriptors: Path
    programs: diagram.Programs
    copies: Path


def params(variant: str, pdk: str) -> CurrentMirrorParameters:
    """The parameters of the block's `variant` on `pdk`, from its
    parameters library."""
    library = importlib.import_module(f"blocks.current_mirror.{variant}_parameters")
    return library.parameters(pdk)


def _cases() -> list[tuple[str, str]]:
    """Each variant on each PDK."""
    return [
        (variant, pdk)
        for variant in _VARIANTS
        for pdk in current_mirror_parameters.PROCESSES
    ]


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _changed(old: str, new: str) -> str:
    """The diagram with its one `old` written `new`."""
    text = _text()
    assert text.count(old) == 1, old
    return text.replace(old, new)


def _layout(text: str | None = None) -> diagram_drawer.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "current_mirror.stk"
        path.write_text(text)
    return diagram_drawer.DiagramLayout(
        current_mirror,
        diagram.Diagram(
            path,
            _Files.descriptors,
            tuple(current_mirror_parameters.PROCESSES),
            _BLOCK,
        ),
        _Files.programs,
    )


@functools.cache
def _drawn(variant: str, pdk: str) -> diagram_drawer.DrawnLayout:
    """The block's `variant` drawn from its diagram on `pdk`."""
    return _layout().draw(params(variant, pdk), pdks.load(pdk))


def _sizes(fingers: int, ratio: int) -> CurrentMirrorParameters:
    """Parameters that no target declares: the block's width and length,
    as its odd-finger qualification points take them."""
    p = CurrentMirrorParameters(fingers=fingers, ratio=ratio)
    p.w.um = 4 if fingers == 1 else 3.6
    p.l.um = 1
    return p


class MirrorRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # The row's fingers as the parameters size them, a dummy at each
        # end where they ask for one (the unity-ratio mirror on sky130A),
        # a pin of each port, and the routing lowered from the expansion:
        # the native placement draws none of the routing's layers.
        for variant, pdk in _cases():
            with self.subTest(variant=variant, pdk=pdk):
                p = params(variant, pdk)
                layout = _drawn(variant, pdk)
                native = layout.rows
                assert native is not None
                self.assertEqual(
                    layout.fingers,
                    {"M1": p.fingers, "M2": p.fingers * p.ratio},
                )
                self.assertEqual(
                    sum(d.mosfet.fingers for d in layout.cell.dummies),
                    2 * p.dummies,
                )
                self.assertEqual(
                    {pin.net for pin in layout.cell.pins}, {"iin", "iout", "vss"}
                )
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
                )

    def test_odd_fingers_connect_every_gate_bar(self) -> None:
        # The diagram's diode (`strap("iin", contacts(mirror, "iin"),
        # gate(mirror, "iin"))`) joins every gate bar of the row, which odd
        # finger groups have more than one of: the draw finishes the
        # layout, which checks that each bar connects.
        for name in current_mirror_parameters.PROCESSES:
            for count in (1, 3):
                with self.subTest(pdk=name, fingers=count):
                    layout = _layout().draw(_sizes(count, 2), pdks.load(name))
                    native = layout.rows
                    assert native is not None
                    row = native.rows[0]
                    gates = [
                        c.name
                        for c in row.contacts
                        if c.shape.net == "iin" and c.kind == "gate"
                    ]
                    self.assertGreater(len(gates), 1)

    def test_unsplittable_output_is_refused_at_the_row(self) -> None:
        # One finger of M2 can't stand at both of its places in M2 M1 M2:
        # the rows' placement refuses it, at the row's place in the
        # diagram.
        for name in current_mirror_parameters.PROCESSES:
            with self.subTest(pdk=name):
                with self.assertRaises(diagram.DiagramError) as raised:
                    _layout().draw(_sizes(1, 1), pdks.load(name))
                self.assertEqual(raised.exception.stage, "placement")
                self.assertRegex(str(raised.exception), "M2.*can't be split evenly")


class MirrorPinsTest(unittest.TestCase):
    def test_a_pin_on_another_net_is_refused(self) -> None:
        # iin's pin, its column on the gate strap's via, written on vss:
        # the wire of iin lists a column of another net, which the front end
        # refuses at the column, before any row is declared.
        moved = _changed(
            'iin := column("iin", to = "top", pin = "top")',
            'iin := column("vss", to = "top", pin = "top")',
        )
        with self.assertRaises(diagram.DiagramError) as raised:
            _layout(moved).draw(
                params("current_mirror", "gf180mcuD"), pdks.load("gf180mcuD")
            )
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertIn(
            f"{_BLOCK}: its stick diagram fails in the variant:\n",
            str(raised.exception),
        )
        self.assertIn("`iin`", str(raised.exception))


# A label, `name :=`, outside the diagram's strings.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")

# A string of the diagram's: a net, a layer, a pattern or a reason.
_STRING = re.compile(r'"[^"]*"')


def _relabelled(text: str) -> str:
    """`text` with each of its labels renamed, wherever it names one
    outside a string, so that the names sort the other way round."""
    labels = sorted(set(_LABEL.findall(text)))
    renamed = {label: f"z{len(labels) - k:03d}" for k, label in enumerate(labels)}
    word = re.compile(r"\b(" + "|".join(map(re.escape, labels)) + r")\b")
    parts = []
    start = 0
    for string in _STRING.finditer(text):
        parts.append(word.sub(lambda m: renamed[m[1]], text[start : string.start()]))
        parts.append(string[0])
        start = string.end()
    parts.append(word.sub(lambda m: renamed[m[1]], text[start:]))
    return "".join(parts)


def _collected(layer: str) -> str:
    """The block's diagram with its output collected on `layer`, as
    current_mirror_case.py's variant writes it on m3."""
    if layer == "m2":
        return _text()
    return _changed(current_mirror_case.COLLECTOR, current_mirror_case.COLLECTOR_M3)


class MirrorNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, draw
        # the same cell, with dummies too, its output collected on either
        # layer, so that neither collector's vias are named by the order of
        # their names.
        for layer in current_mirror_case.LAYERS:
            text = _collected(layer)
            relabelled = _relabelled(text)
            self.assertNotEqual(relabelled, text)
            written, renamed = _layout(text), _layout(relabelled)
            for variant, pdk in _cases():
                with self.subTest(layer=layer, variant=variant, pdk=pdk):
                    p, rules = params(variant, pdk), pdks.load(pdk)
                    self.assertEqual(
                        renamed.draw(p, rules).cell.fingerprint(),
                        written.draw(p, rules).cell.fingerprint(),
                    )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
