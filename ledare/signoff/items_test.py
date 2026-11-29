# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of how an item names a device (items.py), the crate's, against
the f-string that items.py was, on names made up for them."""

from __future__ import annotations

import random
import unittest
from collections.abc import Iterator, Sequence

from ledare.signoff import items


def _formatted(instances: Sequence[str], name: str) -> str:
    """The name as items.py formatted it before the crate."""
    return f"{'/'.join(instances)}:{name}" if instances else name


class DeviceTest(unittest.TestCase):
    def test_the_blocks_device_and_a_placed_blocks(self) -> None:
        self.assertEqual(items.device((), "M3"), "M3")
        self.assertEqual(items.device(["X1"], "M3"), "X1:M3")
        self.assertEqual(items.device(("X1", "X3"), "M3"), "X1/X3:M3")

    def test_as_items_py_formatted_them(self) -> None:
        """On random paths of names of every plane, empty names among
        them, as lists and tuples."""
        rng = random.Random(14)
        alphabet = ["a", "X", "1", "/", ":", "", "é", "☃", "\U0001f600", "\x00"]

        def word() -> str:
            return "".join(rng.choice(alphabet) for _ in range(rng.randrange(4)))

        for _ in range(2000):
            instances = [word() for _ in range(rng.randrange(4))]
            name = word()
            shape = tuple(instances) if rng.random() < 0.5 else instances
            self.assertEqual(items.device(shape, name), _formatted(instances, name))

    def test_an_instance_that_isnt_a_str_raises_as_the_join_did(self) -> None:
        with self.assertRaises(TypeError) as new:
            items.device(["X1", 3], "M3")  # ty: ignore[invalid-argument-type]
        with self.assertRaises(TypeError) as old:
            _formatted(["X1", 3], "M3")  # ty: ignore[invalid-argument-type]
        self.assertEqual(str(new.exception), str(old.exception))

    def test_what_isnt_a_str_of_utf_8_is_formatted_as_it_was(self) -> None:
        """A lone surrogate, which no UTF-8 holds, a name of another type,
        and a name that no instance places, the name itself."""
        for instances, name in (
            (["X1"], "\ud800"),
            (["X\udfff", "X2"], "M1"),
            (["X1"], 3),
            ([], 3),
            ((), "\ud800"),
        ):
            with self.subTest(instances=instances, name=name):
                new = items.device(instances, name)  # ty: ignore[invalid-argument-type]
                old = _formatted(instances, name)  # ty: ignore[invalid-argument-type]
                self.assertEqual((type(new), new), (type(old), old))
        name = object()
        self.assertIs(items.device((), name), name)  # ty: ignore[invalid-argument-type]

    def test_a_subclass_runs_its_own_code_as_it_did(self) -> None:
        """A str whose format is its own, and a list whose truth is, which
        is never iterated where it is false, as the f-string never iterated
        it."""

        class Formatted(str):
            def __format__(self, spec: str) -> str:
                return "formatted"

        iterated: list[bool] = []

        class Untrue(list[str]):
            def __bool__(self) -> bool:
                return False

            def __iter__(self) -> Iterator[str]:
                iterated.append(True)
                return super().__iter__()

        for instances, name in (
            (["X"], Formatted("literal")),
            (Untrue(["X"]), "M"),
            (("X", Formatted("Y")), "M"),
        ):
            with self.subTest(instances=instances, name=name):
                self.assertEqual(
                    items.device(instances, name), _formatted(instances, name)
                )
        self.assertEqual(items.device(["X"], Formatted("literal")), "X:formatted")
        self.assertEqual(items.device(Untrue(["X"]), "M"), "M")
        self.assertEqual(iterated, [])


if __name__ == "__main__":
    unittest.main()
