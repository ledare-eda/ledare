"""Checks each PDK's estimates (`<pdk>_estimates.txtpb`) against
`ESTIMATES` in ic/ledare/listing.bzl and the pinned PDK's files: that each
says what it estimates, what the PDK publishes of it, what it rests on and
how firm it is, where its basis is published, how its figure follows and
what the candidates span; that its firmness is one that its basis allows;
that it fills only what the PDK leaves out, a mismatch of a cell of the
descriptor's classes that the descriptor doesn't list as varying and whose
definitions draw none; that the figures that it pins, its basis where
that is a pinned PDK's and the same PDK's figures that its choice
weighed, are the pinned PDKs' still, so that an update that changes one
fails here (decisions/pdks_and_tools.md, "Estimates"); and that each
kind's listing, which the programs that read the kind carry, is
`ESTIMATES`' of that kind.

Usage: estimates_test.py <pdk> ...
"""

from __future__ import annotations

import re
import sys
import unittest

from ic.ledare.pdk import estimates, estimates_pb2, mismatch_estimates
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.estimates_listing import ESTIMATES
from ic.ledare.pdk.mismatch_models import MismatchModelsError, class_cells, transform
from ic.ledare.pdk.models import model_files

PDKS: list[str] = []

# An estimate's name, `estimated_<what>`.
_NAME = re.compile(r"estimated_[a-z][a-z0-9_]*")

# The unit of each kind of estimate's figure, as `ESTIMATES` gives it.
_UNITS = {"mismatch": "% um"}

_SUBCKT = re.compile(r"^\.subckt\s+(\S+)", re.IGNORECASE)
_ENDS = re.compile(r"^\.ends\b", re.IGNORECASE)


def _definitions(text: str, cell: str) -> list[str]:
    """Each definition of `cell` in `text`, its lines from its .subckt line
    to its .ends, joined, its continuation lines' `+` dropped."""
    found: list[str] = []
    lines = text.splitlines()
    index = 0
    while index < len(lines):
        match = _SUBCKT.match(lines[index].strip())
        if match is None or match.group(1).lower() != cell.lower():
            index += 1
            continue
        end = index + 1
        while end < len(lines) and not _ENDS.match(lines[end].strip()):
            end += 1
        found.append(
            " ".join(line.strip().removeprefix("+") for line in lines[index:end])
        )
        index = end
    return found


def _gives(definition: str, parameter: str, value: str) -> bool:
    """Whether `definition` assigns `parameter` `value`, quoted or not."""
    pattern = rf"(?<![\w.]){re.escape(parameter)}\s*=\s*'?{re.escape(value)}'?(?=\s|$)"
    return re.search(pattern, definition, re.IGNORECASE) is not None


class EstimatesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.listed = estimates.listed(ESTIMATES)

    def loaded(self, name: str) -> list[estimates_pb2.PdkEstimate]:
        """The PDK's estimates: each that `ESTIMATES` gives it, from its
        library, which the loader finds or fails on."""
        return estimates.load(
            pdk_lib.load(name), sorted(self.listed), self.listed, whole=True
        )

    def test_what_a_program_reads_is_the_estimates_part(self) -> None:
        """The part of each estimate that programs load, its figure and the
        words that results quote, without what only this test reads."""
        for name in PDKS:
            pdk = pdk_lib.load(name)
            for whole in self.loaded(name):
                with self.subTest(pdk=name, estimate=whole.name):
                    (read,) = estimates.load(pdk, [whole.name], self.listed)
                    expected = estimates_pb2.PdkEstimate()
                    expected.CopyFrom(whole)
                    for field in ("citations", "derivation", "spread", "pins"):
                        expected.ClearField(field)
                    self.assertEqual(read, expected)

    def test_the_listing_of_mismatches_is_the_listings_of_them(self) -> None:
        """The listing that the programs which deal a mismatch read, of
        those estimates alone, so that an estimate of another kind reruns
        none of them."""
        self.assertEqual(
            mismatch_estimates.LISTED,
            {
                name: entry
                for name, entry in self.listed.items()
                if entry.fills == "mismatch"
            },
        )

    def test_the_listing_names_its_pdks_and_what_each_fills(self) -> None:
        """Each name is `estimated_<what>`, of one of the PDKs, filling a
        field of `PdkEstimate.fills`, in its unit."""
        message = estimates_pb2.PdkEstimate.DESCRIPTOR
        assert message is not None
        fills = message.oneofs_by_name["fills"]
        for name, entry in self.listed.items():
            with self.subTest(estimate=name):
                self.assertRegex(name, _NAME)
                self.assertTrue(entry.pdks)
                self.assertLessEqual(set(entry.pdks), set(PDKS))
                self.assertIn(entry.fills, [field.name for field in fills.fields])
                self.assertEqual(entry.unit, _UNITS[entry.fills])

    def test_each_pdks_are_those_that_the_listing_gives_it(self) -> None:
        for name in PDKS:
            with self.subTest(pdk=name):
                expected = sorted(
                    estimate
                    for estimate, entry in self.listed.items()
                    if name in entry.pdks
                )
                found = self.loaded(name)
                self.assertEqual([e.name for e in found], expected)
                for estimate in found:
                    self.assertEqual(
                        estimate.WhichOneof("fills"), self.listed[estimate.name].fills
                    )

    def test_a_name_that_a_pdk_lacks_loads_nothing(self) -> None:
        """One that the listing gives no PDK is an error; one that it gives
        another PDK loads nothing."""
        for name in PDKS:
            pdk = pdk_lib.load(name)
            with self.subTest(pdk=name):
                with self.assertRaisesRegex(ValueError, "no estimate is named"):
                    estimates.load(pdk, ["estimated_nothing"], self.listed)
                for estimate, entry in self.listed.items():
                    if name not in entry.pdks:
                        found = estimates.load(pdk, [estimate], self.listed)
                        self.assertEqual(found, [])

    def test_each_says_what_it_rests_on_and_how_firm_it_is(self) -> None:
        for name in PDKS:
            for estimate in self.loaded(name):
                with self.subTest(pdk=name, estimate=estimate.name):
                    for field in (
                        "phrase",
                        "missing",
                        "source",
                        "derivation",
                        "spread",
                    ):
                        self.assertTrue(getattr(estimate, field).strip(), field)
                    self.assertTrue(estimate.citations)
                    self.assertTrue(all(c.strip() for c in estimate.citations))
                    self.assertIn(estimate.basis, estimates.BASIS)
                    self.assertIn(estimate.firmness, estimates.FIRMNESS)

    def test_ledares_estimate_only_of_a_measured_basis(self) -> None:
        """An estimate is "Ledare's estimate" only of a measured figure of a
        like device; of any other basis, "Ledare's rough estimate"."""
        for name in PDKS:
            for estimate in self.loaded(name):
                with self.subTest(pdk=name, estimate=estimate.name):
                    if estimate.firmness == estimates_pb2.MEASURED:
                        self.assertIn(estimate.basis, estimates.MEASURED_BASES)

    def test_a_mismatch_is_of_a_cell_that_the_models_dont_vary(self) -> None:
        """Of a cell of the descriptor's classes, which the descriptor
        doesn't list as varying and whose definitions draw no random
        number: the PDK's own mismatch always wins."""
        for name in PDKS:
            pdk = pdk_lib.load(name)
            descriptor = pdk.descriptor
            listed = {c.cell.lower() for c in descriptor.simulation.mismatch_cells}
            classes = {cell.lower() for cell in class_cells(descriptor)}
            files = model_files(pdk_lib.root(pdk), name)
            for estimate in self.loaded(name):
                if estimate.WhichOneof("fills") != "mismatch":
                    continue
                form = estimate.mismatch
                with self.subTest(pdk=name, estimate=estimate.name):
                    self.assertIn(form.cell.lower(), classes)
                    self.assertNotIn(form.cell.lower(), listed)
                    self.assertGreater(form.coefficient_percent_um, 0)
                    self.assertTrue(form.parameter and form.parallel and form.area)
                    defined = 0
                    for path in files:
                        text = path.read_text(errors="replace")
                        defined += len(_definitions(text, form.cell))
                        try:
                            transform(text, {}, others=[form.cell])
                        except MismatchModelsError as error:
                            self.fail(f"{path.name}: {error}")
                    self.assertGreater(defined, 0, f"no model file defines {form.cell}")

    def test_the_figures_that_it_pins_are_the_pdks_still(self) -> None:
        """Each pinned figure, in a file of a PDK that Ledare pins, its own
        or another's, as its basis may be."""
        for name in PDKS:
            for estimate in self.loaded(name):
                for pin in estimate.pins:
                    with self.subTest(
                        pdk=name, estimate=estimate.name, pin=pin.cell, at=pin.parameter
                    ):
                        variant = pin.file.split("/", 1)[0]
                        self.assertIn(variant, PDKS, pin.file)
                        root = pdk_lib.root(pdk_lib.load(variant))
                        path = root / pin.file
                        self.assertTrue(path.is_file(), pin.file)
                        found = _definitions(path.read_text(errors="replace"), pin.cell)
                        self.assertTrue(found, f"{pin.file} doesn't define {pin.cell}")
                        self.assertTrue(
                            any(_gives(d, pin.parameter, pin.value) for d in found),
                            f"{pin.file}'s {pin.cell} doesn't give {pin.parameter} "
                            f"{pin.value}, on which {estimate.name} rests: choose its "
                            "figure again from the PDK's",
                        )


if __name__ == "__main__":
    PDKS[:] = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
