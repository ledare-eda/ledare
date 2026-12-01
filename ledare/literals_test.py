# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests literals.py, Ledare's literals in Python, the crate's through
`ledare._literals`: a name's quoting is the rule's, character by
character, and reads back as a Python literal of the same str, as the
callers that read a KeyError's key back need (signoff/programs.py,
layout/drawers/diagram_drawer.py); and a value is written as a message
writes it, a list's items read as Python's repr reads them."""

from __future__ import annotations

import ast
import unittest

from ledare.literals import quoted, spelled

# The characters that a backslash escapes by a letter of their own.
_ESCAPED = {"\\": "\\\\", "'": "\\'", "\n": "\\n", "\r": "\\r", "\t": "\\t"}


def _rule(text: str) -> str:
    """`text` quoted by the rule, as decisions/layout_library.md states it:
    the test's oracle."""
    return (
        "'"
        + "".join(
            _ESCAPED.get(c)
            or (f"\\x{ord(c):02x}" if ord(c) < 0x20 or c == "\x7f" else c)
            for c in text
        )
        + "'"
    )


def _characters() -> list[str]:
    """Every Unicode scalar value: every character but the surrogates,
    which no str of Rust's holds."""
    return [chr(c) for c in range(0x110000) if not 0xD800 <= c < 0xE000]


class _Grows:
    """An item whose repr appends 7 to its list, the first time."""

    def __init__(self, into: list[object]) -> None:
        self.into = into
        self.grown = False

    def __repr__(self) -> str:
        if not self.grown:
            self.grown = True
            self.into.append(7)
        return "g"


class _Shrinks:
    """An item whose repr takes its list's last item away, the first
    time."""

    def __init__(self, into: list[object]) -> None:
        self.into = into
        self.shrunk = False

    def __repr__(self) -> str:
        if not self.shrunk:
            self.shrunk = True
            self.into.pop()
        return "s"


class LiteralsTest(unittest.TestCase):
    def test_the_quoting_is_the_rules_and_reads_back(self) -> None:
        wrong = []
        for c in _characters():
            for text in (c, f"a{c}b", c + c):
                if quoted(text) != _rule(text):
                    wrong.append(("rule", text))
                elif ast.literal_eval(quoted(text)) != text:
                    wrong.append(("read back", text))
        self.assertEqual(wrong, [])

    def test_a_name_is_quoted_by_the_rule(self) -> None:
        for text, written in (
            ("m9", "'m9'"),
            ("", "''"),
            ("it's", "'it\\'s'"),
            ("'\"", "'\\'\"'"),
            ("a\\b\n\t\x01", "'a\\\\b\\n\\t\\x01'"),
            ("µm", "'µm'"),
            ("\x85\xa0\u200b\u2028", "'\x85\xa0\u200b\u2028'"),
            ("\r\x00\x1b\x1f \x7f", "'\\r\\x00\\x1b\\x1f \\x7f'"),
        ):
            self.assertEqual(quoted(text), written, text)

    def test_a_lone_surrogate_is_no_name_to_quote(self) -> None:
        # No Rust str holds it, nor valid UTF-8: quoting it raises, and a
        # message writes it by Python's repr.
        with self.assertRaises(UnicodeEncodeError):
            quoted("a\ud800")
        self.assertEqual(spelled("a\ud800"), "'a\\ud800'")

    def test_a_value_is_spelled_as_a_message_writes_it(self) -> None:
        cyclic: list[object] = []
        cyclic.append(cyclic)
        held: list[object] = []
        twice = (held, held)

        class Text(str):
            pass

        for value, written in (
            ("it's", "'it\\'s'"),
            (("a", "it's"), "('a', 'it\\'s')"),
            (("a",), "('a',)"),
            ((), "()"),
            ([], "[]"),
            (["a", 1], "['a', 1]"),
            ((("a", "b"), ("c",)), "(('a', 'b'), ('c',))"),
            (cyclic, "[[...]]"),
            (twice, "([], [])"),
            (1, "1"),
            (2.5, "2.5"),
            (1e-05, "1e-05"),
            (None, "None"),
            (True, "True"),
            (Text("it's"), '"it\'s"'),
            ({"a": 1}, "{'a': 1}"),
        ):
            self.assertEqual(spelled(value), written, repr(value))

    def test_a_lists_items_are_read_as_pythons_repr_reads_them(self) -> None:
        for made, written in ((_Grows, "[g, 1, 'a', 7]"), (_Shrinks, "[s, 1]")):

            def twin() -> list[object]:
                value: list[object] = []
                value.extend([made(value), 1, "a"])
                return value

            self.assertEqual(spelled(twin()), written, made)
            self.assertEqual(repr(twin()), written, made)

    def test_a_deep_value_is_written_by_pythons_repr_past_100(self) -> None:
        for depth, written in (
            (100, "[" * 100 + "'it\\'s'" + "]" * 100),
            (101, "[" * 100 + '["it\'s"]' + "]" * 100),
        ):
            value: object = "it's"
            for _ in range(depth):
                value = [value]
            self.assertEqual(spelled(value), written, depth)
        deep: list[object] = []
        for _ in range(100_000):
            deep = [deep]
        with self.assertRaises(RecursionError):
            spelled(deep)


if __name__ == "__main__":
    unittest.main()
