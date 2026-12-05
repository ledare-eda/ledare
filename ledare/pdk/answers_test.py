# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The files that answers.py fills from a PDK package's estimates, as their
actions wrote them: each PDK's layout pools' answers, the fill that the pools'
planning made in its processes before, and its sign-off tool's configuration,
its own filled from the estimates of its hazards, each read back with its
fills in their order; a block's decline and override of a column that the
pool's planning reads, as its planning took them; and what the action's
program refuses."""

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
    list_pb2,
    planned_estimates,
    signoff_tool_pb2,
)
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path

_PDKS = ("gf180mcuD", "sky130A")


def _names(
    pdk: str, fields: tuple[str, ...] | None, *, planned_only: bool = False
) -> list[str]:
    """The names of `pdk`'s sign-off estimates matching `fields`, in order."""
    entries = pdk_testing.pdk_list(pdk).estimates
    return sorted(
        entry.name
        for entry in entries
        if entry.fills == list_pb2.ESTIMATE_FILLS_SIGNOFF
        and (fields is None or entry.answers in fields)
        and (not planned_only or entry.plans)
    )


def _located(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(own_path(name))
    assert found is not None, name
    return Path(found)


def _file(pdk: str, name: str) -> Path:
    return _located(f"pdks/{pdk}/{pdk}_{name}_answers.binpb")


def _records(fills: Sequence[check_estimates.Fill]) -> list[bytes]:
    return [fill.words(0).SerializeToString(deterministic=True) for fill in fills]


def _same(case: unittest.TestCase, found: Message, expected: Message) -> None:
    case.assertEqual(
        found.SerializeToString(deterministic=True),
        expected.SerializeToString(deterministic=True),
    )


class AnswersTest(unittest.TestCase):
    def test_the_pools_answers_are_the_fill_of_their_planning(self) -> None:
        """Each PDK's pools' answers hold what the pools' planning filled in
        its processes: the descriptor's answers filled from the estimates
        that the planning reads, as no block takes one, and their fills in
        their order, holding nothing."""
        for pdk_name in _PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name):
                columns = _names(pdk_name, None, planned_only=True)
                part = estimate_part_pb2.EstimatePart
                taken = planned_estimates.take(
                    pdk.descriptor, estimates.load(pdk, columns, part), []
                )
                got = descriptor_answers.read(_file(pdk_name, "pool"))
                _same(self, got.filled.answers, taken.filled.answers)
                self.assertEqual(
                    _records(got.filled.fills), _records(taken.filled.fills)
                )
                self.assertEqual(dict(got.deratings), dict(taken.deratings))
                self.assertEqual(dict(got.declined), {})

    def test_the_sign_off_tools_configuration_is_its_own_filled(self) -> None:
        """Each PDK's sign-off tool's configuration is its own file filled
        from the estimates of the hazards whose estimates fill it
        (`check_estimates.SIGNOFF_ANSWERS`), each from its library, with the
        fill's records in its `fills`, in the fill's order."""
        for pdk_name in _PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name):
                own = signoff_tool_pb2.SignoffToolConfig.FromString(
                    _located(
                        f"pdks/{pdk_name}/signoff_tool_config_own.binpb"
                    ).read_bytes()
                )
                expected = check_estimates.filled(
                    own,
                    estimates.load(
                        pdk,
                        _names(pdk_name, check_estimates.SIGNOFF_ANSWERS),
                        estimates_pb2.PdkEstimate,
                    ),
                )
                found = signoff_tool_pb2.SignoffToolConfig.FromString(
                    _located(f"pdks/{pdk_name}/signoff_tool_config.binpb").read_bytes()
                )
                kept = signoff_tool_pb2.SignoffToolConfig()
                kept.CopyFrom(found)
                del kept.fills[:]
                _same(self, kept, expected.answers)
                self.assertEqual(
                    [f.SerializeToString(deterministic=True) for f in found.fills],
                    _records(expected.fills),
                )

    def test_the_fills_keep_their_order_and_words(self) -> None:
        """sky130A's sign-off tool's configuration names each estimate that
        fills it, in the order of the fill, with the words that a report
        keeps; a fill read back has the words of the one made, held or
        not, and is the same as another read back, but not as the one made,
        which holds its estimate's figures too (check_estimates.Fill)."""
        pdk = pdk_testing.load("sky130A")
        found = signoff_tool_pb2.SignoffToolConfig.FromString(
            _located("pdks/sky130A/signoff_tool_config.binpb").read_bytes()
        )
        self.assertEqual(
            [fill.estimate for fill in found.fills],
            [
                "estimated_mos_capacitor_area",
                "estimated_speed_critical_fanout",
                "estimated_tap_contacts",
                "estimated_well_bias",
            ],
        )
        own = signoff_tool_pb2.SignoffToolConfig.FromString(
            _located("pdks/sky130A/signoff_tool_config_own.binpb").read_bytes()
        )
        made = check_estimates.filled(
            own,
            estimates.load(pdk, ["estimated_well_bias"], estimates_pb2.PdkEstimate),
        )
        (fill,) = made.fills
        back = check_estimates.Fill.of(fill.record)
        again = check_estimates.Fill.of(fill.record)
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
        (column,) = _names("sky130A", None, planned_only=True)
        part = estimate_part_pb2.EstimatePart
        planned = estimates.load(pdk, [column], part)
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
        (column,) = _names(pdk, None, planned_only=True)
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

    def test_each_fill_reads_its_own_estimates_alone(self) -> None:
        """The sign-off tool's configuration is filled from the estimates
        of its own hazards alone, so the program refuses a column that the
        pools' planning reads, or a block's taking of one, beside it."""
        descriptor_path = _located("pdks/sky130A/sky130A.binpb")
        config_path = _located("pdks/sky130A/signoff_tool_config_own.binpb")
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(ValueError, "the pools' answers'"):
                answers.main(
                    [
                        f"--descriptor={descriptor_path}",
                        f"--signoff-tool={config_path}",
                        f"--taken-estimates={Path(directory) / 'taken.binpb'}",
                        f"--out={Path(directory) / 'answers.binpb'}",
                    ]
                )

    def test_an_estimate_part_with_a_hazards_field_is_refused(self) -> None:
        """An estimate that fills a hazard beside the descriptor's, read as
        the part that the pools' answers read, is refused, as its loader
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
                        f"--planned={part_path}",
                        f"--out={Path(directory) / 'answers.binpb'}",
                    ]
                )


if __name__ == "__main__":
    unittest.main()
