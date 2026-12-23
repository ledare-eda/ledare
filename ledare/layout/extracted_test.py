# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block of an extraction's typed result (`extracted.of_extraction`):
a module of its cards, of the schematic's ports, with what the block under
test reads of the message; refused where its layout isn't verified or the
message isn't of the schematic."""

from __future__ import annotations

import hashlib
import tempfile
import unittest
from pathlib import Path

from ledare import units
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import extracted, extracted_marks
from ledare.layout.extracted import ExtractedError, UnverifiedError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inp,
    out,
    port_group,
    supply,
)
from ledare.signoff import reports_pb2
from ledare.toolbox.ngspice.compile import netlister_testing


def _schematic(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(10))
    netlist.add("R1", resistor, a="a", b="y", body="vss")
    return netlist.build(
        "cell", [out("y"), inp("a"), supply("vdd", no_connect=True), ground("vss")]
    )


def _extraction(schematic: Block) -> extraction_pb2.Extraction:
    """The typed result of an extraction of `schematic`'s layout: Magic's
    comment line, its resistor and its capacitor, the capacitor with an end
    comment, and its pins in Magic's order."""
    found = extraction_pb2.Extraction(
        gds_sha256="5c1e",
        subcircuit=schematic.name,
        ports=["a", "y", "vss", "vdd"],
        text=extraction_pb2.Extraction.Text(
            pins=["a", "y", "vss", "vdd"],
            widths=[2, 2],
            ends=[".ends"],
            tail=[""],
        ),
    )
    found.own_fill.SetInParent()
    found.cards.add(comment="* extracted")
    found.cards.add(
        name="R0",
        resistor=extraction_pb2.Extraction.Parasitic(nets=["a", "y"], value="1000"),
    )
    found.cards.add(
        name="C0",
        capacitor=extraction_pb2.Extraction.Parasitic(nets=["y", "vss"], value="1f"),
        end_comment=" ; **FLOATING",
    )
    return found


class ExtractedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("sky130A")
        self.schematic = _schematic(self.pdk)
        self.extraction = _extraction(self.schematic)
        self.lvs = reports_pb2.LvsReport(
            cell=self.schematic.name,
            netlists_match=True,
            properties_match=True,
            result="Circuits match uniquely.",
            gds_sha256="5c1e",
        )

    def _block(self) -> Block:
        return extracted.of_extraction(self.schematic, self.extraction, self.lvs).block

    def test_retained_artifacts_bind_the_actual_gds_bytes(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            gds = directory / "layout.gds"
            extraction = directory / "extraction.binpb"
            gds.write_bytes(b"physical layout")
            digest = hashlib.sha256(gds.read_bytes()).hexdigest()
            self.lvs.gds_sha256 = digest
            self.extraction.gds_sha256 = digest
            extraction.write_bytes(self.extraction.SerializeToString())
            verified = extracted.from_files(self.schematic, extraction, gds, self.lvs)
            self.assertEqual(verified.block.name, self.schematic.name + "_extracted")
            self.assertEqual(verified.extraction, self.extraction)
            gds.write_bytes(b"another layout")
            with self.assertRaisesRegex(UnverifiedError, "GDS sha256"):
                extracted.from_files(self.schematic, extraction, gds, self.lvs)

    def test_ports_follow_the_schematic_order(self) -> None:
        made = extracted.of_extraction(self.schematic, self.extraction, self.lvs)
        block = made.block
        self.assertEqual(block.connections, ("y", "a", "vdd", "vss"))
        self.assertEqual(block.module.ports, self.schematic.module.ports)
        self.assertIs(block.schematic, self.schematic)
        self.assertIs(made.extraction, self.extraction)
        self.assertEqual(block.name, f"{self.schematic.name}_extracted")
        self.assertFalse(block.ideal)

    def test_a_card_of_no_element_is_refused(self) -> None:
        """A card of no element, which the extraction writes none of, is
        refused, rather than left out of the module's cards, as the Rust
        reader refuses it (ledare/circuit/cards.rs's `of_extraction`)."""
        extraction = extraction_pb2.Extraction()
        extraction.cards.add(name="X0")
        with self.assertRaisesRegex(ValueError, "^card 'X0': has no element$"):
            extracted.cards_of(extraction)

    def test_its_module_is_the_extractions_cards(self) -> None:
        """Each card in its order, with its name, element, nets and value,
        without Magic's comment lines and end comments, which no reader
        reads."""
        cards = self._block().module.cards
        self.assertEqual(cards, extracted.cards_of(self.extraction))
        self.assertEqual(
            cards,
            circuit_pb2.Cards(
                cards=[
                    circuit_pb2.Cards.Card(
                        name="R0",
                        resistor=circuit_pb2.Cards.Ideal(nets=["a", "y"], value="1000"),
                    ),
                    circuit_pb2.Cards.Card(
                        name="C0",
                        capacitor=circuit_pb2.Cards.Ideal(
                            nets=["y", "vss"], value="1f"
                        ),
                    ),
                ]
            ),
        )

    def test_benches_instantiate_the_extracted_subcircuit(self) -> None:
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("DUT", self._block(), a="in", y="out", vdd="vdd", vss="gnd")
        bench.add("V1", parts.vsource(1.0), p="vdd", n="gnd")
        bench.add("V2", parts.vsource(0.5), p="in", n="gnd")
        text = netlister_testing.circuit(
            bench.build("bench", [ground("gnd")]).package, None
        )
        name = f"{self.schematic.name}_extracted"
        self.assertIn(f"XDUT out in vdd 0 {name}\n", text)
        # The netlister writes the .subckt card of the module's ports, in
        # their order, on one line.
        self.assertIn(f".subckt {name} y a vdd vss\n", text)
        lines = text.splitlines()
        instance = next(line.split() for line in lines if line.startswith("XDUT "))
        pins = lines[lines.index(f".subckt {name} y a vdd vss")].split()[2:]
        nets = dict(zip(pins, instance[1:-1], strict=True))
        resistor = next(line.split() for line in lines if line.startswith("R0 "))
        capacitor = next(line.split() for line in lines if line.startswith("C0 "))
        self.assertEqual([nets[pin] for pin in resistor[1:3]], ["in", "out"])
        self.assertEqual([nets[pin] for pin in capacitor[1:3]], ["out", "0"])

    def test_schematic_and_extracted_in_one_netlist(self) -> None:
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        for name, dut in (("S", self.schematic), ("L", self._block())):
            bench.add(name, dut, a=f"a{name}", y=f"y{name}", vdd="vdd", vss="gnd")
        package = bench.build("bench", [ground("gnd")]).package
        text = netlister_testing.circuit(package, self.pdk)
        self.assertEqual(text.count(f".subckt {self.schematic.name} "), 1)
        self.assertEqual(text.count(f".subckt {self.schematic.name}_extracted "), 1)

    def test_a_diagnostic_is_a_renamed_copy_of_its_cards(self) -> None:
        """The copy that a transform makes of the block's cards, named apart
        from it, of its ports and its schematic; refused of a block of no
        cards and of a label that isn't an identifier."""
        block = self._block()
        unchanged = extracted.diagnostic(block, "unchanged", lambda cards: cards)
        self.assertEqual(unchanged.name, f"{block.name}_diagnostic_unchanged")
        self.assertEqual(unchanged.connections, self.schematic.connections)
        self.assertIs(unchanged.schematic, self.schematic)
        self.assertEqual(unchanged.module.cards, block.module.cards)

        def without_capacitors(cards: circuit_pb2.Cards) -> circuit_pb2.Cards:
            kept = [card for card in cards.cards if not card.HasField("capacitor")]
            return circuit_pb2.Cards(cards=kept)

        resistive = extracted.diagnostic(block, "resistive", without_capacitors)
        self.assertEqual([card.name for card in resistive.module.cards.cards], ["R0"])
        # The block's own cards are as they were.
        self.assertEqual(len(block.module.cards.cards), 2)
        with self.assertRaisesRegex(ValueError, "needs a block of cards"):
            extracted.diagnostic(self.schematic, "schematic", lambda cards: cards)
        with self.assertRaisesRegex(ValueError, "must be an identifier"):
            extracted.diagnostic(block, "not one", lambda cards: cards)

    def test_pins_must_be_the_schematic_ports(self) -> None:
        self.extraction.ports.append("VSUBS")
        with self.assertRaisesRegex(ExtractedError, "has pins a y vss vdd VSUBS"):
            self._block()

    def test_subcircuit_must_be_the_schematic_module(self) -> None:
        self.extraction.subcircuit = "other"
        with self.assertRaisesRegex(ExtractedError, "is other, not"):
            self._block()

    def test_layout_must_pass_lvs(self) -> None:
        for field in ("netlists_match", "properties_match"):
            lvs = reports_pb2.LvsReport()
            lvs.CopyFrom(self.lvs)
            setattr(lvs, field, False)
            lvs.result = "Netlists do not match."
            with self.assertRaisesRegex(
                UnverifiedError, "doesn't pass LVS \\(Netlists do not match.\\)"
            ) as raised:
                extracted.of_extraction(self.schematic, self.extraction, lvs)
            self.assertIs(raised.exception.lvs, lvs)

    def test_a_layout_that_the_extraction_warns_of_is_refused_by_its_warning(
        self,
    ) -> None:
        """netgen's result can say the netlists match where the extraction's
        warnings fail the layout: the refusal names the first warning."""
        lvs = reports_pb2.LvsReport()
        lvs.CopyFrom(self.lvs)
        lvs.netlists_match = False
        lvs.result = "Circuits match uniquely."
        lvs.warnings.add(text="device missing 1 terminal")
        lvs.warnings.add(text="device missing 1 terminal")
        with self.assertRaisesRegex(
            UnverifiedError,
            "doesn't pass LVS \\(Magic's extraction warns: device missing 1 "
            "terminal \\(and 1 more\\)\\)",
        ):
            extracted.of_extraction(self.schematic, self.extraction, lvs)

    def test_nets_must_have_the_schematic_names(self) -> None:
        """An extraction whose nets couldn't be named says why (see
        `extraction_check.extract_parasitics`), after LVS: a layout that doesn't
        pass LVS is reported as that."""
        self.extraction.naming_problem = "two nets are labelled y\nand more\n"
        with self.assertRaisesRegex(
            ExtractedError,
            "doesn't name its nets .*: two nets are labelled y\nand more$",
        ):
            self._block()
        self.lvs.netlists_match = False
        with self.assertRaisesRegex(UnverifiedError, "doesn't pass LVS"):
            self._block()

    def test_lvs_must_be_of_the_schematic(self) -> None:
        self.lvs.cell = "other"
        with self.assertRaisesRegex(UnverifiedError, "LVS report is of other"):
            self._block()

    def test_lvs_must_be_of_the_same_gds(self) -> None:
        self.lvs.gds_sha256 = "9a0b"
        with self.assertRaisesRegex(UnverifiedError, "another GDS"):
            self._block()

    def test_extraction_must_say_which_gds(self) -> None:
        self.extraction.gds_sha256 = ""
        with self.assertRaisesRegex(UnverifiedError, "doesn't say which GDS"):
            self._block()

    def test_what_the_block_under_test_reads_is_its_fields(self) -> None:
        """The points of its devices, the sizes of its passives, Ledare's
        estimate of its transistors' squares, to six figures, as the mark of
        it was written, and its own fill (`extracted.Extracted`)."""
        self.extraction.points.add(device="R0", x_nm=-120, y_nm=3400)
        self.extraction.points.add(device="C0", x_nm=5, y_nm=0)
        self.extraction.estimated_squares.estimated = 1
        self.extraction.estimated_squares.transistors = 3
        self.extraction.own_fill.squares = 4
        self.extraction.own_fill.stated_exclusions = 2
        # 0.05250001 to six figures is 0.0525, whose two figures are 0.052
        # where its own are 0.053.
        for ohms, rounded in ((52.25, 52.25), (0.05250001, 0.0525)):
            with self.subTest(ohms=ohms):
                self.extraction.estimated_squares.ohms = ohms
                made = extracted.of_extraction(
                    self.schematic, self.extraction, self.lvs
                )
                self.assertEqual(made.points, {"R0": (-120, 3400), "C0": (5, 0)})
                self.assertEqual(
                    made.estimated_squares,
                    extracted_marks.EstimatedSquares(1, 3, rounded),
                )
                self.assertEqual(made.own_fill, extracted_marks.OwnFill(4, 2))
        self.extraction.ClearField("estimated_squares")
        made = extracted.of_extraction(self.schematic, self.extraction, self.lvs)
        self.assertIsNone(made.estimated_squares)

    def test_port_groups_survive_extraction(self) -> None:
        netlist = Netlist()
        resistor = self.pdk.resistor_class("poly_high").resistor(l=units.um(10))
        netlist.add("R1", resistor, a="a", b="y", body="vss")
        grouped_block = netlist.build(
            "cell",
            [
                port_group("io", [out("y"), inp("a")]),
                supply("vdd", no_connect=True),
                ground("vss"),
            ],
        )
        self.extraction.subcircuit = grouped_block.name
        self.lvs.cell = grouped_block.name
        made = extracted.of_extraction(grouped_block, self.extraction, self.lvs)
        self.assertEqual(
            [(p.name, p.group) for p in made.block.module.ports],
            [("y", "io"), ("a", "io"), ("vdd", ""), ("vss", "")],
        )
        self.assertEqual(
            [p.name for p in made.block.port_group("io")],
            ["y", "a"],
        )


if __name__ == "__main__":
    unittest.main()
