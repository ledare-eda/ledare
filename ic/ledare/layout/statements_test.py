"""Tests statements.py's checks through `_core` where a value's type, a
statement's class or the shares' arithmetic could make them answer
otherwise than the Python did before the crate `statements` took them
(statements_oracle.py): a cyclic or a deeply nested field; a set, a dict,
a range and a generator, read in Python's order and as often as it read
them; a str's subclass, which keeps its repr, and a str that doesn't encode
to UTF-8; a value whose repr or format the check never needs, or raises; a
subclass of a statement and a class of a statement's name; the
cross-checks' comparisons of tuples, lists and sets, and of a net in a
spacing's side; the shares of no gate area and of no member; a PDK of no
metals; and the gates' own rectangles. statements_messages_test holds every
kind to the Python on every combination of values."""

from __future__ import annotations

import enum
import unittest
from collections.abc import Callable, Iterator
from dataclasses import dataclass
from typing import Any, cast

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import layout, statements_messages, statements_oracle
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.statements import (
    Alike,
    Cleared,
    CutChoices,
    Ordered,
    SameMetal,
    Shielded,
    SingleCuts,
    Spaced,
    Stated,
    Widened,
    block_width_problem,
    covered_area,
    gates,
    layers_problem,
    shares,
    sized_layers,
    spaced_from_shield,
    stated_problem,
    unequal_shares,
    widened,
    width_problem,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2


class _Mode(enum.StrEnum):
    AUTO = "auto"
    BAD = "bad"


def _answer(check: Callable[[], object]) -> tuple[object, ...]:
    """What `check` gives: its answer, or its exception's class and words."""
    try:
        return ("answered", check())
    except Exception as error:
        return ("raised", type(error).__name__, str(error))


class _Nets:
    """Nets whose iteration raises from its second time on, as a field
    read twice would show."""

    def __init__(self, nets: tuple[str, ...] = ("a",), fails: int = 1) -> None:
        self.nets, self.fails, self.read = nets, fails, 0

    def __iter__(self) -> Iterator[str]:
        self.read += 1
        if self.read > self.fails:
            raise RuntimeError("read again")
        return iter(self.nets)


class _W(Widened):
    def __str__(self) -> str:
        return "w"


class _Gap(tuple[str, ...]):
    """A gap of two rows by `len`, which its iteration gives three of."""

    def __iter__(self) -> Iterator[str]:
        return iter(("a", "b", "c"))


class _Counted(tuple[str, ...]):
    """A gap whose iteration gives its rows three times, and then raises:
    as many times as the Python read it."""

    reads = 0

    def __iter__(self) -> Iterator[str]:
        self.reads += 1
        if self.reads > 3:
            raise RuntimeError("read a fourth time")
        return super().__iter__()


class _Same(str):
    """A name equal to every other, of one hash."""

    def __eq__(self, other: object) -> bool:
        return True

    def __hash__(self) -> int:
        return 0


class _Like(str):
    """A name equal to "x" too, as well as to its own, of the hash of
    "x"."""

    def __eq__(self, other: object) -> bool:
        return str.__eq__(self, other) is True or other == "x"

    def __hash__(self) -> int:
        return hash("x")


class _Unstripped(str):
    """A name that its own `strip` empties."""

    def strip(self, chars: str | None = None) -> str:
        return ""


class _Spaces(str):
    """A name that its own `isspace` finds blank."""

    def isspace(self) -> bool:
        return True


class _Twice:
    """Vias whose first iteration gives two names, and whose count and
    second iteration give an int, which no name is."""

    def __init__(self) -> None:
        self.read = 0

    def __iter__(self) -> Iterator[object]:
        self.read += 1
        return iter(("v", "w") if self.read == 1 else (1, 1))

    def count(self, item: object) -> int:
        return 2


@dataclass(frozen=True)
class _WidenedSpacing(Widened, Spaced):
    """Both a width and a spacing, which a check of widths reads as a
    width."""


class StatedProblemTest(unittest.TestCase):
    def assert_as_before(self, made: Callable[[], Stated]) -> tuple[object, ...]:
        """The check of the statement that `made` makes answers, or raises,
        as the Python's did, each of its own statement; its answer."""
        found = _answer(lambda: stated_problem(made()))
        self.assertEqual(
            found, _answer(lambda: statements_oracle.stated_problem(made()))
        )
        return found

    def test_a_field_read_once_by_the_python_is_read_once(self) -> None:
        # The typed record is made of what the check read: nets read a
        # second time would raise.
        self.assertEqual(
            self.assert_as_before(lambda: _W(cast(Any, _Nets()), 600)), ("answered", "")
        )
        # What a read raises raises as itself, never refused instead.
        found = self.assert_as_before(lambda: _W(cast(Any, _Nets(fails=0)), 600))
        self.assertEqual(found, ("raised", "RuntimeError", "read again"))

    def test_a_gap_is_measured_by_its_len_and_read_by_its_iteration(self) -> None:
        # As the Python: two rows by `len`, and names, three of them, as
        # its iteration gives them.
        gap = _Gap(("a", "b"))
        self.assertEqual(len(gap), 2)
        self.assertEqual(
            self.assert_as_before(lambda: Alike((cast(Any, gap), ("c", "d")), "why")),
            ("answered", ""),
        )
        # Named twice, a gap unpacks to its rows as its iteration gives
        # them, which raises where it gives three.
        twice = (cast(Any, gap), cast(Any, _Gap(("a", "b"))))
        found = self.assert_as_before(lambda: Alike(twice, "why"))
        self.assertEqual(
            found, ("raised", "ValueError", "too many values to unpack (expected 2)")
        )
        # Its record would read it again: it types to none, which no check
        # of others reads (proposals/lowering_in_rust.md, Exactness).
        with self.assertRaises(ValueError):
            statements_messages.message_of(Alike((cast(Any, gap), ("c", "d")), "why"))

    def test_an_orders_layers_raise_as_they_raise(self) -> None:
        # The Python's check doesn't read an order's layers, which its
        # message reads (a restriction, decisions/authored_routing.md): read
        # once, what reading them raises raises as itself, the TypeError of
        # layers that aren't iterable as the Python's message raised it.
        for layers, raised in (
            (_Nets(fails=0), ("RuntimeError", "read again")),
            (None, ("TypeError", "'NoneType' object is not iterable")),
        ):
            with self.subTest(raised=raised):
                made = Ordered("a", "b", "below", cast(Any, layers))
                self.assertEqual(statements_oracle.stated_problem(made), "")
                self.assertEqual(
                    _answer(lambda: stated_problem(made)), ("raised", *raised)
                )
        self.assertEqual(
            _answer(
                lambda: statements_messages.message_of(
                    Ordered("a", "b", "below", cast(Any, None))
                )
            ),
            ("raised", "TypeError", "'NoneType' object is not iterable"),
        )
        # Read once, the record holds what that reading gave.
        layers = _Nets(("m2",))
        self.assertEqual(
            stated_problem(Ordered("a", "b", "below", cast(Any, layers))), ""
        )
        self.assertEqual(layers.read, 1)

    def test_a_named_twice_gap_is_unpacked_once_after_its_set(self) -> None:
        # Validation reads each gap once, `count`, the set and `sorted`
        # don't, and the words unpack each gap of the set once: three
        # readings of a gap named twice, the fourth of which would raise.
        def made() -> Stated:
            gap = _Counted(("a", "b"))
            return Alike((cast(Any, gap), cast(Any, gap)), "why")

        found = self.assert_as_before(made)
        self.assertEqual(
            found,
            (
                "answered",
                "alike(('a', 'b'), ('a', 'b'), why='why'): names a to b twice",
            ),
        )

    def test_names_twice_are_found_by_pythons_count_set_and_sort(self) -> None:
        # `count`, the set and `sorted` are Python's, by the items' own `==`
        # and hash.
        for made in (
            lambda: SingleCuts(("n",), "why", (cast(str, _Same("v")), _Same("w"))),
            lambda: Cleared((cast(str, _Same("p")), _Same("q"))),
            lambda: SameMetal((cast(str, _Same("M1")), _Same("M2")), "none"),
            lambda: Spaced((cast(str, _Like("a")),), ("x",), 2),
        ):
            with self.subTest(statement=repr(made())):
                self.assertNotEqual(self.assert_as_before(made), ("answered", ""))
        # The names that a second iteration gives are joined as Python's
        # `join` joins them: no name, a TypeError.
        found = self.assert_as_before(
            lambda: SingleCuts(("n",), "why", cast(Any, _Twice()))
        )
        self.assertEqual(
            found,
            (
                "raised",
                "TypeError",
                "sequence item 0: expected str instance, int found",
            ),
        )

    def test_a_strs_subclass_is_a_name_by_its_own_methods(self) -> None:
        # Its own `strip`, `isspace` and `==`, where the Python called them.
        for made, words in (
            (
                lambda: Ordered(_Unstripped("a"), "b", "below"),
                "name two objects of the routing",
            ),
            (lambda: Shielded(_Spaces("a"), "vss"), "name the net to shield"),
            (
                lambda: Shielded(_Same("a"), "vss"),
                "a net can't shield itself; choose a supply or ground",
            ),
            (lambda: Ordered(_Same("a"), "b", "below"), "names a twice"),
        ):
            with self.subTest(words=words):
                found = self.assert_as_before(made)
                self.assertEqual(found[0], "answered")
                self.assertTrue(cast(str, found[1]).endswith(words))

    def test_a_cyclic_or_deep_field_is_read_as_python_reads_it(self) -> None:
        cyclic: list[object] = []
        cyclic.append(cyclic)
        words = (
            'width("a", [[...]]): [[...]]: a width is a whole number of nm, more than 0'
        )
        self.assertEqual(
            self.assert_as_before(lambda: Widened(("a",), cast(int, cyclic))),
            ("answered", words),
        )
        self.assert_as_before(lambda: Widened(cast(Any, cyclic), 600))
        # The public constructor refuses it in the check's words.
        with self.assertRaises(LayoutError) as refused:
            layout.width("a", cast(int, cyclic))
        self.assertEqual(str(refused.exception), words)
        # Nested past what repr writes, nothing overflows the stack: repr
        # raises its RecursionError, as the Python's did.
        deep: list[object] = []
        for _ in range(100_000):
            deep = [deep]
        found = self.assert_as_before(lambda: Widened(("a",), cast(int, deep)))
        self.assertEqual(found[:2], ("raised", "RecursionError"))
        self.assert_as_before(lambda: Widened(cast(Any, deep), 600))

    def test_any_iterable_is_read_in_its_order_as_often_as_python_read_it(
        self,
    ) -> None:
        for made, expected in (
            (lambda: Widened(cast(Any, {"a"}), 600), ""),
            (lambda: Widened(("a",), 600, cast(Any, set())), ""),
            (lambda: Widened(cast(Any, {"a": 1, "b": 2}), 600, cast(Any, {"m2"})), ""),
            (lambda: Widened(cast(Any, range(2)), 600), None),
            (lambda: Spaced(cast(Any, iter(("a",))), cast(Any, ["b"]), 2), ""),
            # The generator's names are read once, by the name check, so
            # that the twice check, as the Python's, finds none.
            (lambda: SingleCuts(("n",), "why", cast(Any, iter(("v", "v")))), ""),
            # A set has no `count`, which the twice check calls.
            (lambda: SingleCuts(("n",), "why", cast(Any, {"v"})), None),
        ):
            found = self.assert_as_before(made)
            if expected is not None:
                self.assertEqual(found, ("answered", expected))
        self.assertEqual(
            _answer(lambda: width_problem(cast(Any, {"a"}), 600)), ("answered", "")
        )
        self.assertEqual(
            _answer(
                lambda: stated_problem(SingleCuts(("n",), "why", cast(Any, {"v"})))
            ),
            ("raised", "AttributeError", "'set' object has no attribute 'count'"),
        )

    def test_a_strs_subclass_keeps_its_repr_and_a_str_that_doesnt_encode_is_written_by_its_repr(
        self,
    ) -> None:
        found = self.assert_as_before(lambda: CutChoices(_Mode.BAD))
        self.assertEqual(
            found,
            (
                "answered",
                "cut_choices(<_Mode.BAD: 'bad'>): \"auto\", one cut or two along "
                'either axis, or "heuristic", one cut or two along the wires\' axis',
            ),
        )
        self.assertEqual(
            self.assert_as_before(lambda: CutChoices(_Mode.AUTO)), ("answered", "")
        )
        # Of no type that the checks take, a str that doesn't encode is a
        # word of no set, written by its repr, and the text is Python's.
        found = self.assert_as_before(lambda: CutChoices("\ud800"))
        self.assertEqual(found[0], "answered")
        self.assertIn("cut_choices('\\ud800'): ", cast(str, found[1]))
        # Nor is it a name, which the Python took it for: a restriction.
        self.assertEqual(
            _answer(lambda: stated_problem(Shielded("\ud800", "vss"))),
            ("answered", 'shield("\ud800", by="vss"): name the net to shield'),
        )
        self.assertEqual(
            statements_oracle.stated_problem(Shielded("\ud800", "vss")), ""
        )

    def test_a_value_is_read_only_where_python_read_it(self) -> None:
        class OddWidth:
            def __repr__(self) -> str:
                return "OddWidth"

            def __format__(self, spec: str) -> str:
                raise RuntimeError("format was never needed")

        class Unwritten:
            def __repr__(self) -> str:
                raise KeyError("its repr raises")

        found = self.assert_as_before(lambda: widened("a", cast(int, OddWidth())))
        self.assertEqual(
            found,
            (
                "answered",
                'width("a", OddWidth): OddWidth: a width is a whole number of nm, more '
                "than 0",
            ),
        )
        found = self.assert_as_before(lambda: Widened(("a",), cast(int, Unwritten())))
        self.assertEqual(found, ("raised", "KeyError", "'its repr raises'"))

    def test_a_statement_is_of_the_kind_that_its_class_is_an_instance_of(
        self,
    ) -> None:
        class Custom(Widened):
            pass

        class Told(Widened):
            def __str__(self) -> str:
                return "told"

        def unrelated() -> object:
            # Of a statement's class's name and fields, of no statement's
            # class: no statement.
            fields = {"nets": ("a",), "nm": 600, "layers": ()}
            return type("Widened", (), fields)()

        self.assertEqual(
            self.assert_as_before(lambda: Custom(("a",), 600)), ("answered", "")
        )
        self.assertEqual(
            self.assert_as_before(lambda: Told(("a",), 0)),
            ("answered", "told: 0: a width is a whole number of nm, more than 0"),
        )
        for made in (unrelated, object):
            found = self.assert_as_before(cast(Callable[[], Stated], made))
            self.assertEqual(found[:2], ("raised", "AttributeError"))


class CrossChecksTest(unittest.TestCase):
    """The checks of a statement against others compare their values as
    Python does."""

    def test_a_statement_that_a_check_reads_raises_as_it_raises(self) -> None:
        # A width of other nm, whose nets raise where they are read, raises
        # as the Python's check of a width against it did; a statement of
        # another kind, which the check doesn't read, isn't read.
        tech = Tech(pdk_lib.load("sky130A"))
        a = widened("a", 600)
        for other in (
            Widened(cast(Any, _Nets(fails=0)), 800),
            SingleCuts(cast(Any, _Nets(fails=0)), "why"),
        ):
            with self.subTest(other=type(other).__name__):
                self.assertEqual(
                    _answer(
                        lambda: block_width_problem(tech, a, [a, other], {"a"}, "b")
                    ),
                    _answer(
                        lambda: statements_oracle.block_width_problem(
                            tech, a, [a, other], {"a"}, "b"
                        )
                    ),
                )

    def test_a_check_reads_a_statement_of_the_kind_that_it_asks_for(self) -> None:
        # A width that is a spacing too is a width to the check of widths,
        # as its `isinstance` finds it, though its own check is a spacing's.
        tech = Tech(pdk_lib.load("sky130A"))
        a = widened("a", 600)
        other = _WidenedSpacing(("p",), ("q",), 2, ("a",), 800)
        found = block_width_problem(tech, a, [a, other], {"a"}, "b")
        self.assertEqual(
            found,
            statements_oracle.block_width_problem(tech, a, [a, other], {"a"}, "b"),
        )
        self.assertIn("already 0.8 um wide", found)

    def test_a_shield_finds_its_own_net_in_a_spacing_by_pythons_in(self) -> None:
        # `held.net in apart.a` reads the shield's own net, whose `==`
        # finds it in a side that holds "x".
        shield = Shielded(_Like("q"), "vss")
        spacing = Spaced(("x",), ("vss",), 2)
        found = spaced_from_shield(shield, [shield, spacing])
        self.assertEqual(
            found, statements_oracle.spaced_from_shield(shield, [shield, spacing])
        )
        self.assertTrue(found)

    def test_a_check_hands_python_the_callers_own_str(self) -> None:
        # A name compared with a subclass's `==` is the caller's own object,
        # as the Python's check passed it, not a copy of its text.
        original = "".join(["long_original_net_", str(123456789)])

        class Name(str):
            def __eq__(self, other: object) -> bool:
                if other is original:
                    return False
                raise AssertionError("compared with a copy")

            __hash__ = str.__hash__

        statement = Shielded(original, Name("shield"))
        self.assertEqual(
            _answer(lambda: stated_problem(statement)),
            _answer(lambda: statements_oracle.stated_problem(statement)),
        )
        self.assertEqual(stated_problem(statement), "")

    def test_widths_compare_their_layers_as_python_does(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        for one, other, refused in (
            (("m2",), ["m2"], True),
            ({"m2", "m3"}, {"m3", "m2"}, False),
            ({"m2"}, ["m2"], True),
            (("m2",), ("m2",), False),
        ):
            a = Widened(("a",), 600, cast(Any, one))
            b = Widened(("a",), 600, cast(Any, other))
            with self.subTest(one=one, other=other):
                found = block_width_problem(tech, a, [a, b], {"a"}, "block")
                self.assertEqual(
                    found,
                    statements_oracle.block_width_problem(
                        tech, a, [a, b], {"a"}, "block"
                    ),
                )
                self.assertEqual(bool(found), refused)

    def test_a_shield_finds_its_nets_in_a_spacing_as_python_does(self) -> None:
        # "ab" is in the str "abc", which Python's `in` reads as a substring.
        shield = Shielded("ab", "x")
        for spacing in (
            Spaced(cast(Any, "abc"), ("x",), 2),
            Spaced(("a", "b"), ("x",), 2),
        ):
            with self.subTest(spacing=spacing):
                self.assertEqual(
                    spaced_from_shield(shield, [shield, spacing]),
                    statements_oracle.spaced_from_shield(shield, [shield, spacing]),
                )
        self.assertTrue(
            spaced_from_shield(shield, [shield, Spaced(cast(Any, "abc"), ("x",), 2)])
        )

    def test_a_pdk_of_no_metals_raises_where_python_read_its_first(self) -> None:
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_lib.load("sky130A").descriptor)
        del descriptor.layout.metals[:]
        tech = Tech(pdk_lib.Pdk(descriptor))
        named = widened("a", 600, ["m2"])
        for check in (
            lambda: layers_problem(tech, named),
            lambda: block_width_problem(tech, named, [named], {"a"}, "block"),
        ):
            self.assertEqual(
                _answer(check), ("raised", "IndexError", "tuple index out of range")
            )
        self.assertEqual(sized_layers(tech, widened("a", 600)), ())


class SharesTest(unittest.TestCase):
    """The gates of a same metal and their shares under metal raise as
    Python raised, and give back the shapes' own rectangles."""

    def test_the_shares_arithmetic_raises_as_python_did(self) -> None:
        for check, raised in (
            (
                lambda: shares({"M": []}, [], "m2"),
                ("ZeroDivisionError", "division by zero"),
            ),
            (
                lambda: unequal_shares({}, []),
                ("ValueError", "max() iterable argument is empty"),
            ),
            (
                lambda: unequal_shares({"M": []}, []),
                ("ZeroDivisionError", "division by zero"),
            ),
            (
                lambda: covered_area(
                    [Rect(-(2**63), -(2**63), 2**63 - 1, 2**63 - 1)],
                    [Shape("m2", Rect(-(2**63), -(2**63), 2**63 - 1, 2**63 - 1), "n")],
                ),
                ("OverflowError", "an area past 128 bits"),
            ),
        ):
            with self.subTest(raised=raised):
                self.assertEqual(_answer(check), ("raised", *raised))

    def test_gates_are_the_shapes_own_rectangles(self) -> None:
        # Two equal channels, each a Rect of its own: each comes back as
        # itself, in the shapes' order, as Python's `gates` gave them.
        first, second = Rect(1, 0, 2, 2), Rect(1, 0, 2, 2)
        shapes = [
            Shape("poly", Rect(1, -1, 2, 3), "g"),
            Shape("diff", Rect(0, 0, 1, 2), "s"),
            Shape("diff", first),
            Shape("diff", second),
            Shape("diff", Rect(2, 0, 3, 2), "d"),
        ]
        mosfet = circuit_pb2.Mosfet(d="d", g="g", s="s", b="b")
        found = gates(shapes, SameMetal(("M", "N"), "none"), {"M": mosfet})
        self.assertEqual(list(found), ["M", "N"])
        self.assertEqual(len(found["M"]), 2)
        self.assertIs(found["M"][0], first)
        self.assertIs(found["M"][1], second)
        self.assertEqual(found["N"], [])


if __name__ == "__main__":
    unittest.main()
