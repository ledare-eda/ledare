# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests stress_models.py: the estimate of the stress written into a
library's MOSFET subcircuits, and each way in which the library, the
descriptor or the estimate can differ from what it states, which fails."""

from __future__ import annotations

import unittest

from ledare.pdk import estimate_part_pb2, pdk_pb2
from ledare.quantity.quantity import Quantity
from ledare.sim import stress
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models import model_cards, stress_models

_DELVTO = "mis_vth*sw"
_MULU0 = "1-mis_k*sw"
_HEADER = ".subckt {cell} d g s b w=1e-5 l=2.8e-7 nf=1 m=1 sa=0 sb=0 sd=0"
_INSTANCE = (
    f"m0 d g s b {{cell}} delvto='{_DELVTO}' l=l m=m mulu0='{_MULU0}' nf=nf "
    "sa=sa sb=sb sd=sd w=w"
)


def _subcircuit(cell: str, instance: str = _INSTANCE, header: str = _HEADER) -> str:
    return "\n".join(
        [
            header.format(cell=cell),
            ".param mis_vth='agauss(0,1e-3,1)'",
            instance.format(cell=cell),
            f".ends {cell}",
        ]
    )


def _library(*subcircuits: str, section: str = "fets") -> str:
    return "\n".join(
        [
            "* a library",
            ".lib typical",
            ".lib 'lib.spice' fets",
            ".endl typical",
            "",
            f".lib {section}",
            *subcircuits,
            f".endl {section}",
            "",
        ]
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
    stated.section.file = "pdk/lib.spice"
    stated.section.section = "fets"
    stated.delvto = _DELVTO
    stated.mulu0 = _MULU0
    return simulation


def _estimate(*classes: tuple[str, str]) -> estimate_part_pb2.EstimatePart:
    estimate = estimate_part_pb2.EstimatePart(name="estimated_stress")
    for device_class, polarity in classes or (("core", "nmos"), ("core", "pmos")):
        estimate.stress.classes.add(
            device_class=device_class,
            polarity=polarity,
            kvth0=Quantity(value=1e-8, unit="V*m"),
            ku0=Quantity(value=-2e-8, unit="m"),
            wkvth0=Quantity(value=2e-7, unit="m"),
            wku0=Quantity(value=0.0, unit="m"),
            reference=Quantity(value=4.4e-7, unit="m"),
        )
    return estimate


# The files that a subcircuit's section includes: one of a card of its own,
# and one whose first line would continue the card before the include.
_BESIDE = {"plus.spice": "* plus\n.param plus=1\n", "more.spice": "+ delvto=0.05\n"}


def _stressed(
    text: str,
    estimate: estimate_part_pb2.EstimatePart | None = None,
) -> str:
    stressing = stress_models.Stressing.of(
        _descriptor(), _simulation(), [estimate or _estimate()], 1.0
    )
    assert stressing is not None
    found = stressing.stressed(
        "pdk/lib.spice", model_cards.read_text(text, "lib.spice", beside=_BESIDE)
    )
    assert found is not None
    stressing.check()
    return found


class StressModelsTest(unittest.TestCase):
    def test_the_estimate_is_written_into_each_subcircuit(self) -> None:
        other = _subcircuit("other")
        text = _library(_subcircuit("nf"), other, _subcircuit("pf"))
        lines = _stressed(text).split("\n")
        coefficients = stress.Coefficients(1e-8, -2e-8, 2e-7, 0.0, 4.4e-7)
        added = stress.lines(coefficients, 1.0)
        start = lines.index(_HEADER.format(cell="nf") + " ledare_stress=0")
        self.assertEqual(
            lines[start : start + 4 + len(added)],
            [
                _HEADER.format(cell="nf") + " ledare_stress=0",
                ".param mis_vth='agauss(0,1e-3,1)'",
                *added,
                "m0 d g s b nf delvto='(mis_vth*sw)+ledare_stress_dvth0' l=l m=m "
                "mulu0='(1-mis_k*sw)*ledare_stress_mulu0' nf=nf sa=sa sb=sb sd=sd "
                "w=w",
                ".ends nf",
            ],
        )
        self.assertIn(other, "\n".join(lines))
        self.assertIn(_HEADER.format(cell="pf") + " ledare_stress=0", lines)
        # A card of the subcircuit's own, as a model's, may be continued.
        carded = _subcircuit("nf").replace(
            "\nm0", "\n.model nmos_card nmos\n* its parameters\n+ level=54\nm0"
        )
        self.assertIn("+ level=54", _stressed(_library(carded, _subcircuit("pf"))))
        # Outside the section, the library is as it was.
        self.assertEqual(lines[:6], text.split("\n")[:6])

    def test_other_files_are_not_the_library(self) -> None:
        stressing = stress_models.Stressing.of(
            _descriptor(), _simulation(), [_estimate()], 1.0
        )
        assert stressing is not None
        self.assertIsNone(
            stressing.stressed("pdk/other.spice", model_cards.read_text("* other\n"))
        )
        with self.assertRaisesRegex(stress_models.StressModelsError, "isn't a model"):
            stressing.check()

    def test_a_library_that_differs_from_the_descriptor_fails(self) -> None:
        nf, pf = _subcircuit("nf"), _subcircuit("pf")
        cases = {
            "defines section fets 0 times": _library(nf, pf, section="other"),
            "nf 0 times": _library(pf),
            "nf 2 times": _library(nf, nf, pf),
            "ends other": _library(nf, pf).replace(".ends pf", ".ends other"),
            "doesn't declare sb": _library(
                _subcircuit("nf", header=_HEADER.replace(" sb=0", "")), pf
            ),
            "already assigns or reads ledare_stress": _library(
                _subcircuit("nf", header=_HEADER + " ledare_stress=1"), pf
            ),
            "holds 2 models' instances": _library(
                _subcircuit("nf", instance=_INSTANCE + "\n" + _INSTANCE), pf
            ),
            "holds 0 models' instances": _library(
                _subcircuit("nf", instance="x0 d g s b other"), pf
            ),
            "doesn't pass the subcircuit's sa": _library(
                _subcircuit("nf", instance=_INSTANCE.replace("sa=sa", "sa=0")), pf
            ),
            "model's instance is continued": _library(
                _subcircuit("nf", instance=_INSTANCE + "\n+ ad=ad"), pf
            ),
            # ngspice joins a continuation line across comments and blank
            # lines, so that each would give the model another mulu0, or
            # the subcircuit another scale.
            "instance is continued, across comments": _library(
                _subcircuit("nf", instance=_INSTANCE + "\n* a comment\n+ mulu0='1'"),
                pf,
            ),
            "is continued, across comments and blank lines": _library(
                _subcircuit("nf", instance=_INSTANCE + "\n\n+ mulu0='1'"), pf
            ),
            ".subckt line is continued": _library(
                _subcircuit(
                    "nf",
                    header=_HEADER + "\n* a comment\n+ ledare_stress=1",
                ),
                pf,
            ),
            "end-of-line comment": _library(
                _subcircuit("nf", instance=_INSTANCE + " $ mulu0='1'"), pf
            ),
            # ngspice inserts an included file's cards before it joins
            # continuations, so its first line could continue the instance,
            # or its cards define the subcircuit again; and a library's
            # section, which would be loaded into it.
            "includes a file": _library(
                _subcircuit("nf", instance=_INSTANCE + '\n.include "plus.spice"'), pf
            ),
            "loads a library's section": _library(
                _subcircuit("nf", instance=_INSTANCE + "\n.lib 'lib.spice' typical"),
                pf,
            ),
            "gives delvto='mis_vth'": _library(
                _subcircuit("nf", instance=_INSTANCE.replace(_DELVTO, "mis_vth")), pf
            ),
            "gives mulu0=nothing": _library(
                _subcircuit("nf", instance=_INSTANCE.replace(f"mulu0='{_MULU0}'", "")),
                pf,
            ),
            "given twice, delvto": _library(
                _subcircuit("nf", instance=_INSTANCE + f" delvto='{_DELVTO}'"), pf
            ),
        }
        for message, text in cases.items():
            with self.subTest(message=message):
                with self.assertRaisesRegex(stress_models.StressModelsError, message):
                    _stressed(text)
        # What ngspice can't read, a subcircuit without its .ends, and what the
        # reader refuses of any model file: a control character, and a
        # continuation that an included file's line makes.
        for message, text in (
            ("Mismatch of .subckt", _library(nf, pf).replace(".ends pf\n", "")),
            (
                "control character",
                _library(_subcircuit("nf", header=_HEADER + "\x00"), pf),
            ),
            (
                "a line of another file continues",
                _library(
                    _subcircuit("nf", instance=_INSTANCE + '\n.include "more.spice"'),
                    pf,
                ),
            ),
        ):
            with self.subTest(message=message):
                with self.assertRaisesRegex(model_cards.CardError, message):
                    _stressed(text)

    def test_an_estimate_that_differs_from_the_descriptor_fails(self) -> None:
        text = _library(_subcircuit("nf"), _subcircuit("pf"))
        cases = {
            "no coefficients of core pmos": _estimate(("core", "nmos")),
            "core nmos twice": _estimate(
                ("core", "nmos"), ("core", "nmos"), ("core", "pmos")
            ),
            "thick pmos, which the descriptor has no MOSFET class of": _estimate(
                ("core", "nmos"), ("core", "pmos"), ("thick", "pmos")
            ),
        }
        for message, estimate in cases.items():
            with self.subTest(message=message):
                with self.assertRaisesRegex(stress_models.StressModelsError, message):
                    _stressed(text, estimate=estimate)

    def test_the_configuration_and_the_estimates_go_together(self) -> None:
        bare = simulation_pb2.Simulation()
        self.assertIsNone(stress_models.Stressing.of(_descriptor(), bare, [], 1.0))
        with self.assertRaisesRegex(stress_models.StressModelsError, "names no"):
            stress_models.Stressing.of(_descriptor(), bare, [_estimate()], 1.0)
        with self.assertRaisesRegex(stress_models.StressModelsError, "there are 0"):
            stress_models.Stressing.of(_descriptor(), _simulation(), [], 1.0)
        with self.assertRaisesRegex(stress_models.StressModelsError, "there are 2"):
            stress_models.Stressing.of(
                _descriptor(), _simulation(), [_estimate(), _estimate()], 1.0
            )
        unstated = _simulation()
        unstated.stress_subcircuits.ClearField("mulu0")
        with self.assertRaisesRegex(stress_models.StressModelsError, "needs its"):
            stress_models.Stressing.of(_descriptor(), unstated, [_estimate()], 1.0)


if __name__ == "__main__":
    unittest.main()
