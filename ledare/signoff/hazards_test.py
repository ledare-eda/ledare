# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the catalogue's hazards (hazards.py): the crate's, from the
catalogue's descriptor, are those that Python's reflection finds, as
hazards.py found them; and the answers as the crates read them."""

from __future__ import annotations

import unittest

from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.signoff import hazards


def _reflected() -> list[str]:
    """The hazards as hazards.py found them before the crate: each field of
    the catalogue whose message has a oneof `answer`, in its order."""
    catalogue = signoff_pb2.Signoff.DESCRIPTOR
    assert catalogue is not None
    return [
        field.name
        for field in catalogue.fields
        if field.message_type is not None
        and "answer" in field.message_type.oneofs_by_name
    ]


class HazardsTest(unittest.TestCase):
    def test_the_hazards_are_pythons_reflections(self) -> None:
        answers = signoff_pb2.Signoff()
        answers.aging.unchecked.reason = "toy"
        found = list(hazards.hazards(answers))
        self.assertEqual([name for name, _ in found], _reflected())
        self.assertEqual(dict(found)["aging"], answers.aging)
        self.assertIsNone(dict(found)["antenna"])

    def test_another_message_raises_as_the_reflection_did(self) -> None:
        """Of another message, the ValueError of its first hazard's
        `HasField`, and of what isn't a message, the AttributeError, as the
        reflection raised them before the crate."""
        catalogue = signoff_pb2.Signoff.DESCRIPTOR
        assert catalogue is not None
        first = _reflected()[0]
        for wrong, error in (
            (pdk_pb2.Pdk(), ValueError),
            (None, AttributeError),
            ("antenna", AttributeError),
        ):
            with self.subTest(wrong=wrong):
                with self.assertRaises(error) as answered:
                    next(hazards.hazards(wrong))  # ty: ignore[invalid-argument-type]
                with self.assertRaises(error) as reflected:
                    wrong.HasField(first)  # ty: ignore[unresolved-attribute]
                self.assertEqual(str(answered.exception), str(reflected.exception))


if __name__ == "__main__":
    unittest.main()
