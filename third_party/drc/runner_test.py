# SPDX-FileCopyrightText: Lumiary AB
# SPDX-FileCopyrightText: 2020 R. Timothy Edwards
# SPDX-License-Identifier: Apache-2.0
#
# Expected messages quote the SKY130 Magic DRC declarations from
# RTimothyEdwards/open_pdks@e7a6777d157a9d94c7ac757457b9e4309e9e9000.

"""Hand-drawn GDS fixtures through each PDK's real geometric decks."""

from __future__ import annotations

import datetime
import hashlib
import math
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk

from third_party.drc import decks_pb2, report_pb2, rules_pb2, runner
from third_party.drc.resources import Resources, load_configuration, locate

PDK = sys.argv.pop(1)
CHECK = sys.argv.pop(1)
CONFIG = sys.argv.pop(1)
OUTPUT_KINDS = sys.argv.pop(1)
PDK_ROOT = sys.argv.pop(1)
OWN = sys.argv.pop(1)


def _configuration() -> decks_pb2.Decks:
    return load_configuration(locate(CONFIG))


def _resources() -> Resources:
    return Resources.pinned(
        locate(PDK_ROOT).parent,
        package_root=locate(OWN).parent.parent,
        output_kinds=locate(OUTPUT_KINDS),
    )


def _check_config_args() -> list[str]:
    return [
        "--config",
        str(locate(CONFIG)),
        "--output-kinds",
        str(locate(OUTPUT_KINDS)),
        "--pdk-root",
        str(locate(PDK_ROOT).parent),
        "--package-root",
        str(locate(OWN).parent.parent),
    ]


def magic_drc_config() -> decks_pb2.Decks:
    """Keep exercising the supported runner after this PDK retires it."""
    deck = decks_pb2.Deck(id="magic_drc")
    deck.magic_drc.setup.magicrc = "sky130A/libs.tech/magic/sky130A.magicrc"
    deck.magic_drc.setup.tech = "sky130A/libs.tech/magic/sky130A.tech"
    deck.magic_drc.style = "drc(full)"
    deck.magic_drc.mask_hints.append("RPM")
    deck.magic_drc.euclidean = True
    return decks_pb2.Decks(pdk="sky130A", decks=[deck])


def magic_antenna_config() -> decks_pb2.Decks:
    """Exercise the runner protocol after the SKY130 configuration retires it."""
    deck = decks_pb2.Deck(id="magic_antenna")
    deck.magic_antenna.setup.magicrc = "sky130A/libs.tech/magic/sky130A.magicrc"
    deck.magic_antenna.setup.tech = "sky130A/libs.tech/magic/sky130A.tech"
    deck.magic_antenna.style = "ngspice()"
    return decks_pb2.Decks(pdk="sky130A", decks=[deck])


def metal_fixture(path: Path, width: float) -> None:
    library = gdstk.Library()
    cell = library.new_cell("metal")
    layer, datatype = (68, 20) if PDK == "sky130A" else (34, 0)
    cell.add(gdstk.rectangle((0, 0), (width, 2), layer=layer, datatype=datatype))
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def antenna_fixture(path: Path, length: float) -> None:
    """One NMOS and a gate contact connected to a short or long M1 wire."""
    library = gdstk.Library()
    cell = library.new_cell("gate")
    for layer, datatype, x0, y0, x1, y1 in (
        (65, 20, 0, 0, 1.5, 0.42),  # diffusion
        (93, 44, -0.125, -0.125, 1.625, 0.545),  # n implant
        (66, 20, 0.6, -0.5, 0.75, 0.92),  # gate poly
        (66, 20, 0.5, 0.55, 0.85, 1.1),  # contact head
        (66, 44, 0.59, 0.7, 0.76, 0.87),  # licon
        (67, 20, 0.5, 0.6, 0.85, 1.05),  # local interconnect
        (67, 44, 0.59, 0.7, 0.76, 0.87),  # mcon
        (68, 20, 0.5, 0.65, 0.5 + length, 0.95),
    ):
        cell.add(gdstk.rectangle((x0, y0), (x1, y1), layer=layer, datatype=datatype))
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


def variants_fixture(path: Path) -> None:
    """A child placed at R0 and, mirrored, at M90 at x = 20 um, as a block
    places a child at two orientations, with a too-narrow wire, a 0.1 um
    Metal1 on gf180mcuD, a 0.1 um met2 on sky130A, which the PDK's deck
    reports in a variant of the child where it splits cells: gf180mcu.drc
    by filtering edges by angle, sky130A_mr.drc by snapping wide metal, for
    which the top draws a 4 um met1. And the parent's wire 0.1 um from the
    child's legal wire at its R0 placement alone, which a deep run reports
    in the child's variant, and on gf180mcuD in the top too."""
    library = gdstk.Library()
    child = library.new_cell("CHILD")
    if PDK == "gf180mcuD":
        narrow, legal = (34, 0), (34, 0)
    else:
        narrow, legal = (69, 20), (69, 20)
    child.add(gdstk.rectangle((0, 0), (2, 0.5), layer=legal[0], datatype=legal[1]))
    child.add(gdstk.rectangle((0, 2), (2, 2.1), layer=narrow[0], datatype=narrow[1]))
    top = library.new_cell("TOP")
    top.add(gdstk.Reference(child, (0, 0)))
    top.add(gdstk.Reference(child, (20, 0), rotation=math.pi, x_reflection=True))
    top.add(gdstk.rectangle((0, 0.6), (2, 1.1), layer=legal[0], datatype=legal[1]))
    if PDK == "sky130A":
        top.add(gdstk.rectangle((40, 0), (44, 4), layer=68, datatype=20))
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))


class RunnerTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.resources = _resources()

    def test_clean_and_narrow_metal(self) -> None:
        config = _configuration()
        inventories: list[list[tuple[str, str]]] = []
        for label, width in (("clean", 2), ("narrow", 0.1)):
            gds = self.directory / (label + ".gds")
            metal_fixture(gds, width)
            report = runner.check(
                config, gds, "metal", self.directory / label, self.resources
            )
            self.assertEqual((report.cell, report.pdk), ("metal", PDK))
            self.assertEqual(
                report.gds_sha256, hashlib.sha256(gds.read_bytes()).hexdigest()
            )
            self.assertEqual(
                report_pb2.Report.FromString(report.SerializeToString()), report
            )
            self.assertEqual(len(report.decks), len(config.decks))
            self.assertEqual(report.violations, sum(d.violations for d in report.decks))
            self.assertEqual(
                report.guideline_findings,
                sum(d.guideline_findings for d in report.decks),
            )
            for deck, configured in zip(report.decks, config.decks, strict=True):
                with self.subTest(fixture=label, deck=configured.id):
                    self.assertEqual(deck.configuration, configured)
                    self.assertTrue(deck.rules)
                    self.assertTrue(any(not rule.violations for rule in deck.rules))
                    self.assertEqual(
                        deck.violations,
                        sum(
                            len(r.violations)
                            for r in deck.rules
                            if r.kind == rules_pb2.rule
                        ),
                    )
                    self.assertEqual(
                        deck.guideline_findings,
                        sum(
                            len(r.violations)
                            for r in deck.rules
                            if r.kind == rules_pb2.guideline
                        ),
                    )
                    if (
                        label == "clean"
                        or configured.id in ("magic_antenna", "own")
                        or configured.id == "guidelines"
                    ):
                        self.assertEqual(deck.violations, 0)
                    else:
                        self.assertGreater(deck.violations, 0)
                        for rule in deck.rules:
                            for violation in rule.violations:
                                self.assertTrue(violation.places)
                        if configured.id == "magic_drc":
                            rule = next(
                                r
                                for r in deck.rules
                                if r.description == "Metal1 width < 0.14um (met1.1)"
                            )
                            self.assertTrue(rule.violations)
                            self.assertTrue(
                                rule.violations[0].places[0].HasField("rect")
                            )
                            rect = rule.violations[0].places[0].rect
                            self.assertEqual(
                                (rect.x0, rect.y0, rect.x1, rect.y1),
                                (100, 0, 140, 2000),
                            )
                        else:
                            expected = "m1.1" if PDK == "sky130A" else "M1.1"
                            self.assertTrue(
                                any(
                                    r.name == expected and r.violations
                                    for r in deck.rules
                                )
                            )
            inventory = [
                (d.configuration.id + ":" + r.name, r.description)
                for d in report.decks
                for r in d.rules
            ]
            inventories.append(inventory)
        self.assertEqual(*inventories)

    def test_variants_of_a_deep_run(self) -> None:
        """A deep run of the PDK's deck reports the child's narrow wire in
        variants of the child, each place naming the child, its variant
        and the one placement that the report lists, and the parent's space
        to the child's wire in the child's variant, and on gf180mcuD in the
        top too, twice."""
        width, space = ("M1.1", "M1.2a") if PDK == "gf180mcuD" else ("m2.1", "m2.2")
        gds = self.directory / "variants.gds"
        variants_fixture(gds)
        deck = next(d for d in _configuration().decks if d.id == "klayout_drc")
        config = decks_pb2.Decks(pdk=PDK, decks=[deck])
        deep = runner.check(
            config, gds, "TOP", self.directory / "variants", self.resources
        )

        def places(report: report_pb2.Report, name: str) -> list[report_pb2.Place]:
            (rule,) = [r for r in report.decks[0].rules if r.name == name]
            return [v.places[0] for v in rule.violations]

        def placement(place: report_pb2.Place) -> tuple[float, bool, float, int, int]:
            first = place.first_placement
            return (
                first.angle_degrees,
                first.mirror,
                first.magnification,
                first.dx_nm,
                first.dy_nm,
            )

        narrow = places(deep, width)
        self.assertEqual(len(narrow), 2)
        self.assertEqual({p.cell for p in narrow}, {"CHILD"})
        self.assertEqual(
            sorted((p.variant, placement(p)) for p in narrow),
            [
                ("m90", (180.0, True, 1.0, 20000, 0)),
                ("r0", (0.0, False, 1.0, 0, 0)),
            ],
        )
        for place in narrow:
            # In the child's frame, at each variant.
            bounds = place.bounds_nm
            self.assertEqual(
                (bounds.x0, bounds.y0, bounds.x1, bounds.y1), (0, 2000, 2000, 2100)
            )
        parent = places(deep, space)
        if PDK == "gf180mcuD":
            # Twice: in the top, and in the variant of the child's
            # placement that the parent's wire is near.
            self.assertEqual(
                sorted((p.cell, p.variant) for p in parent),
                [("CHILD", "r0"), ("TOP", "")],
            )
            self.assertFalse(
                next(p for p in parent if p.cell == "TOP").HasField("first_placement")
            )
        else:
            # Once, but in the child's variant, though the parent's wire
            # makes it.
            self.assertEqual(
                [(p.cell, p.variant, placement(p)) for p in parent],
                [("CHILD", "r0", (0.0, False, 1.0, 0, 0))],
            )

    @unittest.skipUnless(PDK == "sky130A", "this fixture uses SKY130 layers")
    def test_antenna_without_conductors(self) -> None:
        config = magic_antenna_config()
        library = gdstk.Library()
        library.new_cell("implant").add(
            gdstk.rectangle((0, 0), (1, 1), layer=93, datatype=44)
        )
        gds = self.directory / "implant.gds"
        library.write_gds(str(gds))
        work = self.directory / "implant"
        report = runner.check(config, gds, "implant", work, self.resources)
        log = (work / "magic_antenna/magic.log").read_text()
        self.assertIn("There is nothing here to extract.", log)
        self.assertNotIn("antennacheck finished.", log)
        self.assertEqual(report.violations, 0)
        self.assertEqual(len(report.decks), 1)
        deck = report.decks[0]
        self.assertEqual(deck.configuration, config.decks[0])
        self.assertEqual(deck.violations, 0)
        self.assertEqual(len(deck.rules), 11)
        self.assertTrue(all(not rule.violations for rule in deck.rules))

    @unittest.skipUnless(PDK == "sky130A", "this fixture uses SKY130 layers")
    def test_short_and_long_gate_wire(self) -> None:
        config = magic_antenna_config()
        for label, length in (("short", 1), ("long", 300)):
            gds = self.directory / (label + ".gds")
            antenna_fixture(gds, length)
            report = runner.check(
                config, gds, "gate", self.directory / label, self.resources
            )
            expected = [
                f"Antenna violation detected at plane {plane}{suffix}"
                for plane in [
                    "locali",
                    "metal1",
                    "metal2",
                    "metal3",
                    "metal4",
                    "metal5",
                ]
                for suffix in (["", " contact"] if plane != "metal5" else [""])
            ]
            self.assertEqual(
                [r.description for r in report.decks[0].rules], sorted(expected)
            )
            if label == "short":
                self.assertEqual(report.violations, 0)
                continue
            self.assertGreater(report.violations, 0)
            rule = next(
                r
                for r in report.decks[0].rules
                if r.description == "Antenna violation detected at plane metal1"
            )
            self.assertTrue(rule.violations)
            for violation in rule.violations:
                self.assertGreater(violation.antenna.figure, 1)
                self.assertAlmostEqual(
                    violation.antenna.figure,
                    violation.antenna.ratio / violation.antenna.limit,
                )
                self.assertEqual(
                    [p.role for p in violation.places], ["gate", "antenna"]
                )
                self.assertEqual(violation.places[0].rect, violation.antenna.gate)

    def test_cli_report_and_bad_top(self) -> None:
        gds, output = self.directory / "fixture.gds", self.directory / "report.binpb"
        files = self.directory / "native"
        files.mkdir()
        (files / "obsolete.lyrdb").write_text("old output")
        metal_fixture(gds, 0.1)
        command = [
            str(locate(CHECK)),
            *_check_config_args(),
            "--gds",
            str(gds),
            "--report",
            str(output),
            "--files",
            str(files),
            "--top",
            "metal",
        ]
        result = subprocess.run(command, capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("rule violations,", result.stdout)
        self.assertIn("guideline findings", result.stdout)
        self.assertGreater(
            report_pb2.Report.FromString(output.read_bytes()).violations, 0
        )
        self.assertEqual(
            sorted(path.name for path in files.iterdir()),
            ["guidelines.lyrdb", "klayout_drc.lyrdb", "own.lyrdb"],
        )
        command[-1] = "wrong"
        result = subprocess.run(command, capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 2)
        self.assertFalse(output.exists())
        self.assertEqual(list(files.iterdir()), [])

    def test_guideline_totals_and_cli_are_separate(self) -> None:
        library = gdstk.Library()
        cell = library.new_cell("guide")
        if PDK == "gf180mcuD":
            for x in (0.0, 0.460):
                cell.add(gdstk.rectangle((x, 0), (x + 0.230, 2), layer=34, datatype=0))
            expected, title = "DFM.2_Metal1", "Metal routing width and spacing"
            guideline = "DFM.2"
        else:
            for layer, datatype in ((67, 20), (68, 20)):
                cell.add(
                    gdstk.rectangle(
                        (-0.2, -0.2), (1.2, 0.6), layer=layer, datatype=datatype
                    )
                )
            cell.add(gdstk.rectangle((0, 0), (0.17, 0.17), layer=67, datatype=44))
            expected, title = "x.18_mcon", "Redundant contacts and vias"
            guideline = "x.18"
        gds = self.directory / "guide.gds"
        library.write_gds(str(gds))
        deck = next(d for d in _configuration().decks if d.id == "guidelines")
        config = decks_pb2.Decks(pdk=PDK, decks=[deck])
        report = runner.check(
            config, gds, "guide", self.directory / "guide", self.resources
        )
        self.assertEqual(report.violations, 0)
        self.assertGreater(report.guideline_findings, 0)
        self.assertEqual(report.decks[0].violations, 0)
        self.assertEqual(
            report.guideline_findings,
            sum(len(r.violations) for r in report.decks[0].rules),
        )
        self.assertEqual(
            {r.name for r in report.decks[0].rules if r.violations}, {expected}
        )
        # The ledger's title and guideline ID of the output, which the
        # report carries.
        rule = next(r for r in report.decks[0].rules if r.name == expected)
        self.assertEqual((rule.title, rule.guideline), (title, guideline))
        output = self.directory / "guide.binpb"
        command = [
            str(locate(CHECK)),
            *_check_config_args(),
            "--gds",
            str(gds),
            "--top",
            "guide",
            "--report",
            str(output),
            "--decks",
            "guidelines",
        ]
        result = subprocess.run(command, capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(
            f"0 rule violations, {report.guideline_findings} guideline findings",
            result.stdout,
        )
        self.assertEqual(
            report_pb2.Report.FromString(output.read_bytes()).guideline_findings,
            report.guideline_findings,
        )

    @unittest.skipUnless(PDK == "sky130A", "this fixture uses SKY130 layers")
    def test_magic_message_expansions_against_the_tool(self) -> None:
        config = magic_drc_config()
        fixtures = [
            (
                "area",
                [(68, 20, 0, 0, 0.14, 0.14), (69, 20, 2, 0, 2.14, 0.14)],
                {
                    "Metal1 minimum area < 0.083um^2 (met1.6)",
                    "Metal2 minimum area < 0.0676um^2 (met2.6)",
                },
            ),
            (
                "butting",
                [
                    (65, 20, 0, 0, 0.6, 0.5),
                    (93, 44, 0, -0.125, 0.725, 0.625),
                    (65, 44, -0.4, 0.05, 0, 0.55),
                    (94, 20, -0.525, -0.075, 0, 0.675),
                ],
                {
                    "N-Diffusion to P-tap spacing < 0.125um across butted junction (psd.5a)",
                    "N-Diffusion to P-tap spacing < 0.125um across butted junction (psd.5b)",
                },
            ),
        ]
        for name, rectangles, expected in fixtures:
            library = gdstk.Library()
            cell = library.new_cell(name)
            for layer, datatype, x0, y0, x1, y1 in rectangles:
                cell.add(
                    gdstk.rectangle((x0, y0), (x1, y1), layer=layer, datatype=datatype)
                )
            gds = self.directory / (name + ".gds")
            library.write_gds(str(gds))
            work = self.directory / name
            report = runner.check(config, gds, name, work, self.resources)
            # The oracle is Magic's stdout, not the declaration parser.
            printed = {
                line.split(" ", 3)[3]
                for line in (work / "magic_drc/magic.log").read_text().splitlines()
                if line.startswith("DRC_PACKAGE RULE ")
            }
            self.assertTrue(expected <= printed)
            recorded = {r.description for r in report.decks[0].rules if r.violations}
            self.assertEqual(recorded, printed)

    @unittest.skipUnless(PDK == "sky130A", "this PDK has no Magic deck")
    def test_the_magicrc_must_load_the_catalogued_technology(self) -> None:
        config = magic_drc_config()
        # Another pinned PDK file exists, but is not the technology loaded
        # by the SKY130 magicrc. Check the identity before parsing it.
        config.decks[0].magic_drc.setup.tech = config.decks[0].magic_drc.setup.magicrc
        gds = self.directory / "fixture.gds"
        metal_fixture(gds, 2)
        with self.assertRaisesRegex(runner.ToolError, "loaded technology"):
            runner.check(
                config, gds, "metal", self.directory / "mismatch", self.resources
            )

    @unittest.skipUnless(PDK == "sky130A", "this PDK has no Magic deck")
    def test_unknown_magic_styles_fail(self) -> None:
        gds = self.directory / "fixture.gds"
        metal_fixture(gds, 2)
        for kind in ("magic_drc", "magic_antenna"):
            config = (
                magic_drc_config() if kind == "magic_drc" else magic_antenna_config()
            )
            if kind == "magic_drc":
                config.decks[0].magic_drc.style = "drc(unknown)"
            else:
                config.decks[0].magic_antenna.style = "unknown()"
            with self.assertRaisesRegex(runner.ToolError, "no .*style"):
                runner.check(
                    config, gds, "metal", self.directory / kind, self.resources
                )


if __name__ == "__main__":
    unittest.main()
