# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the stress copy's matching of the subcircuits that it edits
(`stress_models.transform`), which reads their cards as ngspice's own reader
reads them (ledare/toolbox/ngspice/models/model_cards.py), to ngspice itself. Of generated
forms of a subcircuit's cards, whichever the copy accepts, ngspice must give
the subcircuit's transistor the `delvto` and the `mulu0` that it expected, as
ngspice prints them after an operating point.

A subcircuit in GF's form (an instance of its model that gives it `delvto`
and `mulu0`), its .subckt card and its model's instance with blanks or tabs
around "=", their names in either case, and end-of-line comments of each
form, followed by continuations that would give the model another `delvto`
or `mulu0`, or the subcircuit another default scale, after comment lines of
each form; `delvto` given twice, braced or with blanks in it; a card before
the instance that two backslashes end; an instance-like card that ngspice
drops; the subcircuit's other cards with end-of-line comments; a file
included in the subcircuit, or a library's section loaded in it, that would
continue its model's instance; a NUL or another control character in its
cards; a comment that ngspice runs as a command, which sets its transistor's
delvto; and a `.title`, which ngspice reads as a comment in a library.
ngspice's transistor of an instance at a scale, and of one at the
subcircuit's default, must have the descriptor's `delvto` and `mulu0` with
the estimate's shift and factor at that scale.
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import unittest
from collections.abc import Iterator
from pathlib import Path

from ledare.pdk import estimate_part_pb2, pdk_pb2
from ledare.quantity.quantity import Quantity
from ledare.sim import kernel, stress
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models import model_cards, stress_models

# The comment lines and blank lines that a continuation crosses, or doesn't,
# where a ";" begins a card that ngspice drops with its continuations.
_SEPARATORS = (
    "* c",
    "  * c",
    "# c",
    "$ c",
    "  $ c",
    "// c",
    "  // c",
    "; c",
    "  ; c",
    "\t; c",
    ";; c",
    "",
    "   ",
    ".title t",
    ".end",
    "\f* c",
    " ; c",
)
# Blanks around a parameter's "=".
_SPACINGS = ("=", " = ", " =", "= ", "\t=\t")
# What may end a card: end-of-line comments of each form, some holding an
# assignment, and a "$" and a "," that are no comment.
_ENDINGS = (
    "",
    " ; c",
    ";c",
    " // c",
    "//c",
    " $ c",
    "\t$ c",
    " ; ledare_stress=0",
    " $ ledare_stress=0",
    " // ledare_stress=0",
    "$ c",
    ", c",
)


def _ngspice(
    deck: str, spiceinit: list[str], files: dict[str, str] = {}
) -> tuple[int, str]:
    """ngspice's exit status and its output of `deck`, in batch mode, beside
    `files`, by their names."""
    path, environment = kernel.ngspice()
    with tempfile.TemporaryDirectory() as directory:
        for name, text in files.items():
            (Path(directory) / name).write_text(text)
        (Path(directory) / ".spiceinit").write_text(
            "".join(f"{line}\n" for line in spiceinit)
        )
        (Path(directory) / "deck.cir").write_text(deck)
        ran = subprocess.run(
            [path, "-b", "deck.cir"],
            cwd=directory,
            capture_output=True,
            text=True,
            timeout=60,
            env={**os.environ, **environment},
        )
    return ran.returncode, ran.stdout + ran.stderr


def _printed(output: str, vector: str) -> float | None:
    """The value that ngspice printed of `vector`, if it printed one."""
    found = re.search(rf"^{re.escape(vector)} = (\S+)$", output, re.MULTILINE)
    return float(found.group(1)) if found else None


def _query(transistors: list[str]) -> str:
    """A .control section that prints the delvto and mulu0 of each of
    `transistors`, to 12 digits, after an operating point, each on its own,
    so that one that ngspice doesn't simulate prints none of it alone."""
    printed = "".join(
        f"print @m.{t}[{parameter}]\n"
        for t in transistors
        for parameter in ("delvto", "mulu0")
    )
    return f".control\nset numdgt=12\nop\n{printed}.endc\n.end\n"


# The ASCII control characters of the forms: a NUL, and some others.
_CONTROLS = ("\x00", "\x01", "\x08", "\x0b", "\x0c", "\x1a", "\x1b", "\x7f")


# A subcircuit in GF's form, `nf`, whose model's instance gives `delvto` and
# `mulu0` of its own parameters, beside the descriptor's other cell, `pf`.
_DELVTO = "mis_vth*sw"
_MULU0 = "1-mis_k*sw"
_HEADER = ".subckt {cell} d g s b w=1e-6 l=1e-6 nf=1 m=1 sa=0 sb=0 sd=0"
_INSTANCE = (
    "m0 d g s b {model} ad=0 delvto='mis_vth*sw' l=l m=m mulu0='1-mis_k*sw' "
    "nf=nf sa=sa sb=sb sd=sd w=w"
)
# The files beside the library: a continuation that would give the model
# another delvto, as a file and as a library's section, and a second
# transistor in the subcircuit, which a card that ngspice drops follows.
_BESIDE = {
    "plus.spice": "+ delvto=0.05\n",
    "plus_lib.spice": ".lib sec\n+ delvto=0.05\n.endl sec\n",
    "second.spice": "m1 d g s b nf_model\n;c\n",
}
# The instances' size and diffusion, the scale of one, and what the
# subcircuit's own parameters give its delvto and mulu0.
_SIZE = "w=1e-6 l=1e-6 nf=1 sa=3e-7 sb=3e-7"
_SCALE = 0.5
_OWN = (0.01, 1 - 0.1)


def _subcircuit(
    cell: str, header: str = _HEADER, instance: str = _INSTANCE, after: str = ""
) -> list[str]:
    polarity = "nmos" if cell == "nf" else "pmos"
    return [
        header.format(cell=cell),
        ".param mis_vth=0.01",
        ".param mis_k=0.1",
        instance.format(model=f"{cell}_model"),
        *([after] if after else []),
        f".model {cell}_model {polarity} level=54 version=4.5",
        f".ends {cell}",
    ]


def _cased(line: str) -> str:
    """`line` with its names, not its values, in upper case."""
    return re.sub(
        r"(^|\s)([^\s='{]+)(?==|\s|$)", lambda m: m.group(1) + m.group(2).upper(), line
    )


def _subcircuit_forms() -> Iterator[tuple[str, list[str]]]:
    """Each form of `nf`'s cards, by a label."""
    yield "as GF writes it", _subcircuit("nf")
    for spacing in _SPACINGS:
        for upper in (False, True):
            header = _HEADER.replace("=", spacing)
            instance = _INSTANCE.replace("=", spacing)
            if upper:
                header, instance = _cased(header), _cased(instance)
            label = f"spacing {spacing!r}, upper {upper}"
            yield label, _subcircuit("nf", header, instance)
            for ending in _ENDINGS[1:]:
                yield f"{label}, header {ending!r}", _subcircuit("nf", header + ending)
                yield (
                    f"{label}, instance {ending!r}",
                    _subcircuit("nf", instance=instance + ending),
                )
    for separator in _SEPARATORS:
        for continuation in ("+ delvto=0.05", "+ MULU0 = 2", "+ nf=nf"):
            yield (
                f"instance, then {separator!r}, {continuation!r}",
                _subcircuit("nf", after=f"{separator}\n{continuation}"),
            )
        yield (
            f"header, then {separator!r}",
            _subcircuit("nf", header=f"{_HEADER}\n{separator}\n+ ledare_stress=1"),
        )
    for label, lines in (
        ("delvto twice", _subcircuit("nf", instance=_INSTANCE + " DELVTO='0.05'")),
        (
            "braced",
            _subcircuit(
                "nf", instance=_INSTANCE.replace("'mis_vth*sw'", "{{mis_vth*sw}}")
            ),
        ),
        (
            "blanks in it",
            _subcircuit("nf", instance=_INSTANCE.replace("mis_vth*sw", "mis_vth * sw")),
        ),
        ("instance led by blanks", _subcircuit("nf", instance="  " + _INSTANCE)),
        ("header led by blanks", _subcircuit("nf", header="\t" + _HEADER)),
        (
            "backslashes before",
            [*_subcircuit("nf")[:2], ".param mis_k=0.1 \\\\", *_subcircuit("nf")[3:]],
        ),
        (
            "backslashes",
            _subcircuit("nf", instance=_INSTANCE + " \\\\", after="delvto=0.05"),
        ),
        ("dropped instance", _subcircuit("nf", after=";m1 d g s b nf_model delvto=1")),
        ("comment of the scale", _subcircuit("nf", after="* ledare_stress=1")),
        (
            "a .param's end-of-line comment",
            _subcircuit("nf", after=".param x=1 ; delvto=0.05"),
        ),
        (
            "model card continued",
            _subcircuit("nf", after=".model x nmos\n// c\n+ level=54"),
        ),
        ("include", _subcircuit("nf", after='.include "plus.spice"')),
        (
            "include, folded into a dropped card",
            _subcircuit("nf", after=';c \\\\\n.include "second.spice"'),
        ),
        ("library", _subcircuit("nf", after='.lib "plus_lib.spice" sec')),
        ("NUL ending the header", _subcircuit("nf", header=_HEADER + "\x00")),
        (
            "command comment",
            _subcircuit("nf", after="*# alter @m.x0.m0[delvto] = 0.05"),
        ),
        (
            "command comment, ##",
            _subcircuit("nf", after="## alter @m.x0.m0[delvto] = 0.05"),
        ),
        ("title", _subcircuit("nf", after=".title *ng_script")),
        (
            "NUL in the instance",
            _subcircuit("nf", instance=_INSTANCE.replace(" ad=0", "\x00 ad=0")),
        ),
    ):
        yield label, lines
    for control in _CONTROLS:
        yield (
            f"control {control!r}",
            _subcircuit("nf", after=f".param x=1{control}"),
        )


def _descriptor() -> pdk_pb2.Pdk:
    descriptor = pdk_pb2.Pdk()
    core = descriptor.device_classes.add(name="core")
    core.nmos.cell = "nf"
    core.pmos.cell = "pf"
    return descriptor


def _simulation() -> simulation_pb2.Simulation:
    simulation = simulation_pb2.Simulation()
    stated = simulation.stress_subcircuits
    stated.section.file = "lib.spice"
    stated.section.section = "fets"
    stated.delvto = _DELVTO
    stated.mulu0 = _MULU0
    return simulation


def _estimate() -> estimate_part_pb2.EstimatePart:
    estimate = estimate_part_pb2.EstimatePart(name="estimated_stress")
    for polarity in ("nmos", "pmos"):
        estimate.stress.classes.add(
            device_class="core",
            polarity=polarity,
            kvth0=Quantity(value=1e-8, unit="V*m"),
            ku0=Quantity(value=-2e-8, unit="m"),
            wkvth0=Quantity(value=2e-7, unit="m"),
            wku0=Quantity(value=0.0, unit="m"),
            reference=Quantity(value=4.4e-7, unit="m"),
        )
    return estimate


class SubcircuitNgspiceTest(unittest.TestCase):
    def test_an_edited_subcircuit_gives_what_the_copy_expects(self) -> None:
        coefficients = stress.Coefficients(1e-8, -2e-8, 2e-7, 0.0, 4.4e-7)
        expected = {
            "x0": stress.shift(coefficients, 1e-6, 1e-6, 3e-7, 3e-7, _SCALE),
            "x1": stress.shift(coefficients, 1e-6, 1e-6, 3e-7, 3e-7, 0.0),
        }
        accepted: list[str] = []
        refused = 0
        for label, lines in _subcircuit_forms():
            text = "\n".join(
                [
                    ".lib fets",
                    ".param sw=1",
                    *lines,
                    *_subcircuit("pf"),
                    ".endl fets",
                    "",
                ]
            )
            stressing = stress_models.Stressing.of(
                _descriptor(), _simulation(), [_estimate()], 1.0
            )
            assert stressing is not None
            with self.subTest(form=label, lines=lines):
                try:
                    reading = model_cards.read_text(text, "lib.spice", beside=_BESIDE)
                    edited = stressing.stressed("lib.spice", reading)
                except (stress_models.StressModelsError, model_cards.CardError):
                    refused += 1
                    continue
                accepted.append(label)
                assert edited is not None
                with tempfile.TemporaryDirectory() as directory:
                    library = Path(directory) / "lib.spice"
                    library.write_text(edited)
                    for name, beside in _BESIDE.items():
                        (Path(directory) / name).write_text(beside)
                    deck = (
                        f'* forms of a subcircuit\n.lib "{library}" fets\n'
                        f"X0 d g 0 0 nf {_SIZE} {stress.PARAMETER}={_SCALE!r}\n"
                        f"X1 d g 0 0 nf {_SIZE}\nVD d 0 1\nVG g 0 1\n"
                        + _query(["x0.m0", "x1.m0", "x0.m1"])
                    )
                    status, output = _ngspice(deck, ["set ngbehavior=hsa"])
                self.assertEqual(status, 0, output)
                # No transistor in the subcircuit but its model's instance.
                self.assertIsNone(_printed(output, "@m.x0.m1[delvto]"), output)
                for instance, (vth, mobility) in expected.items():
                    delvto = _printed(output, f"@m.{instance}.m0[delvto]")
                    mulu0 = _printed(output, f"@m.{instance}.m0[mulu0]")
                    assert delvto is not None and mulu0 is not None, output
                    self.assertAlmostEqual(delvto, _OWN[0] + vth, delta=1e-12)
                    self.assertAlmostEqual(mulu0, _OWN[1] * mobility, delta=1e-9)
        print(f"subcircuits: {len(accepted)} forms accepted, {refused} refused")
        # It reads, rather than refuses, blanks around "=", names in either
        # case, and a continuation that a dropped card takes.
        for spacing in _SPACINGS:
            for upper in (False, True):
                self.assertIn(f"spacing {spacing!r}, upper {upper}", accepted)
        for separator in ("; c", "  ; c", "\t; c", ";; c"):
            self.assertIn(f"header, then {separator!r}", accepted)
            self.assertIn(f"instance, then {separator!r}, '+ delvto=0.05'", accepted)
        # It refuses a line that includes a file or a library's section, a
        # control character and a command; and reads a `.title`, which ngspice
        # reads as a comment in a file that a deck loads a section of.
        for label, _ in _subcircuit_forms():
            if label.startswith(("include", "library", "NUL", "control", "command")):
                self.assertNotIn(label, accepted)
        self.assertIn("title", accepted)


if __name__ == "__main__":
    unittest.main()
