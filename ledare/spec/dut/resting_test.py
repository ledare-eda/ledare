# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of what a spec check's report says that its netlist rests on
(`block.record_resting`): the extraction's estimate of its transistors'
nrs and nrd, Ledare's estimate of a finger's stress where the models leave
it out, and before layout a schematic's transistors' want of the stress,
the models' or the estimate's."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ledare.circuit import cards_testing, circuit_pb2, extraction_pb2
from ledare.layout import extracted
from ledare.layout import extracted_marks as marks_lib
from ledare.pdk import estimate_part_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec import spec_report_pb2
from ledare.spec.dut import block


def _schematic(pdk: pdk_lib.Pdk, mosfet: bool) -> Block:
    """A block of one core NMOS, or of one resistor of the PDK's first
    resistor class."""
    netlist = Netlist()
    if mosfet:
        core = pdk.device_class("core")
        nmos = core.nmos(w=core.min_width_nm, l=core.min_length_nm)
        netlist.add("M1", nmos, d="a", g="a", s="b", b="b")
    else:
        name = pdk.descriptor.resistor_classes[0].name
        resistor = pdk.resistor_class(name).resistor(l=10_000)
        netlist.add("R1", resistor, a="a", b="b", body="b")
    return netlist.build("dut", [inout("a"), ground("b")])


def _extracted(
    schematic: Block, marks: str = "", body: str = ""
) -> extracted.Extracted:
    """`schematic` as an extraction's typed result would give it: a module
    of the cards of its devices' lines `body`, whose schematic it is, and
    the fields that the extraction's marks `marks` state (extracted_marks.py),
    its own fill none where they state none."""
    module = circuit_pb2.Module(
        name="dut_extracted",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=schematic.module.ports,
        cards=cards_testing.cards(body),
    )
    package = circuit_pb2.Package(top="dut_extracted", modules=[module])
    return extracted.Extracted(
        block=Block(package, schematic=schematic),
        extraction=extraction_pb2.Extraction(),
        points={},
        sizes={},
        estimated_squares=marks_lib.estimated_squares(marks),
        own_fill=marks_lib.own_fill(marks) or marks_lib.OwnFill(0, 0),
    )


# An estimate of a finger's stress, as `stress_estimates.load` gives it:
# of the core NMOS alone.
_STRESS = estimate_part_pb2.EstimatePart(
    name="estimated_diffusion_stress",
    phrase="diffusion's stress",
    firmness=estimate_part_pb2.ROUGH,
    basis=estimate_part_pb2.OTHER_PDK_FIGURE,
    source="SKY130's coefficients",
    missing="the PDK's cards leave it out",
    stress=estimate_part_pb2.DiffusionStress(
        classes=[
            estimate_part_pb2.ClassStress(
                device_class="core",
                polarity="nmos",
                kvth0=Quantity(value=9.8e-9, unit="V*m"),
                ku0=Quantity(value=-2.7e-8, unit="m"),
                wkvth0=Quantity(value=2e-7, unit="m"),
                wku0=Quantity(value=0, unit="m"),
                reference=Quantity(value=4.4e-7, unit="m"),
            )
        ]
    ),
)


def _finger(pdk: pdk_lib.Pdk, polarity: str = "nmos") -> str:
    """An extracted finger's line of the core class's MOSFET of `polarity`
    on gf180mcuD, in metres, its diffusion 0.44 and 1 um long."""
    cell = getattr(pdk.device_class("core").descriptor, polarity).cell
    return f"X0 a a b b {cell} w=1e-06 l=2.8e-07 sa=4.4e-07 sb=1e-06\n"


def _report(
    pdk: pdk_lib.Pdk,
    dut: Block | extracted.Extracted,
    is_extracted: bool,
    stressed: tuple[estimate_part_pb2.EstimatePart, ...] = (),
    declined: frozenset[str] = frozenset(),
    overrides: dict[str, float] | None = None,
) -> spec_report_pb2.SpecReport:
    report = spec_report_pb2.SpecReport(
        pdk=pdk.name,
        netlist=(
            spec_report_pb2.SpecReport.EXTRACTED
            if is_extracted
            else spec_report_pb2.SpecReport.SCHEMATIC
        ),
    )
    of = dut if isinstance(dut, extracted.Extracted) else None
    netlist = dut.block if isinstance(dut, extracted.Extracted) else dut
    block.record_resting(
        netlist, pdk, report, stressed, declined, overrides or {}, extracted=of
    )
    block.record_stressed(netlist, pdk, report, stressed, declined, overrides or {})
    return report


def _recorded(
    pdk: pdk_lib.Pdk,
    dut: Block | extracted.Extracted,
    is_extracted: bool,
    stressed: tuple[estimate_part_pb2.EstimatePart, ...] = (),
    declined: frozenset[str] = frozenset(),
    overrides: dict[str, float] | None = None,
) -> list[str]:
    return list(_report(pdk, dut, is_extracted, stressed, declined, overrides).resting)


class RestingTest(unittest.TestCase):
    def test_an_extraction_rests_on_ledares_estimate_where_it_gives_others(
        self,
    ) -> None:
        """On both PDKs an extracted netlist rests on Ledare's estimate of
        its transistors' nrs and nrd where the extraction counts some whose
        squares differ from the wide-contact reading alone, with how many
        and the most that it adds to a terminal; where it counts none, or
        has no transistors, it rests on none."""
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_testing.load(name)
            with self.subTest(pdk=name):
                schematic = _schematic(pdk, True)
                counted = marks_lib.EstimatedSquares(2, 6, 0.0523416)
                # The marks as the extraction writes them (the card writer's
                # `marks`, ledare/circuit/extraction_cards.rs,
                # which extracted_marks_rust_test.py holds to these lines).
                marked = _extracted(
                    schematic,
                    "* ledare: estimated squares 2 of 6, at most 0.0523416 ohms a "
                    "terminal\n",
                )
                self.assertEqual(
                    _recorded(pdk, marked, True), [block.estimated_squares(counted)]
                )
                none = _extracted(
                    schematic,
                    "* ledare: estimated squares 0 of 6, at most 0 ohms a terminal\n",
                )
                self.assertEqual(_recorded(pdk, none, True), [])
                self.assertEqual(
                    _recorded(pdk, _extracted(_schematic(pdk, False)), True), []
                )

    def test_the_estimates_words_name_its_count_and_its_size(self) -> None:
        """The words name how many transistors rest on the estimate, of how
        many, and the most that it adds to a terminal, to two significant
        figures in the unit that keeps one to three digits before the
        point."""
        self.assertEqual(
            block.estimated_squares(marks_lib.EstimatedSquares(2, 6, 0.0523416)),
            "with Ledare's rough estimate of the diffusion's resistance where a "
            "source's or a drain's contacts don't span its width, in 2 of its 6 "
            "transistors, adding at most 52 mΩ a terminal",
        )
        self.assertIn(
            ", in its transistor, adding",
            block.estimated_squares(marks_lib.EstimatedSquares(1, 1, 0.004)),
        )
        for ohms, words in (
            (0.0041234, "4.1 mΩ"),
            (0.0523416, "52 mΩ"),
            (0.58, "580 mΩ"),
            (0.9996, "1.0 Ω"),
            (7.24, "7.2 Ω"),
            (1234, "1.2 kΩ"),
            (0.00004, "40 µΩ"),
        ):
            with self.subTest(ohms=ohms):
                self.assertTrue(
                    block.estimated_squares(
                        marks_lib.EstimatedSquares(1, 2, ohms)
                    ).endswith(f"adding at most {words} a terminal")
                )

    def test_a_schematic_leaves_out_the_stress_where_the_models_have_it(
        self,
    ) -> None:
        """Before layout, a schematic's transistors leave the stress of the
        diffusion's length out on sky130A, whose models have it, and on
        gf180mcuD, whose models have it at 0, leave nothing out."""
        expected = {"gf180mcuD": [], "sky130A": [block.WITHOUT_STRESS]}
        for name, words in expected.items():
            pdk = pdk_testing.load(name)
            with self.subTest(pdk=name):
                self.assertEqual(pdk.descriptor.diffusion_stress, bool(words))
                self.assertEqual(_recorded(pdk, _schematic(pdk, True), False), words)
                self.assertEqual(_recorded(pdk, _schematic(pdk, False), False), [])

    def test_a_fingers_stress_by_ledares_estimate(self) -> None:
        """Of a block with transistors on a PDK whose estimate of a
        finger's stress the run loads: after layout, the estimate, from its
        basis, or what the block declines or scales of it; before layout,
        its want, but where the block declines it; of a block without
        transistors, none."""
        pdk = pdk_testing.load("gf180mcuD")
        schematic = _schematic(pdk, True)
        dut = _extracted(schematic, body=_finger(pdk))
        stressed = (_STRESS,)
        self.assertEqual(
            _recorded(pdk, dut, True, stressed),
            [
                "with Ledare's rough estimate of the diffusion's stress, from SKY130's coefficients"
            ],
        )
        self.assertEqual(
            _recorded(pdk, dut, True, stressed, frozenset({_STRESS.name})),
            ["without Ledare's roughly estimated diffusion's stress"],
        )
        self.assertEqual(
            _recorded(pdk, dut, True, stressed, overrides={_STRESS.name: 0.5}),
            [
                "with the block's own diffusion's stress, 0.5 times the coefficients, "
                "in place of Ledare's estimate"
            ],
        )
        self.assertEqual(
            _recorded(pdk, schematic, False, stressed),
            ["without Ledare's rough estimate of the diffusion's stress"],
        )
        self.assertEqual(
            _recorded(pdk, schematic, False, stressed, frozenset({_STRESS.name})), []
        )
        resistor = _schematic(pdk, False)
        self.assertEqual(_recorded(pdk, _extracted(resistor), True, stressed), [])
        self.assertEqual(_recorded(pdk, resistor, False, stressed), [])
        # An extracted netlist none of whose fingers is of the estimate's
        # classes takes nothing of it.
        pmos = _extracted(schematic, body=_finger(pdk, "pmos"))
        self.assertEqual(_recorded(pdk, pmos, True, stressed), [])

    def test_the_report_records_what_the_fingers_take(self) -> None:
        """After layout the report records each estimate of a finger's
        stress that the fingers take, with how many it shifts, and what the
        block declines or scales of it; one that the block declines or
        scales though no finger is of its classes too, with none, so that
        the spec test can refuse it; before layout, none."""
        pdk = pdk_testing.load("gf180mcuD")
        schematic = _schematic(pdk, True)
        dut = _extracted(
            schematic, body=_finger(pdk) + _finger(pdk).replace("X0", "X1")
        )
        stressed = (_STRESS,)

        def recorded(
            dut: Block | extracted.Extracted,
            is_extracted: bool = True,
            declined: frozenset[str] = frozenset(),
            overrides: dict[str, float] | None = None,
        ) -> list[tuple[str, int, bool, float]]:
            report = _report(pdk, dut, is_extracted, stressed, declined, overrides)
            return [
                (c.estimate, c.fingers, c.declined, c.own_scale)
                for c in report.stressed
            ]

        name = _STRESS.name
        self.assertEqual(recorded(dut), [(name, 2, False, 0.0)])
        self.assertEqual(
            recorded(dut, declined=frozenset({name})), [(name, 2, True, 0.0)]
        )
        self.assertEqual(recorded(dut, overrides={name: 0.5}), [(name, 2, False, 0.5)])
        (chosen,) = _report(pdk, dut, True, stressed).stressed
        self.assertEqual(
            (chosen.phrase, chosen.firmness, chosen.estimated, chosen.source),
            (
                "diffusion's stress",
                "Ledare's rough estimate",
                "Ledare's roughly estimated",
                "SKY130's coefficients",
            ),
        )
        self.assertEqual(chosen.missing, "the PDK's cards leave it out")
        pmos = _extracted(schematic, body=_finger(pdk, "pmos"))
        self.assertEqual(recorded(pmos), [])
        self.assertEqual(
            recorded(pmos, declined=frozenset({name})), [(name, 0, True, 0.0)]
        )
        self.assertEqual(
            _recorded(pdk, pmos, True, stressed, frozenset({name})),
            ["without Ledare's roughly estimated diffusion's stress"],
        )
        self.assertEqual(recorded(schematic, is_extracted=False), [])
        self.assertEqual(
            recorded(schematic, is_extracted=False, declined=frozenset({name})), []
        )

    def test_an_extraction_rests_on_the_blocks_own_fill(self) -> None:
        """An extracted netlist with fill rests on it, the PDK's generator's
        squares extracted floating; and where the PDK asks for no
        exclusion, on Ledare's reading of the areas that the block states.
        Without squares or stated areas, it rests on none of them, as before
        fill."""
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_testing.load(name)
            fill = pdk.descriptor.verification.fill.reading
            reading = pdk.descriptor.layout.stated_fill_exclusions_reading
            schematic = _schematic(pdk, False)
            with self.subTest(pdk=name):
                # The mark as the extraction writes it (the card writer's
                # `marks`, ledare/circuit/extraction_cards.rs,
                # which extracted_marks_rust_test.py holds to such lines).
                filled = _extracted(
                    schematic,
                    "* ledare: own fill 120 squares, 2 stated exclusions\n",
                )
                expected = [
                    f"with its own fill, 120 squares of {fill}, extracted as floating "
                    "metal and taken out exactly as the couplings that they add",
                ]
                if reading:
                    expected.append(f"its fill kept out of 2 stated areas by {reading}")
                self.assertEqual(_recorded(pdk, filled, True), expected)
                empty = _extracted(
                    schematic, "* ledare: own fill 0 squares, 0 stated exclusions\n"
                )
                self.assertEqual(_recorded(pdk, empty, True), [])
        self.assertTrue(
            pdk_testing.load("sky130A").descriptor.layout.stated_fill_exclusions_reading
        )
        self.assertFalse(
            pdk_testing.load(
                "gf180mcuD"
            ).descriptor.layout.stated_fill_exclusions_reading
        )

    def test_of_an_extractions_result_its_fields_and_cards(self) -> None:
        """Of a block of an extraction's typed result
        (`extracted.of_extraction`), the report records what the message's
        fields and cards say."""
        pdk = pdk_testing.load("gf180mcuD")
        schematic = _schematic(pdk, True)
        cell = pdk.device_class("core").descriptor.nmos.cell
        found = extraction_pb2.Extraction(
            gds_sha256="5c1e",
            subcircuit=schematic.name,
            ports=["a", "b"],
            text=extraction_pb2.Extraction.Text(
                pins=["a", "b"], widths=[2], ends=[".ends"], tail=[""]
            ),
        )
        found.estimated_squares.estimated = 2
        found.estimated_squares.transistors = 6
        found.estimated_squares.ohms = 0.0523416
        found.own_fill.squares = 120
        found.own_fill.stated_exclusions = 2
        found.cards.add(
            name="X0",
            device=extraction_pb2.Extraction.Device(
                cell=cell,
                nets=["a", "a", "b", "b"],
                parameters=[
                    extraction_pb2.Extraction.Parameter(name=name, value=value)
                    for name, value in (
                        ("w", "1e-06"),
                        ("l", "2.8e-07"),
                        ("sa", "4.4e-07"),
                        ("sb", "1e-06"),
                    )
                ],
            ),
        )
        lvs = lvs_report_pb2.LvsReport(
            cell=schematic.name,
            netlists_match=True,
            properties_match=True,
            result="Circuits match uniquely.",
            gds_sha256="5c1e",
        )
        made = extracted.of_extraction(schematic, found, lvs)

        def report(of: extracted.Extracted) -> spec_report_pb2.SpecReport:
            recorded = spec_report_pb2.SpecReport(
                pdk=pdk.name, netlist=spec_report_pb2.SpecReport.EXTRACTED
            )
            block.record_resting(of.block, pdk, recorded, (_STRESS,), extracted=of)
            block.record_stressed(of.block, pdk, recorded, (_STRESS,))
            return recorded

        # Its estimated squares, its own fill and its finger's stress.
        expected = report(made)
        self.assertEqual(len(expected.resting), 3)
        self.assertEqual([chosen.fingers for chosen in expected.stressed], [1])
        # Its words round the most that the estimate adds as the mark of it
        # was written, to six figures: 0.05250001 ohms, 0.0525 so, is
        # 52 mΩ, where its own two figures would be 53.
        found.estimated_squares.ohms = 0.05250001
        made = extracted.of_extraction(schematic, found, lvs)
        self.assertIn("adding at most 52 mΩ a terminal", report(made).resting[0])
        # Its fields and cards: of none, it rests on nothing.
        bare = extracted.diagnostic(made.block, "bare", lambda _: circuit_pb2.Cards())
        other = replace(
            made,
            block=bare,
            own_fill=marks_lib.OwnFill(0, 0),
            estimated_squares=None,
        )
        self.assertEqual(list(report(other).resting), [])


if __name__ == "__main__":
    unittest.main()
