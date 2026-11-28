"""The rows' placement in Rust, ledare.layout.rows._placement
(placement_extension.rs), imported as a layout's program would import it,
beside the layout's core (ledare.layout._core): names cross it both ways;
and the crate reads Python's text as the hermetic interpreter does, its
repr, its whitespace and its regular expressions' words, over every
character, so that an upgrade of either that changes one fails here."""

import re
import sys
import unittest

from ledare.layout import _core
from ledare.layout.rows import _placement


class PlacementExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(
            _placement.__file__.endswith("ledare/layout/rows/_placement.so")
        )

    def test_names_cross_both_ways(self) -> None:
        """A name crosses into the crate and back as it was, through the
        placement's own call that places a message where its row was
        declared (`declarations.located`)."""
        for name in ("M1", "tail", "Mµ", ""):
            with self.subTest(name=name):
                self.assertEqual(_placement.located(None, name), name)
                self.assertEqual(
                    _placement.located("ota_layout.py:31", name),
                    f"ota_layout.py:31: {name}",
                )

    def test_both_extensions_run_in_one_process(self) -> None:
        """Each is a library of its own, and no Rust value crosses between
        them."""
        self.assertEqual(_core.node_layers(), ["diff", "tap", "poly"])
        self.assertEqual(_placement.located(None, "M1"), "M1")
        self.assertIn("ledare.layout._core", sys.modules)
        self.assertIn("ledare.layout.rows._placement", sys.modules)


class TextTest(unittest.TestCase):
    """Python's text as the rows' crate reads it (rows/text.rs, and
    python_format.rs's repr), for each character but the surrogates, which
    no str of Rust's holds."""

    @staticmethod
    def characters() -> list[str]:
        return [chr(c) for c in range(0x110000) if not 0xD800 <= c < 0xE000]

    def test_repr_is_pythons(self) -> None:
        wrong = [c for c in self.characters() if _placement.repr(c) != repr(c)]
        self.assertEqual(wrong, [])
        self.assertEqual(_placement.repr('it\'s "µ"\n'), repr('it\'s "µ"\n'))

    def test_words_are_pythons(self) -> None:
        word = re.compile(r"\w")
        wrong = [
            c
            for c in self.characters()
            if _placement.words(c) != bool(word.fullmatch(c))
        ]
        self.assertEqual(wrong, [])
        self.assertFalse(_placement.words(""))

    def test_whitespace_is_pythons(self) -> None:
        wrong = [
            c
            for c in self.characters()
            if _placement.split(f"a{c}b") != f"a{c}b".split()
        ]
        self.assertEqual(wrong, [])


if __name__ == "__main__":
    unittest.main()
