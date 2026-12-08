# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks each PDK's estimates (`<pdk>_estimates.txtpb`) against
`ESTIMATES` in ledare/listing.bzl and the pinned PDK's files: that each
says what it estimates, what the PDK publishes of it, what it rests on and
how firm it is, where its basis is published, how its figure follows and
what the candidates span; that its firmness is one that its basis allows;
that it fills only what the PDK leaves out, a mismatch of a cell of the
descriptor's classes that the descriptor doesn't list as varying and whose
definitions draw none, or a check's figures that the PDK answers
unchecked, the field of the catalogue that `ESTIMATES` names, by the
figures that it names, and none by which drawing reads; that the figures that it pins, its basis where
that is a pinned PDK's and the same PDK's figures that its choice
weighed, are the pinned PDKs' still, so that an update that changes one
fails here (decisions/pdks_and_tools.md, "Estimates"); and that each
kind's listing, which the programs that read the kind carry, and each
reader's of a check's figures, is `ESTIMATES`' of what it reads.

Usage: estimates_test.py <pdk> ...
"""

from __future__ import annotations

import math
import os
import re
import sys
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf.descriptor import Descriptor
from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.pdk import (
    check_estimates,
    estimate_part_pb2,
    estimates,
    estimates_pb2,
    list_pb2,
    mismatch_estimates,
    pdk_pb2,
    signoff_pb2,
    stress_estimates,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.models import model_cards
from ledare.toolbox.ngspice.models.mismatch_models import (
    MismatchModelsError,
    class_cells,
    transform,
)
from ledare.toolbox.ngspice.models.models import model_files

PDKS: list[str] = []

# An estimate's name, `estimated_<what>`.
_NAME = re.compile(r"estimated_[a-z][a-z0-9_]*")

# The unit of each kind of estimate's figure, as `PdkList` gives it; a
# check's figures' is its hazard's.
_UNITS = {"mismatch": "% um", "stress": "times the coefficients"}

_FILLS_NAMES = {
    list_pb2.ESTIMATE_FILLS_MISMATCH: "mismatch",
    list_pb2.ESTIMATE_FILLS_STRESS: "stress",
    list_pb2.ESTIMATE_FILLS_SIGNOFF: "signoff",
}

# The estimates of voltage figures whose derivations give them as a
# descriptor's figures, by name: the PDK whose descriptor gives them; for a
# MOSFET's, the field whose figure each field's is, of the class of the same
# name and polarity; and for a resistor's, the class whose figure each
# class's is.
_A_DESCRIPTORS = {
    # Each class's V_GS figure.
    "estimated_gate_body_voltage": ("sky130A", {"gate_body": "gate_source"}, ""),
    # res_high_po's.
    "estimated_poly_resistor_voltage": ("sky130A", {}, "poly_high"),
}

# The estimates of a column of electromigration limits above the PDK's
# hottest, derated from it by GF180MCU's formula (drm_14_2): its activation
# energy, in eV, and its exponent. The derating is the formula's ratio of a
# limit at the column's temperature to one at the hottest's, to three
# significant figures.
_DERATED = {"estimated_electromigration_at_125c": (0.7, 2.0)}

# Boltzmann's constant, in eV per K.
_BOLTZMANN = 8.617333262e-5

# The estimates of an unlimited layer's electromigration figures that are
# another PDK's figures of a layer: that PDK, its layer and the conductor
# below; at each column, its figure at its coolest column at or above it.
_ANOTHERS_LAYER = {"estimated_licon_electromigration": ("gf180mcuD", "contact", "")}

# The estimates of a voltage figure that is one figure for every class and
# polarity that the PDK's descriptor names, by name: the field and the
# figure, in V. gf180mcuD's forward bias, 0.3 V, where GF's own junction
# model conducts far below its devices' body current in normal operation
# (decisions/pdks_and_tools.md, "gf180mcuD's forward bias is 0.3 V for every
# class and polarity, ...").
_ONE_FIGURE = {"estimated_forward_bias": ("forward_bias", 0.3)}

# The estimates of a source or drain's widest stretch without a contact
# that are the most that a column of the PDK's contacts at their least
# space leaves, centred along a region, past its end: the diffusion's
# enclosure of the cut, and half of the cut's size and space, by the cut
# that lands on diffusion.
_COLUMN = {"estimated_contact_coverage": "contact"}

_SUBCKT = re.compile(r"^\.subckt\s+(\S+)", re.IGNORECASE)
_MODEL = re.compile(r"^\.model\s+(\S+)", re.IGNORECASE)
_ENDS = re.compile(r"^\.ends\b", re.IGNORECASE)


def _definitions(text: str, cell: str) -> list[str]:
    """Each definition of `cell` in `text`, its lines from its .subckt line
    to its .ends, or a .model card's to its last continuation line, among
    them its comments and blank lines, joined, its continuation lines' `+`
    and its comments dropped; of no cell, "", the whole text so
    joined, whose .param lines a pin of no cell names."""
    lines = text.splitlines()
    if not cell:
        return [" ".join(line.strip().removeprefix("+") for line in lines)]
    found: list[str] = []
    index = 0
    while index < len(lines):
        stripped = lines[index].strip()
        subckt, model = _SUBCKT.match(stripped), _MODEL.match(stripped)
        match = subckt or model
        if match is None or match.group(1).lower() != cell.lower():
            index += 1
            continue
        end = index + 1
        if subckt:
            while end < len(lines) and not _ENDS.match(lines[end].strip()):
                end += 1
        else:
            while end < len(lines) and (lines[end].strip()[:1] in ("+", "*", "")):
                end += 1
        found.append(
            " ".join(
                line.strip().removeprefix("+")
                for line in lines[index:end]
                if not line.strip().startswith("*")
            )
        )
        index = end
    return found


def _gives(definition: str, parameter: str, value: str) -> bool:
    """Whether `definition` assigns `parameter` `value`, quoted or not."""
    pattern = rf"(?<![\w.]){re.escape(parameter)}\s*=\s*'?{re.escape(value)}'?(?=\s|$)"
    return re.search(pattern, definition, re.IGNORECASE) is not None


def _has_fillable_oneof(descriptor: Descriptor) -> bool:
    """Whether `descriptor` (directly or through a non-repeated sub-message, as
    `MatchingFigures.sizes`) holds an `answer` or `figure` oneof that
    `check_estimates.filled` can fill."""
    if any(name in descriptor.oneofs_by_name for name in ("answer", "figure")):
        return True
    return any(
        not field.is_repeated
        and field.message_type is not None
        and _has_fillable_oneof(field.message_type)
        for field in descriptor.fields
    )


class EstimatesTest(unittest.TestCase):
    def test_estimate_answer_fields_match_signoff_catalogue(self) -> None:
        """`ESTIMATE_ANSWER_FIELDS` in `ledare/pdk_checks.bzl` equals the
        sorted set of the fields of an estimate's figures (`ledare.HazardAnswers`)
        fillable by
        `check_estimates.filled` (every hazard outside `check_estimates.DRAWN`,
        plus non-hazard fields with a fillable answer oneof such as
        `matching`)."""
        catalogue = signoff_pb2.HazardAnswers.DESCRIPTOR
        assert catalogue is not None
        expected = sorted(
            field.name
            for field in catalogue.fields
            if field.name not in check_estimates.DRAWN
            and not field.is_repeated
            and field.message_type is not None
            and _has_fillable_oneof(field.message_type)
        )
        declared = [
            name for name in os.environ["ESTIMATE_ANSWER_FIELDS"].split(",") if name
        ]
        self.assertEqual(declared, expected)

    def _list_entries(self, pdk: str) -> dict[str, list_pb2.EstimateEntry]:
        return {entry.name: entry for entry in pdk_testing.pdk_list(pdk).estimates}

    def _pdk_estimates(self, pdk: str) -> set[str]:
        return set(pdk_lib.manifest_of(pdk_testing.load(pdk)).estimate_read_files)

    def loaded(self, name: str) -> list[estimates_pb2.PdkEstimate]:
        """The PDK's whole estimates: each that the PDK's manifest gives it,
        from its whole `.binpb` runfile."""
        rf = runfiles.Create()
        assert rf is not None
        found = []
        for estimate_name in sorted(self._pdk_estimates(name)):
            path = ledare_runfiles.own_path(f"pdks/{name}/{name}_{estimate_name}.binpb")
            located = rf.Rlocation(path)
            assert located is not None, f"{path} not in runfiles"
            found.append(
                estimates.parsed(
                    name,
                    estimate_name,
                    Path(located).read_bytes(),
                    estimates_pb2.PdkEstimate,
                )
            )
        return found

    def test_what_a_program_reads_is_the_estimates_part(self) -> None:
        """The part of each estimate that programs load, its figure and the
        words that results quote, without what only this test reads."""
        for name in PDKS:
            pdk = pdk_testing.load(name)
            for whole in self.loaded(name):
                with self.subTest(pdk=name, estimate=whole.name):
                    (read,) = estimates.load(
                        pdk, [whole.name], estimates_pb2.PdkEstimate
                    )
                    expected = estimates_pb2.PdkEstimate()
                    expected.CopyFrom(whole)
                    for field in ("citations", "derivation", "spread", "pins"):
                        expected.ClearField(field)
                    self.assertEqual(read, expected)
                    # As a program that loads no sign-off file reads it,
                    # where it fills a mismatch or the descriptor's hazards:
                    # every field of the whole, which the loader refuses to
                    # drop; and of a hazard of the sign-off file, refused.
                    filled = [f.name for f, _ in whole.signoff.ListFields()]
                    if set(filled) <= set(pdk_lib.IN_DESCRIPTOR):
                        (part,) = estimates.load(
                            pdk,
                            [whole.name],
                            estimate_part_pb2.EstimatePart,
                        )
                        self.assertEqual(part.mismatch, read.mismatch)
                        self.assertEqual(part.stress, read.stress)
                        for hazard in filled:
                            self.assertEqual(
                                getattr(part.signoff, hazard),
                                getattr(read.signoff, hazard),
                            )
                    else:
                        with self.assertRaisesRegex(ValueError, "doesn't carry"):
                            estimates.load(
                                pdk,
                                [whole.name],
                                estimate_part_pb2.EstimatePart,
                            )

    def test_the_part_carries_what_each_reader_without_signoff_reads(
        self,
    ) -> None:
        """The voltage check, which loads no sign-off file, reads its
        estimates as `EstimatePart`s, whose `signoff` carries the
        descriptor's hazards alone: so it reads none of another's."""
        for pdk_name in PDKS:
            for entry in pdk_testing.pdk_list(pdk_name).estimates:
                if "voltages" in entry.readers or "diode_bias" in entry.readers:
                    with self.subTest(pdk=pdk_name, estimate=entry.name):
                        self.assertIn(entry.answers, pdk_lib.IN_DESCRIPTOR)

    def test_the_part_is_the_estimates_field_for_field(self) -> None:
        """`EstimatePart`'s fields are `PdkEstimate`'s, by name, number and
        type, but `signoff`, the descriptor's half of the catalogue, whose
        fields are the catalogue's (pdk_test.py)."""
        part = estimate_part_pb2.EstimatePart.DESCRIPTOR
        whole = estimates_pb2.PdkEstimate.DESCRIPTOR
        assert part is not None and whole is not None
        for field in part.fields:
            with self.subTest(field=field.name):
                same = whole.fields_by_name[field.name]
                self.assertEqual(field.number, same.number)
                self.assertEqual(field.type, same.type)
                self.assertEqual(field.is_repeated, same.is_repeated)
                if field.name == "signoff":
                    self.assertEqual(
                        field.message_type, pdk_pb2.DescriptorSignoff.DESCRIPTOR
                    )
                    self.assertEqual(
                        same.message_type, signoff_pb2.HazardAnswers.DESCRIPTOR
                    )
                elif field.message_type is not None:
                    self.assertEqual(field.message_type, same.message_type)
                elif field.enum_type is not None:
                    self.assertEqual(field.enum_type, same.enum_type)
        self.assertEqual(
            [f.name for f in part.oneofs_by_name["fills"].fields],
            [f.name for f in whole.oneofs_by_name["fills"].fields],
        )

    def test_the_listing_of_mismatches_is_the_listings_of_them(self) -> None:
        """The mismatch loader returns only each PDK's mismatch estimates."""
        for pdk_name in PDKS:
            pdk = pdk_testing.load(pdk_name)
            expected = sorted(
                entry.name
                for entry in pdk_testing.pdk_list(pdk_name).estimates
                if entry.fills == list_pb2.ESTIMATE_FILLS_MISMATCH
            )
            self.assertEqual([e.name for e in mismatch_estimates.load(pdk)], expected)

    def test_the_listing_of_stresses_is_the_listings_of_them(self) -> None:
        """The stress loader returns only each PDK's stress estimates."""
        for pdk_name in PDKS:
            pdk = pdk_testing.load(pdk_name)
            expected = sorted(
                entry.name
                for entry in pdk_testing.pdk_list(pdk_name).estimates
                if entry.fills == list_pb2.ESTIMATE_FILLS_STRESS
            )
            self.assertEqual([e.name for e in stress_estimates.load(pdk)], expected)

    def test_the_coefficients_files_are_each_stress_estimates_coefficients(
        self,
    ) -> None:
        """Of each PDK, the files of the parts of its estimates of a finger's
        stress that hold their coefficients alone, in their names' order,
        each its estimate's name and stress and nothing else; none of a PDK
        that has none; and a file that the runfiles lack, named with its
        library."""
        for pdk in PDKS:
            with self.subTest(pdk=pdk):
                entries = self._list_entries(pdk)
                expected = [
                    name
                    for name in sorted(self._pdk_estimates(pdk))
                    if entries[name].fills == list_pb2.ESTIMATE_FILLS_STRESS
                ]
                loaded_pdk = pdk_testing.load(pdk)
                files = stress_estimates.coefficient_files(loaded_pdk)
                self.assertEqual(
                    [path.name for path in files],
                    [f"{pdk}_{name}_coefficients.binpb" for name in expected],
                )
                whole = {found.name: found for found in self.loaded(pdk)}
                for path, name in zip(files, expected, strict=True):
                    part = estimate_part_pb2.EstimatePart.FromString(path.read_bytes())
                    self.assertEqual(
                        part,
                        estimate_part_pb2.EstimatePart(
                            name=name,
                            stress=estimate_part_pb2.DiffusionStress.FromString(
                                whole[name].stress.SerializeToString()
                            ),
                        ),
                    )
        stressed = sorted(
            (pdk, entry.name)
            for pdk in PDKS
            for entry in pdk_testing.pdk_list(pdk).estimates
            if entry.fills == list_pb2.ESTIMATE_FILLS_STRESS
        )
        pdk, name = stressed[0]
        lacking = mock.Mock()
        lacking.Rlocation.return_value = None
        with (
            mock.patch.object(pdk_lib.runfiles, "Create", return_value=lacking),
            self.assertRaises(FileNotFoundError) as raised,
        ):
            stress_estimates.coefficient_files(pdk_testing.load(pdk))
        self.assertIn(f"stress coefficients for {name}", str(raised.exception))
        self.assertIn("is not in the runfiles", str(raised.exception))

    def test_a_stress_is_of_classes_whose_models_leave_it_out(self) -> None:
        """Of the descriptor's classes by their roles, each polarity once,
        on a PDK whose descriptor says that its models lack the stress
        (`Simulation.diffusion_stress`), as the PDK's own model always
        wins; each class's reference its own cards' (a pinned `saref`, or
        BSIM4's default of 1e-6 m where its cards give none), and its
        coefficients a pinned PDK's."""
        for name in PDKS:
            pdk = pdk_testing.load(name)
            for estimate in self.loaded(name):
                if estimate.WhichOneof("fills") != "stress":
                    continue
                with self.subTest(pdk=name, estimate=estimate.name):
                    self.assertFalse(pdk.descriptor.diffusion_stress)
                    found = stress_estimates.cells(
                        pdk, {estimate.name: estimate.stress}
                    )
                    roles = {c.name for c in pdk.descriptor.device_classes}
                    entries = [
                        (c.device_class, c.polarity) for c in estimate.stress.classes
                    ]
                    self.assertEqual(len(set(entries)), len(entries))
                    self.assertLessEqual({role for role, _ in entries}, roles)
                    self.assertEqual(len(found), len(entries))
                    pinned = {
                        (pin.cell.rsplit(".", 1)[0], pin.parameter): pin.value
                        for pin in estimate.pins
                    }
                    for cell, (_, coefficients) in found.items():
                        given = pinned.get((cell, "saref"))
                        reference = float(given) if given else 1e-6
                        self.assertAlmostEqual(
                            coefficients.reference, reference, places=15
                        )
                        self.assertNotEqual(coefficients.kvth0, 0.0)
                        self.assertNotEqual(coefficients.ku0, 0.0)

    def test_the_listing_names_its_pdks_and_what_each_fills(self) -> None:
        """Each `PdkList` estimate entry is `estimated_<what>`, fills a field
        of `PdkEstimate.fills`, and declares valid figures and unit."""
        message = estimates_pb2.PdkEstimate.DESCRIPTOR
        assert message is not None
        fills_fields = {field.name for field in message.oneofs_by_name["fills"].fields}
        catalogue = signoff_pb2.HazardAnswers.DESCRIPTOR
        assert catalogue is not None
        for pdk_name in PDKS:
            for entry in pdk_testing.pdk_list(pdk_name).estimates:
                with self.subTest(pdk=pdk_name, estimate=entry.name):
                    self.assertRegex(entry.name, _NAME)
                    fills = _FILLS_NAMES[entry.fills]
                    self.assertIn(fills, fills_fields)
                    if fills == "signoff":
                        self.assertIn(entry.answers, catalogue.fields_by_name)
                        self.assertNotIn(entry.answers, check_estimates.DRAWN)
                        self.assertEqual(len(set(entry.figures)), len(entry.figures))
                        if not entry.unit:
                            self.assertFalse(entry.figures, "a rule has no figures")
                    else:
                        self.assertEqual(entry.answers, "")
                        self.assertFalse(entry.figures)
                        self.assertEqual(entry.unit, _UNITS[fills])

    def test_each_readers_listing_is_what_it_reads(self) -> None:
        """Each sign-off estimate in a PDK's list names at least one reader
        declared on that PDK (or `matching`)."""
        for pdk_name in PDKS:
            pdk_list = pdk_testing.pdk_list(pdk_name)
            known_readers = {check.key for check in pdk_list.checks} | {"matching"}
            for entry in pdk_list.estimates:
                if entry.fills == list_pb2.ESTIMATE_FILLS_SIGNOFF:
                    with self.subTest(pdk=pdk_name, estimate=entry.name):
                        self.assertTrue(entry.readers)
                        self.assertLessEqual(set(entry.readers), known_readers)

    def test_a_checks_figures_fill_only_what_the_pdk_leaves_out(self) -> None:
        """Each estimate of a check's figures fills the catalogue's field that
        its `PdkList` entry names, by the figures that it names, or whole,
        each a figure that the PDK answers unchecked; and all fill it
        together."""
        for name in PDKS:
            catalogue = signoff_lib.answers(pdk_testing.load(name))
            entries = self._list_entries(name)
            found = [e for e in self.loaded(name) if e.WhichOneof("fills") == "signoff"]
            for estimate in found:
                entry = entries[estimate.name]
                with self.subTest(pdk=name, estimate=estimate.name):
                    try:
                        filled = check_estimates.filled(catalogue, [estimate])
                    except check_estimates.FillError as error:
                        self.fail(str(error))
                    self.assertTrue(filled.fills)
                    self.assertEqual({f.hazard for f in filled.fills}, {entry.answers})
                    if entry.answers == check_estimates.ELECTROMIGRATION:
                        # By columns and layers: a column of its own, whole,
                        # where the pool's planning reads it, or an unlimited
                        # layer's figures in the PDK's columns.
                        self.assertEqual(
                            {len(f.place) == 1 for f in filled.fills}, {entry.plans}
                        )
                    elif entry.figures:
                        self.assertEqual(
                            sorted(f.figure for f in filled.fills),
                            sorted(entry.figures),
                        )
                    else:
                        self.assertEqual([f.figure for f in filled.fills], [""])
            with self.subTest(pdk=name, every=True):
                together = check_estimates.filled(catalogue, found)
                # Each column of an estimate of the electromigration limits
                # fills, where all fill together: an unlimited layer's
                # figures at a temperature that no column has would hold
                # nothing.
                for estimate in found:
                    for column in estimate.signoff.electromigration.limits.columns:
                        self.assertTrue(
                            any(
                                f.name == estimate.name
                                and f.place[0]
                                == check_estimates.column_figure(
                                    value_in(column.temperature, "degC")
                                )
                                for f in together.fills
                            ),
                            f"{estimate.name}'s column at "
                            f"{value_in(column.temperature, 'degC'):g} °C holds nothing",
                        )

    def test_each_pdks_are_those_that_the_listing_gives_it(self) -> None:
        for name in PDKS:
            with self.subTest(pdk=name):
                entries = self._list_entries(name)
                expected = sorted(entries)
                self.assertEqual(sorted(self._pdk_estimates(name)), expected)
                found = self.loaded(name)
                self.assertEqual([e.name for e in found], expected)
                for estimate in found:
                    self.assertEqual(
                        estimate.WhichOneof("fills"),
                        _FILLS_NAMES[entries[estimate.name].fills],
                    )

    def test_a_name_that_a_pdk_lacks_loads_nothing(self) -> None:
        """One outside `known` is an error; one that another PDK declares
        loads nothing on a PDK that lacks it."""
        all_known = {
            entry.name
            for pdk_name in PDKS
            for entry in pdk_testing.pdk_list(pdk_name).estimates
        }
        for name in PDKS:
            pdk = pdk_testing.load(name)
            present = self._pdk_estimates(name)
            with self.subTest(pdk=name):
                with self.assertRaisesRegex(ValueError, "no estimate is named"):
                    estimates.load(
                        pdk,
                        ["estimated_nothing"],
                        estimates_pb2.PdkEstimate,
                        known=all_known,
                    )
                for estimate in sorted(all_known):
                    if estimate not in present:
                        found = estimates.load(
                            pdk, [estimate], estimates_pb2.PdkEstimate, known=all_known
                        )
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

    def test_a_descriptors_figure_is_the_descriptors(self) -> None:
        """Each estimate whose derivation gives a descriptor's figure gives
        that figure, so that an edit of the descriptor's shows in it:
        gf180mcuD's poly resistors' voltage, res_high_po's; sky130A's
        |V_GB|, each class's V_GS figure."""
        seen = set()
        for name in PDKS:
            for estimate in self.loaded(name):
                if estimate.name not in _A_DESCRIPTORS:
                    continue
                seen.add(estimate.name)
                source, fields, resistor = _A_DESCRIPTORS[estimate.name]
                theirs = pdk_testing.load(source).descriptor.signoff.voltages.limits
                given = estimate.signoff.voltages.limits
                with self.subTest(pdk=name, estimate=estimate.name):
                    held = []
                    for mosfets in given.mosfets:
                        (their,) = [
                            m
                            for m in theirs.mosfets
                            if m.device_class == mosfets.device_class
                        ]
                        for polarity in ("nmos", "pmos"):
                            for field, figure in getattr(
                                mosfets, polarity
                            ).ListFields():
                                source_figure = getattr(
                                    getattr(their, polarity), fields[field.name]
                                )
                                held.append((figure, source_figure))
                    for resistors in given.resistors:
                        (their_resistor,) = [
                            r for r in theirs.resistors if r.device_class == resistor
                        ]
                        held.append((resistors.across, their_resistor.across))
                    self.assertTrue(held)
                    for figure, source_figure in held:
                        self.assertTrue(source_figure.HasField("at_most"))
                        self.assertEqual(figure.at_most, source_figure.at_most)
        self.assertEqual(seen, set(_A_DESCRIPTORS))

    def test_one_figure_holds_every_class_and_polarity(self) -> None:
        """Each estimate whose derivation gives one figure for every class
        and polarity gives it for each MOSFET class of the PDK's descriptor,
        both polarities, and nothing else: gf180mcuD's forward bias, 0.3 V,
        so that a class added to the descriptor, or a figure edited apart
        from the others, shows here."""
        seen = set()
        for name in PDKS:
            classes = {
                m.device_class
                for m in pdk_testing.load(
                    name
                ).descriptor.signoff.voltages.limits.mosfets
            }
            for estimate in self.loaded(name):
                if estimate.name not in _ONE_FIGURE:
                    continue
                seen.add(estimate.name)
                field, volts = _ONE_FIGURE[estimate.name]
                given = estimate.signoff.voltages.limits
                with self.subTest(pdk=name, estimate=estimate.name):
                    self.assertFalse(given.resistors)
                    self.assertFalse(given.capacitors)
                    self.assertEqual({m.device_class for m in given.mosfets}, classes)
                    for mosfets in given.mosfets:
                        for polarity in ("nmos", "pmos"):
                            terminals = getattr(mosfets, polarity)
                            self.assertEqual(
                                [f.name for f, _ in terminals.ListFields()], [field]
                            )
                            figure = getattr(terminals, field)
                            self.assertEqual(
                                value_in(figure.at_most, "V"),
                                volts,
                                f"{mosfets.device_class}: {polarity}",
                            )
        self.assertEqual(seen, set(_ONE_FIGURE))

    def test_the_listing_of_what_planning_reads_is_of_columns(self) -> None:
        """The estimates that declare `plans = True` in a PDK's list are
        exactly those that add a column of electromigration limits above the
        PDK's hottest, by which pool planning finds a use's temperature
        covered."""
        for name in PDKS:
            entries = self._list_entries(name)
            catalogue = signoff_lib.answers(pdk_testing.load(name))
            for estimate in self.loaded(name):
                if estimate.WhichOneof("fills") != "signoff":
                    continue
                with self.subTest(pdk=name, estimate=estimate.name):
                    filled = check_estimates.filled(catalogue, [estimate])
                    adds = any(len(f.place) == 1 for f in filled.fills) and all(
                        f.hazard == check_estimates.ELECTROMIGRATION
                        for f in filled.fills
                    )
                    entry = entries[estimate.name]
                    self.assertEqual(entry.plans, adds)
                    if entry.plans:
                        self.assertEqual(
                            entry.answers, check_estimates.ELECTROMIGRATION
                        )

    def test_a_derated_column_is_the_formulas(self) -> None:
        """Each column of an estimate that derates the PDK's hottest gives
        every figure of the hottest, each the formula's ratio, to three
        significant figures, times the hottest's, so that an edit of the
        descriptor's figures, or of the formula's constants, shows here."""
        seen = set()
        for name in PDKS:
            hottest = max(
                pdk_testing.load(
                    name
                ).descriptor.signoff.electromigration.limits.columns,
                key=lambda column: value_in(column.temperature, "degC"),
            )
            own = {(limit.layer, limit.below): limit for limit in hottest.limits}
            for estimate in self.loaded(name):
                if estimate.name not in _DERATED:
                    continue
                seen.add(estimate.name)
                energy, exponent = _DERATED[estimate.name]
                for column in estimate.signoff.electromigration.limits.columns:
                    celsius = value_in(column.temperature, "degC")
                    with self.subTest(pdk=name, estimate=estimate.name, at=celsius):
                        ratio = math.exp(
                            energy
                            / (exponent * _BOLTZMANN)
                            * (
                                1 / (celsius + 273.15)
                                - 1 / (value_in(hottest.temperature, "degC") + 273.15)
                            )
                        )
                        derating = float(f"{ratio:.3g}")
                        given = {(l.layer, l.below): l for l in column.limits}
                        self.assertEqual(set(given), set(own))
                        for key, limit in given.items():
                            for figure in ("unidirectional", "bidirectional", "rms"):
                                theirs = own[key]
                                self.assertEqual(
                                    limit.HasField(figure),
                                    theirs.HasField(figure),
                                    f"{key[0]}'s {figure}",
                                )
                                if not theirs.HasField(figure):
                                    continue
                                unit = getattr(theirs, figure).unit
                                self.assertAlmostEqual(
                                    value_in(getattr(limit, figure), unit),
                                    derating * value_in(getattr(theirs, figure), unit),
                                    places=9,
                                    msg=f"{key[0]}'s {figure}",
                                )
        self.assertEqual(seen, set(_DERATED))

    def test_another_pdks_layer_is_its_figure(self) -> None:
        """Each estimate of an unlimited layer's figures that are another
        PDK's gives at each column that PDK's figure of its layer at its
        coolest column at or above it, as that PDK's descriptor gives it."""
        seen = set()
        for name in PDKS:
            for estimate in self.loaded(name):
                if estimate.name not in _ANOTHERS_LAYER:
                    continue
                seen.add(estimate.name)
                source, layer, below = _ANOTHERS_LAYER[estimate.name]
                theirs = sorted(
                    pdk_testing.load(
                        source
                    ).descriptor.signoff.electromigration.limits.columns,
                    key=lambda column: value_in(column.temperature, "degC"),
                )
                for column in estimate.signoff.electromigration.limits.columns:
                    celsius = value_in(column.temperature, "degC")
                    with self.subTest(pdk=name, estimate=estimate.name, at=celsius):
                        cooler = [
                            c
                            for c in theirs
                            if value_in(c.temperature, "degC") >= celsius
                        ]
                        self.assertTrue(
                            cooler,
                            f"{source} gives no column at {celsius:g} °C or above",
                        )
                        (their,) = [
                            l
                            for l in cooler[0].limits
                            if l.layer == layer and l.below == below
                        ]
                        (given,) = column.limits
                        unit = their.unidirectional.unit
                        self.assertEqual(
                            value_in(given.unidirectional, unit),
                            value_in(their.unidirectional, unit),
                        )
                        # Nor a bidirectional figure, where the PDK gives
                        # none, as the check holds each direction to the
                        # steady limit there, which one would loosen.
                        self.assertFalse(given.HasField("bidirectional"))
        self.assertEqual(seen, set(_ANOTHERS_LAYER))

    def test_a_columns_stretch_is_its_contacts(self) -> None:
        """Each estimate of a source or drain's widest stretch without a
        contact that a column of contacts leaves is the diffusion's enclosure
        of the PDK's contact at the column's ends and half of the contact's
        size and space, as the PDK's descriptor gives them, so that an edit
        of them shows here."""
        seen = set()
        for name in PDKS:
            layout = pdk_testing.load(name).descriptor.layout
            for estimate in self.loaded(name):
                if estimate.name not in _COLUMN:
                    continue
                seen.add(estimate.name)
                (cut,) = [c for c in layout.cuts if c.name == _COLUMN[estimate.name]]
                (rule,) = [
                    r for r in layout.rules if r.layer == "diff" and r.other == cut.name
                ]
                with self.subTest(pdk=name, estimate=estimate.name):
                    end = max(rule.enclosure_nm, rule.end_enclosure_nm)
                    limits = estimate.signoff.contact_coverage.limits
                    self.assertEqual(
                        limits.diffusion_without_contact_nm,
                        end + (cut.size_nm + cut.space_nm) // 2,
                    )
        self.assertEqual(seen, set(_COLUMN))

    def test_ledares_estimate_only_of_a_measured_basis(self) -> None:
        """An estimate is "Ledare's estimate" only of a measured figure of a
        like device; of any other basis, "Ledare's rough estimate"."""
        for name in PDKS:
            for estimate in self.loaded(name):
                with self.subTest(pdk=name, estimate=estimate.name):
                    if estimate.firmness == estimate_part_pb2.MEASURED:
                        self.assertIn(estimate.basis, estimates.MEASURED_BASES)

    def test_a_mismatch_is_of_a_cell_that_the_models_dont_vary(self) -> None:
        """Of a cell of the descriptor's classes, which the descriptor
        doesn't list as varying and whose definitions draw no random
        number: the PDK's own mismatch always wins."""
        for name in PDKS:
            pdk = pdk_testing.load(name)
            descriptor = pdk.descriptor
            simulation = simulation_lib.simulation_of(pdk)
            listed = {c.cell.lower() for c in simulation.mismatch_cells}
            classes = {cell.lower() for cell in class_cells(descriptor)}
            files = model_files(pdk_lib.root(pdk), name)
            for estimate in self.loaded(name):
                if estimate.WhichOneof("fills") != "mismatch":
                    continue
                form = estimate.mismatch
                with self.subTest(pdk=name, estimate=estimate.name):
                    self.assertIn(form.cell.lower(), classes)
                    self.assertNotIn(form.cell.lower(), listed)
                    self.assertGreater(value_in(form.coefficient, "%*um"), 0)
                    self.assertTrue(form.parameter and form.parallel and form.area)
                    defined = 0
                    behaviour = model_cards.ngbehavior(simulation.spiceinit)
                    for path in files:
                        text = path.read_text(errors="replace")
                        found = len(_definitions(text, form.cell))
                        defined += found
                        if not found:
                            continue
                        try:
                            reading = model_cards.read_file(path, behaviour)
                            transform(reading, {}, others=[form.cell])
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
                        root = pdk_lib.root(pdk_testing.load(variant))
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
