# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each PDK's answers of each set of readers (answers.bzl's `ANSWERS`) as
their actions wrote them: the fill that those readers made in their
processes before, from the same estimates, each from its library, read
back with its fills in their order; a block's decline and override of a
column that the pool's planning reads, as its planning took them; and what
the action's program refuses."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import taken_estimates
from ledare.pdk import (
    answers,
    check_estimates,
    descriptor_answers,
    estimate_part_pb2,
    estimates,
    estimates_pb2,
    planned_estimates,
    signoff_answers,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.electromigration_estimates_listing import (
    ESTIMATES as ELECTROMIGRATION,
)
from ledare.pdk.hot_carriers_estimates_listing import ESTIMATES as HOT_CARRIERS
from ledare.pdk.matching_estimates_listing import ESTIMATES as MATCHING
from ledare.pdk.narrow_poly_estimates_listing import ESTIMATES as NARROW_POLY
from ledare.pdk.poly_currents_estimates_listing import ESTIMATES as POLY_CURRENTS
from ledare.pdk.pool_estimates_listing import ESTIMATES as PLANNED
from ledare.pdk.signoff_estimates_listing import ESTIMATES as SIGNOFF
from ledare.pdk.voltages_estimates_listing import ESTIMATES as VOLTAGES
from ledare.runfiles import own_path

_PDKS = ("gf180mcuD", "sky130A")

# Each set of readers by its name: whether they read the whole catalogue,
# and the listing of the estimates of a check's figures that their
# programs loaded, by which they filled it, beside the planned columns
# where the set reads them (`ANSWERS` in answers.bzl).
_Listing = dict[str, tuple[str, str, tuple[str, ...], str]]
_SETS: dict[str, tuple[bool, _Listing, bool]] = {
    "signoff": (True, SIGNOFF, False),
    "matching": (True, MATCHING, False),
    "narrow_poly": (True, NARROW_POLY, False),
    "poly_currents": (True, POLY_CURRENTS, False),
    "hot_carriers": (True, HOT_CARRIERS, False),
    "voltages": (False, VOLTAGES, False),
    "pool": (False, {}, True),
    "electromigration": (False, ELECTROMIGRATION, True),
    # The sign-off table's: every reader's, as the table fills the catalogue
    # from the readers' listings together (signoff/table/arguments.rs,
    # `_ESTIMATED`).
    "table": (
        True,
        {
            **ELECTROMIGRATION,
            **HOT_CARRIERS,
            **MATCHING,
            **NARROW_POLY,
            **POLY_CURRENTS,
            **SIGNOFF,
            **VOLTAGES,
        },
        False,
    ),
}


def _names(pdk: str, listing: _Listing) -> list[str]:
    """The names of `pdk`'s estimates that `listing` gives, in order."""
    present = pdk_lib.manifest_of(pdk_testing.load(pdk)).estimate_read_files
    return sorted(name for name in estimates.listed(listing) if name in present)


def _file(pdk: str, name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(own_path(f"pdks/{pdk}/{pdk}_{name}_answers.binpb"))
    assert found is not None
    return Path(found)


def _records(fills: Sequence[check_estimates.Fill]) -> list[bytes]:
    return [fill.words(0).SerializeToString(deterministic=True) for fill in fills]


def _same(case: unittest.TestCase, found: Message, expected: Message) -> None:
    case.assertEqual(
        found.SerializeToString(deterministic=True),
        expected.SerializeToString(deterministic=True),
    )


class AnswersTest(unittest.TestCase):
    def test_each_file_is_the_fill_of_its_readers(self) -> None:
        """Each file holds what its readers filled in their processes: the
        whole catalogue or the descriptor's answers, filled from the
        estimates of their fields, each from its library, the planned
        columns first, as no block takes one; and its fills in their order,
        holding nothing."""
        for pdk_name in _PDKS:
            pdk = pdk_testing.load(pdk_name)
            for name, (catalogue, listing, plans) in _SETS.items():
                with self.subTest(pdk=pdk_name, answers=name):
                    listed = estimates.listed({**listing, **PLANNED})
                    columns = _names(pdk_name, PLANNED) if plans else []
                    read = [n for n in _names(pdk_name, listing) if n not in columns]
                    if catalogue:
                        expected = check_estimates.filled(
                            signoff_lib.load(pdk),
                            estimates.load(
                                pdk, read, listed, estimates_pb2.PdkEstimate
                            ),
                        )
                        found = signoff_answers.read(_file(pdk_name, name))
                        _same(self, found.answers, expected.answers)
                        self.assertEqual(
                            _records(found.fills), _records(expected.fills)
                        )
                        continue
                    part = estimate_part_pb2.EstimatePart
                    taken = planned_estimates.take(
                        pdk.descriptor,
                        estimates.load(pdk, columns, listed, part),
                        estimates.load(pdk, read, listed, part),
                    )
                    got = descriptor_answers.read(_file(pdk_name, name))
                    _same(self, got.filled.answers, taken.filled.answers)
                    self.assertEqual(
                        _records(got.filled.fills), _records(taken.filled.fills)
                    )
                    self.assertEqual(dict(got.deratings), dict(taken.deratings))
                    self.assertEqual(dict(got.declined), {})

    def test_the_fills_keep_their_order_and_words(self) -> None:
        """sky130A's sign-off checks' answers name each estimate that
        fills them, in the order of the fill, with the words that a report
        keeps; a fill read back has the words of the one made, held or
        not, and is the same as another read back, but not as the one made,
        which holds its estimate's figures too (check_estimates.Fill)."""
        pdk = pdk_testing.load("sky130A")
        found = signoff_answers.read(_file("sky130A", "signoff"))
        self.assertEqual(
            [fill.name for fill in found.fills],
            [
                "estimated_mos_capacitor_area",
                "estimated_speed_critical_fanout",
                "estimated_tap_contacts",
                "estimated_well_bias",
            ],
        )
        made = check_estimates.filled(
            signoff_lib.load(pdk),
            estimates.load(
                pdk,
                ["estimated_well_bias"],
                estimates.listed(SIGNOFF),
                estimates_pb2.PdkEstimate,
            ),
        )
        (fill,) = made.fills
        recorded = signoff_answers.record(made)
        (back,) = signoff_answers.of(recorded).fills
        (again,) = signoff_answers.of(recorded).fills
        self.assertEqual(back, again)
        self.assertNotEqual(back, fill)
        self.assertIsNone(back.estimate)
        _same(self, back.record, fill.record)
        _same(self, back.words(7), fill.words(7))
        self.assertEqual(back.words(7).held, 7)
        self.assertEqual(back.record.held, 0)

    def test_a_block_that_takes_the_planned_column(self) -> None:
        """A block's decline of sky130A's column above its hottest leaves
        it out, its temperatures named as uncovered, and its override
        derates it, Ledare's derating kept: the descriptor's answers that
        the action writes of the block's arguments are those that its
        planning filled, read back the same."""
        pdk = pdk_testing.load("sky130A")
        (column,) = _names("sky130A", PLANNED)
        part = estimate_part_pb2.EstimatePart
        planned = estimates.load(pdk, [column], estimates.listed(PLANNED), part)
        files = runfiles.Create()
        assert files is not None
        part_path = files.Rlocation(
            own_path(f"pdks/sky130A/sky130A_{column}_read.binpb")
        )
        descriptor_path = files.Rlocation(own_path("pdks/sky130A/sky130A.binpb"))
        assert part_path is not None and descriptor_path is not None
        for declined, overrides in (
            ([column], {}),
            ([], {column: 0.25}),
        ):
            with self.subTest(declined=declined, overrides=overrides):
                taken = planned_estimates.take(
                    pdk.descriptor, planned, [], declined, overrides
                )
                with tempfile.TemporaryDirectory() as directory:
                    out = Path(directory) / "answers.binpb"
                    given = Path(directory) / "planned_estimates.binpb"
                    given.write_bytes(
                        taken_estimates.message(declined, overrides).SerializeToString()
                    )
                    self.assertEqual(
                        answers.main(
                            [
                                f"--descriptor={descriptor_path}",
                                f"--planned={part_path}",
                                f"--taken-estimates={given}",
                                f"--out={out}",
                            ]
                        ),
                        0,
                    )
                    got = descriptor_answers.read(out)
                _same(self, got.filled.answers, taken.filled.answers)
                self.assertEqual(
                    _records(got.filled.fills), _records(taken.filled.fills)
                )
                self.assertEqual(dict(got.deratings), dict(taken.deratings))
                self.assertEqual(dict(got.declined), dict(taken.declined))
                if declined:
                    self.assertEqual(got.filled.fills, ())
                    self.assertEqual(dict(got.declined), {column: (125.0,)})
                    self.assertEqual(dict(got.deratings), {})
                else:
                    self.assertEqual(dict(got.deratings), {column: 0.374})

    def test_a_block_that_takes_none_has_the_pdks_bytes(self) -> None:
        """A block that takes no estimate that the pool's planning reads,
        its extraction's file of them empty, as every block without an
        exceptions file has it, compiles answers whose bytes are the PDK's
        own file's, so that its pools read the same answers as before it
        compiled its own (ledare/ledare.bzl, `_planned_answers`)."""
        pdk = "sky130A"
        (column,) = _names(pdk, PLANNED)
        files = runfiles.Create()
        assert files is not None
        part_path = files.Rlocation(own_path(f"pdks/{pdk}/{pdk}_{column}_read.binpb"))
        descriptor_path = files.Rlocation(own_path(f"pdks/{pdk}/{pdk}.binpb"))
        assert part_path is not None and descriptor_path is not None
        with tempfile.TemporaryDirectory() as directory:
            given = Path(directory) / "planned_estimates.binpb"
            given.write_bytes(b"")
            out = Path(directory) / "answers.binpb"
            self.assertEqual(
                answers.main(
                    [
                        f"--descriptor={descriptor_path}",
                        f"--planned={part_path}",
                        f"--taken-estimates={given}",
                        f"--out={out}",
                    ]
                ),
                0,
            )
            self.assertEqual(out.read_bytes(), _file(pdk, "pool").read_bytes())

    def test_the_catalogue_takes_no_planned_column(self) -> None:
        """The catalogue's readers read no column that the pool's planning
        reads, so the program refuses one, or a block's taking of one,
        beside the sign-off file."""
        files = runfiles.Create()
        assert files is not None
        descriptor_path = files.Rlocation(own_path("pdks/sky130A/sky130A.binpb"))
        signoff_path = files.Rlocation(own_path("pdks/sky130A/sky130A_signoff.binpb"))
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(ValueError, "the descriptor's answers'"):
                answers.main(
                    [
                        f"--descriptor={descriptor_path}",
                        f"--signoff={signoff_path}",
                        f"--taken-estimates={Path(directory) / 'taken.binpb'}",
                        f"--out={Path(directory) / 'answers.binpb'}",
                    ]
                )

    def test_an_estimate_part_with_a_catalogue_field_is_refused(self) -> None:
        """An estimate that fills a hazard of the sign-off file, read as the
        part that a program without it reads, is refused, as its loader
        refuses it, rather than dropped."""
        files = runfiles.Create()
        assert files is not None
        descriptor_path = files.Rlocation(own_path("pdks/sky130A/sky130A.binpb"))
        part_path = files.Rlocation(
            own_path("pdks/sky130A/sky130A_estimated_well_bias_read.binpb")
        )
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(
                ValueError,
                "sky130A's estimate estimated_well_bias has fields that a "
                "EstimatePart doesn't carry",
            ):
                answers.main(
                    [
                        f"--descriptor={descriptor_path}",
                        f"--estimate={part_path}",
                        f"--out={Path(directory) / 'answers.binpb'}",
                    ]
                )


if __name__ == "__main__":
    unittest.main()
