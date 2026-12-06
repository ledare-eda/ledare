# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off checks measured by the action's program run as a
process (measuring.py) and the run of a program on files (programs.py): an
error that the program raises as its Python class, with its words, a
KeyError's key, a class that takes other arguments, a class that names no
exception, and a command line that it doesn't read; the files that it reads written to the test's temporary
directory and removed; and answers given both filled and not refused."""

from __future__ import annotations

import dataclasses
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, CellError
from ledare.layout.fingers import FingerError
from ledare.layout.geometry import Rect
from ledare.layout.rows.taps import taps
from ledare.layout.tech import Tech, TechError
from ledare.pdk import estimates_pb2, pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.check_estimates import FillError
from ledare.runfiles import own_path
from ledare.signoff import hazard_fixtures, programs
from ledare.toolbox.signoff.program import measuring

GF180 = pdk_testing.load("gf180mcuD")


class RaisedTest(unittest.TestCase):
    def test_an_error_is_its_class_with_its_words(self) -> None:
        error = programs.raised("ValueError: the cells are of a, the circuit of b")
        self.assertIs(type(error), ValueError)
        self.assertEqual(str(error), "the cells are of a, the circuit of b")
        error = programs.raised("ledare.layout.tech.TechError: no rule\nof two lines")
        self.assertIs(type(error), TechError)
        self.assertEqual(str(error), "no rule\nof two lines")

    def test_a_key_error_s_key_is_its_repr_s(self) -> None:
        """A KeyError's words are its key's `repr`: the key made again of a
        literal, a str or a tuple, else of the words themselves."""
        for words, key in (("'M1'", "M1"), ("('X1', 'M1')", ("X1", "M1"))):
            with self.subTest(words):
                error = programs.raised(f"KeyError: {words}")
                self.assertIs(type(error), KeyError)
                self.assertEqual(error.args, (key,))
                self.assertEqual(str(error), words)
        words = "Rect(x0=1, y0=2, x1=3, y1=4)"
        self.assertEqual(str(programs.raised(f"KeyError: {words}")), words)

    def test_what_names_no_exception_is_a_program_error(self) -> None:
        for written in ("no colon", "NoSuchError: words", "str: no exception's"):
            with self.subTest(written):
                found = programs.raised(written)
                self.assertIs(type(found), programs.ProgramError)
                self.assertEqual(str(found), written)

    def test_a_class_of_other_arguments_holds_the_words(self) -> None:
        error = programs.raised("ledare.layout.fingers.FingerError: top: its fingers")
        self.assertIsInstance(error, FingerError)
        self.assertEqual(str(error), "top: its fingers")


class MeasuringTest(unittest.TestCase):
    def test_an_error_crosses_as_main_py_raised_it(self) -> None:
        """A circuit of another top than the cells': the ValueError that
        main.py raised, in its words."""
        fixture = hazard_fixtures.FIXTURES["tap_distance"](GF180)
        other = circuit_pb2.Package()
        other.CopyFrom(fixture.circuit)
        other.top = "another"
        library = fixture.cell.library(GF180.name)
        with self.assertRaises(ValueError) as raised:
            measuring.measure(library, other, GF180)
        self.assertEqual(
            str(raised.exception),
            f"the cells are of {library.top}, the circuit of another",
        )

    def test_the_cells_are_refused_before_the_answers_fill(self) -> None:
        """Bad cells and bad answers both: the cells' refusal, as main.py
        compared the tops and read the cells before it filled the answers;
        the fill's error where the cells are good."""
        fixture = hazard_fixtures.FIXTURES["tap_distance"](GF180)
        library = fixture.cell.library(GF180.name)
        other = circuit_pb2.Package()
        other.CopyFrom(fixture.circuit)
        other.top = "another"
        empty = cell_pb2.Library(top=library.top, pdk=GF180.name)
        unfilled = [estimates_pb2.PdkEstimate(name="nothing")]
        filled = measuring.checked_answers(GF180)
        for label, call, kind, words in (
            (
                "another top, no estimate",
                lambda: measuring.measure(library, other, GF180, estimated=unfilled),
                ValueError,
                f"the cells are of {library.top}, the circuit of another",
            ),
            (
                "another top, filled twice",
                lambda: measuring.measure(
                    library, other, GF180, answers=filled.answers, filled=filled
                ),
                ValueError,
                f"the cells are of {library.top}, the circuit of another",
            ),
            (
                "no cell, no estimate",
                lambda: measuring.measure(
                    empty, fixture.circuit, GF180, estimated=unfilled
                ),
                CellError,
                f"the library has no cell {library.top}",
            ),
            (
                "no cell, filled twice",
                lambda: measuring.measure(
                    empty, fixture.circuit, GF180, answers=filled.answers, filled=filled
                ),
                CellError,
                f"the library has no cell {library.top}",
            ),
            (
                "good cells, no estimate",
                lambda: measuring.measure(
                    library, fixture.circuit, GF180, estimated=unfilled
                ),
                FillError,
                "nothing is no estimate of a check's figures",
            ),
        ):
            with self.subTest(label):
                with self.assertRaises(Exception) as raised:
                    call()
                self.assertIs(type(raised.exception), kind)
                self.assertEqual(str(raised.exception), words)

    def test_a_fill_s_record_is_made_where_main_py_made_it(self) -> None:
        """An estimate of no firmness fills, and its record isn't made, as
        main.py made a fill's record only of a check that ran, last: of the
        high-voltage wells, which the program never records, a report; of
        the speed-critical fanout, which runs, its KeyError after the checks; and
        with the models' bins a directory, their IsADirectoryError, which
        the checks meet first."""
        parent = hazard_fixtures.repaired_antenna(GF180, in_child=True)
        library = parent.cell.library(GF180.name)

        def unrecorded(
            hazard: str,
        ) -> tuple[signoff_pb2.HazardAnswers, estimates_pb2.PdkEstimate]:
            answer = signoff_pb2.HazardAnswers()
            answer.CopyFrom(signoff_lib.answers(GF180))
            getattr(answer, hazard).unchecked.reason = "no figure"
            estimate = estimates_pb2.PdkEstimate(name="of_no_firmness")
            getattr(estimate.signoff, hazard).limits.SetInParent()
            return answer, estimate

        answer, estimate = unrecorded("high_voltage_wells")
        found = measuring.measure(
            library, parent.circuit, GF180, answers=answer, estimated=[estimate]
        )
        self.assertNotIn("high_voltage_wells", [e.hazard for e in found.estimated])
        coverage, estimate_coverage = unrecorded("speed_critical_fanout")
        with self.assertRaises(KeyError) as raised:
            measuring.measure(
                library,
                parent.circuit,
                GF180,
                answers=coverage,
                estimated=[estimate_coverage],
            )
        self.assertEqual(raised.exception.args, (0,))
        with tempfile.TemporaryDirectory(dir=os.environ["TEST_TMPDIR"]) as directory:
            bins = Path(directory) / "bins"
            bins.mkdir()
            manifest = Path(directory) / "MANIFEST"
            manifest.write_text(
                f"{measuring.PROGRAM} {programs.located(measuring.PROGRAM)}\n"
                f"{own_path('pdks/gf180mcuD/gf180mcuD_model_bins.binpb')} {bins}\n"
            )
            with mock.patch.dict(os.environ, {"RUNFILES_MANIFEST_FILE": str(manifest)}):
                with self.assertRaises(IsADirectoryError) as directory_error:
                    measuring.measure(
                        library,
                        parent.circuit,
                        GF180,
                        answers=answer,
                        estimated=[estimate],
                    )
            expected = f"{bins}: Is a directory (os error 21)"
            self.assertEqual(str(directory_error.exception), expected)
            self.assertEqual(directory_error.exception.args, (expected,))

    def test_a_descriptor_s_name_need_not_cross_a_command_line(self) -> None:
        """A descriptor named with a null character, which no command line
        holds: its circuit's report, of its name, as main.py gave it."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(GF180.descriptor)
        descriptor.name = "custom\0name"
        found = measuring.measure_circuit(
            hazard_fixtures.device_sizes(GF180).circuit,
            dataclasses.replace(GF180, descriptor=descriptor),
            signoff_pb2.HazardAnswers(),
        )
        self.assertEqual(found.pdk, "custom\0name")

    def test_a_missing_tap_rule_is_the_layout_s_tech_error(self) -> None:
        """An NMOS finger on a descriptor whose tap distance answers by
        figures that hold none: the program's TechError, raised again here,
        in the words of the layout's own limit on the same rules
        (`Tech.tap_distance`)."""
        broken = pdk_pb2.Pdk()
        broken.CopyFrom(GF180.descriptor)
        broken.signoff.tap_distance.Clear()
        broken.signoff.tap_distance.limits.SetInParent()
        pdk = dataclasses.replace(GF180, descriptor=broken)
        cell = Cell("top")
        for layer, rect, net in (
            ("diff", Rect(0, 0, 500, 1000), "s"),
            ("diff", Rect(500, 0, 700, 1000), ""),
            ("diff", Rect(700, 0, 1200, 1000), "d"),
            ("poly", Rect(500, -300, 700, 1300), "g"),
        ):
            cell.add(layer, rect, net)
        cell.freeze()
        package = circuit_pb2.Package(top="top")
        mosfet = package.modules.add(name="top").netlist.devices.add(name="M1").mosfet
        mosfet.d, mosfet.g, mosfet.s, mosfet.b = "d", "g", "s", "s"
        mosfet.device_class = "core"
        mosfet.finger_width_nm, mosfet.length_nm = 1000, 200
        mosfet.fingers = mosfet.multiplier = 1
        with self.assertRaises(TechError) as program:
            measuring.measure(cell.library(pdk.name), package, pdk)
        empty = taps.Distances(taps.Drawing((), (), ()))
        run = Rect(0, 0, 1200, 1000)
        with self.assertRaises(TechError) as layout:
            Tech(pdk).tap_distance("core", lambda within: empty.well_space(run, within))
        self.assertEqual(str(program.exception), str(layout.exception))

    def test_answers_filled_and_given_are_refused(self) -> None:
        fixture = hazard_fixtures.FIXTURES["tap_distance"](GF180)
        filled = measuring.checked_answers(GF180)
        with self.assertRaisesRegex(ValueError, "filled already"):
            measuring.measure(
                fixture.cell.library(GF180.name),
                fixture.circuit,
                GF180,
                answers=filled.answers,
                filled=filled,
            )

    def test_the_files_are_written_where_the_test_keeps_them_and_removed(
        self,
    ) -> None:
        where = Path(os.environ["TEST_TMPDIR"])
        before = set(where.iterdir())
        fixture = hazard_fixtures.FIXTURES["well_bias"](GF180)
        found = measuring.measure_circuit(fixture.circuit, GF180)
        self.assertEqual(found.pdk, GF180.name)
        self.assertEqual(set(where.iterdir()), before)

    def test_a_command_line_that_the_program_doesn_t_read(self) -> None:
        with self.assertRaisesRegex(programs.ProgramError, "exited with 2"):
            programs.run(measuring.PROGRAM, ["report", "--nothing=1"], {}, [])


if __name__ == "__main__":
    unittest.main()
