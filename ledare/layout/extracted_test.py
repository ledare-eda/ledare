# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import hashlib
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

from ledare import units
from ledare.circuit import _extraction_cards, circuit_pb2, extraction_pb2
from ledare.layout import extracted, extracted_marks
from ledare.layout.extracted import ExtractedError, UnverifiedError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ledare.signoff import reports_pb2
from ledare.toolbox.ngspice.compile import netlister_testing


def _schematic(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(10))
    netlist.add("R1", resistor, a="a", b="y", body="vss")
    return netlist.build(
        "cell", [out("y"), inp("a"), supply("vdd", no_connect=True), ground("vss")]
    )


class ExtractedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("sky130A")
        self.schematic = _schematic(self.pdk)
        self.spice = f"""\
* ledare: extracted from the GDS with sha256 5c1e
* extracted
.subckt {self.schematic.name} a y
+ vss vdd
R0 a y 1000
C0 y vss 1f
.ends
"""
        self.lvs = reports_pb2.LvsReport(
            cell=self.schematic.name,
            netlists_match=True,
            properties_match=True,
            result="Circuits match uniquely.",
            gds_sha256="5c1e",
        )

    def test_retained_artifacts_bind_the_actual_gds_bytes(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            gds = directory / "layout.gds"
            spice = directory / "extracted.spice"
            gds.write_bytes(b"physical layout")
            digest = hashlib.sha256(gds.read_bytes()).hexdigest()
            self.lvs.gds_sha256 = digest
            spice.write_text(self.spice.replace("5c1e", digest))
            verified = extracted.from_files(
                self.schematic, spice, gds, self.lvs, self.pdk
            )
            self.assertEqual(verified.name, self.schematic.name + "_extracted")
            gds.write_bytes(b"another layout")
            with self.assertRaisesRegex(UnverifiedError, "GDS sha256"):
                extracted.from_files(self.schematic, spice, gds, self.lvs, self.pdk)

    def test_ports_follow_the_schematic_order(self) -> None:
        block = extracted.block(self.schematic, self.spice, self.lvs, self.pdk)
        self.assertEqual(block.pins, ("y", "a", "vdd", "vss"))
        self.assertEqual(block.module.ports, self.schematic.module.ports)
        self.assertIs(block.schematic, self.schematic)
        self.assertEqual(
            extracted_marks.extracted_from(block.module.external_spice.spice), "5c1e"
        )
        self.assertEqual(block.name, f"{self.schematic.name}_extracted")
        self.assertFalse(block.ideal)

    def test_benches_instantiate_the_extracted_subcircuit(self) -> None:
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add(
            "DUT",
            extracted.block(self.schematic, self.spice, self.lvs, self.pdk),
            a="in",
            y="out",
            vdd="vdd",
            vss="gnd",
        )
        bench.add("V1", parts.vsource(1.0), p="vdd", n="gnd")
        bench.add("V2", parts.vsource(0.5), p="in", n="gnd")
        text = netlister_testing.circuit(
            bench.build("bench", [ground("gnd")]).package, None
        )
        name = f"{self.schematic.name}_extracted"
        self.assertIn(f"XDUT out in vdd 0 {name}\n", text)
        # The netlister writes the .subckt card on one line.
        self.assertIn(f".subckt {name} y a vdd vss\n", text)
        # Resolve the actual positional call against the emitted interface:
        # checking module.ports alone misses a header left in Magic's order.
        lines = text.splitlines()
        instance = next(line.split() for line in lines if line.startswith("XDUT "))
        pins = lines[lines.index(f".subckt {name} y a vdd vss")].split()[2:]
        nets = dict(zip(pins, instance[1:-1], strict=True))
        resistor = next(line.split() for line in lines if line.startswith("R0 "))
        capacitor = next(line.split() for line in lines if line.startswith("C0 "))
        self.assertEqual([nets[pin] for pin in resistor[1:3]], ["in", "out"])
        self.assertEqual([nets[pin] for pin in capacitor[1:3]], ["out", "0"])

    def test_a_header_outside_the_grammar_is_refused(self) -> None:
        """The .subckt card of the grammar of what the netlister writes
        (ledare/circuit/external_spice.py): `.subckt` in lower case, its
        pins, continued by `+` lines right after it, and no parameters."""
        for header in (
            ".SUBCKT {name} a y vss vdd\n",
            ".subckt {name} a\n  + y vss vdd\n",
            ".subckt {name} a y vss vdd PARAMS: gain=2\n",
            ".subckt {name} a y vss vdd gain=2\n",
        ):
            with self.subTest(header=header):
                spice = self.spice.replace(
                    f".subckt {self.schematic.name} a y\n+ vss vdd\n",
                    header.format(name=self.schematic.name),
                )
                with self.assertRaises(extracted.ExtractedError):
                    extracted.block(self.schematic, spice, self.lvs, self.pdk)

    def test_a_continued_header_is_reordered(self) -> None:
        """The pins in the schematic's order, the continuation and the rest
        of the text as they were, which the netlister writes on one line."""
        block = extracted.block(self.schematic, self.spice, self.lvs, self.pdk)
        self.assertIn(
            f".subckt {block.name} y a\n+ vdd vss\n", block.module.external_spice.spice
        )
        diagnostic = extracted.diagnostic(
            block, "unchanged", lambda spice: spice, self.pdk
        )
        self.assertEqual(diagnostic.pins, self.schematic.pins)
        self.assertIsNone(
            extracted_marks.extracted_from(diagnostic.module.external_spice.spice)
        )

    def test_diagnostic_rejects_a_changed_pin_order(self) -> None:
        block = extracted.block(self.schematic, self.spice, self.lvs, self.pdk)
        with self.assertRaisesRegex(
            ExtractedError, "preserve the original subcircuit pins"
        ):
            extracted.diagnostic(
                block,
                "swapped",
                lambda spice: replace(spice, pins=("a", "y", *spice.pins[2:])),
                self.pdk,
            )

    def test_schematic_and_extracted_in_one_netlist(self) -> None:
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        for name, dut in (
            ("S", self.schematic),
            ("L", extracted.block(self.schematic, self.spice, self.lvs, self.pdk)),
        ):
            bench.add(name, dut, a=f"a{name}", y=f"y{name}", vdd="vdd", vss="gnd")
        package = bench.build("bench", [ground("gnd")]).package
        text = netlister_testing.circuit(package, self.pdk.descriptor)
        self.assertEqual(text.count(f".subckt {self.schematic.name} "), 1)
        self.assertEqual(text.count(f".subckt {self.schematic.name}_extracted "), 1)
        # Without the renaming, the netlist would define the subcircuit twice.
        for module in package.modules:
            if module.WhichOneof("body") == "external_spice":
                module.external_spice.subckt = self.schematic.name
        with self.assertRaisesRegex(ValueError, "are both subcircuit"):
            netlister_testing.circuit(package, self.pdk.descriptor)

    def test_ends_is_renamed(self) -> None:
        spice = self.spice.replace(".ends\n", f".ends {self.schematic.name}\n")
        block = extracted.block(self.schematic, spice, self.lvs, self.pdk)
        self.assertIn(f".ends {block.name}\n", block.module.external_spice.spice)

    def test_pins_must_be_the_schematic_ports(self) -> None:
        spice = self.spice.replace("+ vss vdd", "+ vss vdd VSUBS")
        with self.assertRaisesRegex(ExtractedError, "has pins a y vss vdd VSUBS"):
            extracted.block(self.schematic, spice, self.lvs, self.pdk)

    def test_subcircuit_must_be_the_schematic_module(self) -> None:
        spice = self.spice.replace(self.schematic.name, "other")
        with self.assertRaisesRegex(ExtractedError, "is other, not"):
            extracted.block(self.schematic, spice, self.lvs, self.pdk)

    def test_one_subcircuit(self) -> None:
        with self.assertRaisesRegex(ExtractedError, "follows the subcircuit's .ends"):
            extracted.block(self.schematic, self.spice + self.spice, self.lvs, self.pdk)

    def test_layout_must_pass_lvs(self) -> None:
        for field in ("netlists_match", "properties_match"):
            lvs = reports_pb2.LvsReport()
            lvs.CopyFrom(self.lvs)
            setattr(lvs, field, False)
            lvs.result = "Netlists do not match."
            with self.assertRaisesRegex(
                UnverifiedError, "doesn't pass LVS \\(Netlists do not match.\\)"
            ) as raised:
                extracted.block(self.schematic, self.spice, lvs, self.pdk)
            self.assertIs(raised.exception.lvs, lvs)

    def test_nets_must_have_the_schematic_names(self) -> None:
        """A netlist whose nets couldn't be named says why (see
        `extraction_check.extract_parasitics`), after LVS: a layout that doesn't
        pass LVS is reported as that."""
        spice = self.spice.replace(
            "* extracted\n",
            "* ledare: not named as the schematic: two nets are labelled y\n"
            "* ledare: not named as the schematic: and more\n",
        )
        with self.assertRaisesRegex(
            ExtractedError,
            "doesn't name its nets .*: two nets are labelled y\nand more",
        ):
            extracted.block(self.schematic, spice, self.lvs, self.pdk)
        self.lvs.netlists_match = False
        with self.assertRaisesRegex(UnverifiedError, "doesn't pass LVS"):
            extracted.block(self.schematic, spice, self.lvs, self.pdk)

    def test_lvs_must_be_of_the_schematic(self) -> None:
        self.lvs.cell = "other"
        with self.assertRaisesRegex(UnverifiedError, "LVS report is of other"):
            extracted.block(self.schematic, self.spice, self.lvs, self.pdk)

    def test_lvs_must_be_of_the_same_gds(self) -> None:
        self.lvs.gds_sha256 = "9a0b"
        with self.assertRaisesRegex(UnverifiedError, "another GDS"):
            extracted.block(self.schematic, self.spice, self.lvs, self.pdk)

    def test_netlist_must_say_which_gds(self) -> None:
        spice = self.spice.split("\n", 1)[1]
        with self.assertRaisesRegex(UnverifiedError, "doesn't say which GDS"):
            extracted.block(self.schematic, spice, self.lvs, self.pdk)


def _extraction(schematic: Block) -> extraction_pb2.Extraction:
    """The typed result of an extraction of `schematic`'s layout, of
    `ExtractedTest`'s netlist: its resistor and capacitor, Magic's comment
    line and its `.subckt` card of two lines, in Magic's order."""
    found = extraction_pb2.Extraction(
        gds_sha256="5c1e",
        subcircuit=schematic.name,
        ports=["y", "a", "vdd", "vss"],
        text=extraction_pb2.Extraction.Text(
            head=["* extracted"],
            pins=["a", "y", "vss", "vdd"],
            widths=[2, 2],
            ends=[".ends"],
            tail=[""],
        ),
    )
    found.own_fill.SetInParent()
    found.cards.add(
        name="R0",
        resistor=extraction_pb2.Extraction.Parasitic(nets=["a", "y"], value="1000"),
    )
    found.cards.add(
        name="C0",
        capacitor=extraction_pb2.Extraction.Parasitic(nets=["y", "vss"], value="1f"),
    )
    return found


class OfExtractionTest(unittest.TestCase):
    """A block of an extraction's typed result (`extracted.of_extraction`)
    is the block of the SPICE text that the extraction writes of it, and is
    refused alike."""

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

    def test_its_block_is_its_texts(self) -> None:
        text = _extraction_cards.text(self.extraction.SerializeToString())
        self.assertTrue(text.startswith(extracted_marks.EXTRACTED_FROM + "5c1e\n"))
        made = extracted.of_extraction(
            self.schematic, self.extraction, self.lvs, self.pdk
        )
        self.assertEqual(
            made.block.package,
            extracted.block(self.schematic, text, self.lvs, self.pdk).package,
        )
        self.assertEqual(made.block.pins, ("y", "a", "vdd", "vss"))
        self.assertIs(made.block.schematic, self.schematic)
        self.assertIs(made.extraction, self.extraction)

    def test_what_the_block_under_test_reads_is_its_texts(self) -> None:
        """The cards and fields that the block under test reads of the
        message (`extracted.Extracted`) are what it read of the module's
        text: the cards that the grammar parses of it, and its marks."""
        self.extraction.points.add(device="R0", x_nm=-120, y_nm=3400)
        self.extraction.points.add(device="C0", x_nm=5, y_nm=0)
        self.extraction.estimated_squares.estimated = 1
        self.extraction.estimated_squares.transistors = 3
        self.extraction.own_fill.squares = 4
        self.extraction.own_fill.stated_exclusions = 2
        # The text's mark writes the most that the estimate adds to six
        # figures, which 0.05250001 rounds to 0.0525, whose two figures
        # are 0.052 where its own are 0.053.
        for ohms, tail in (
            (52.25, [""]),
            (52.25, []),
            (52.25, ["* after", ""]),
            (52.25, ["* after"]),
            (0.05250001, [""]),
        ):
            with self.subTest(ohms=ohms, tail=tail):
                self.extraction.estimated_squares.ohms = ohms
                self.extraction.text.tail[:] = tail
                made = extracted.of_extraction(
                    self.schematic, self.extraction, self.lvs, self.pdk
                )
                text = made.block.module.external_spice.spice
                self.assertTrue(text.endswith("\n"))
                self.assertEqual(made.cards, extracted.parsed(made.block, self.pdk))
                self.assertEqual(made.points, extracted_marks.device_points(text))
                self.assertEqual(
                    made.estimated_squares, extracted_marks.estimated_squares(text)
                )
                self.assertEqual(made.own_fill, extracted_marks.own_fill(text))
        self.extraction.ClearField("estimated_squares")
        made = extracted.of_extraction(
            self.schematic, self.extraction, self.lvs, self.pdk
        )
        self.assertIsNone(made.estimated_squares)
        self.assertIsNone(
            extracted_marks.estimated_squares(made.block.module.external_spice.spice)
        )

    def test_its_marks_are_its_fields(self) -> None:
        self.lvs.gds_sha256 = "9a0b"
        with self.assertRaisesRegex(UnverifiedError, "another GDS"):
            extracted.of_extraction(self.schematic, self.extraction, self.lvs, self.pdk)
        self.lvs.gds_sha256 = "5c1e"
        self.extraction.naming_problem = "two nets are labelled y\nand more\n"
        with self.assertRaisesRegex(
            ExtractedError,
            "doesn't name its nets .*: two nets are labelled y\nand more$",
        ):
            extracted.of_extraction(self.schematic, self.extraction, self.lvs, self.pdk)
        self.extraction.gds_sha256 = ""
        with self.assertRaisesRegex(UnverifiedError, "doesn't say which GDS"):
            extracted.of_extraction(self.schematic, self.extraction, self.lvs, self.pdk)

    def test_cards_outside_the_grammar_are_refused(self) -> None:
        self.extraction.cards[1].capacitor.value = "1k"
        with self.assertRaisesRegex(ExtractedError, "line 7 has a value"):
            extracted.of_extraction(self.schematic, self.extraction, self.lvs, self.pdk)
        self.extraction.ClearField("text")
        with self.assertRaisesRegex(ExtractedError, "no text's frame"):
            extracted.of_extraction(self.schematic, self.extraction, self.lvs, self.pdk)


if __name__ == "__main__":
    unittest.main()
