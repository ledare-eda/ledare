"""Tests statements.py's checks through `_core` where a value's type, a
statement's class or the shares' arithmetic could make them answer
otherwise than a check written for the field's type: a cyclic or a deeply
nested field; a set, a dict, a range and a generator, read in their order
and as often as the check reads them; a str's subclass, which keeps its
repr, and a str that doesn't encode to UTF-8; a value whose repr or format
the check never needs, or raises; a subclass of a statement and a class of
a statement's name; the cross-checks' comparisons of tuples, lists and
sets, and of a net in a spacing's side; the shares of no gate area and of
no member; a PDK of no metals; and the gates' own rectangles."""

from __future__ import annotations

import enum
import unittest
from collections.abc import Callable, Iterator
from dataclasses import dataclass
from typing import Any, cast

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import statements as rules
from ledare.layout import statements_messages
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout_test_pb2 import (
    Declined,
    Pinned,
    TwiceDeclined,
    TwicePinned,
    TwiceStated,
    Unstated,
)
from ledare.layout.layout_test_pb2 import Stated as StatedParameters
from ledare.layout.statements import (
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
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.parameters_pb2 import SingleCuts as ParametersSingleCuts
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2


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
    def answer_of(self, made: Callable[[], Stated]) -> tuple[object, ...]:
        """What the check of the statement that `made` makes gives: its
        answer, or its exception's class and words."""
        return _answer(lambda: stated_problem(made()))

    def test_a_field_read_once_by_the_python_is_read_once(self) -> None:
        # The typed record is made of what the check read: nets read a
        # second time would raise.
        self.assertEqual(
            self.answer_of(lambda: _W(cast(Any, _Nets()), 600)), ("answered", "")
        )
        # What a read raises raises as itself, never refused instead.
        found = self.answer_of(lambda: _W(cast(Any, _Nets(fails=0)), 600))
        self.assertEqual(found, ("raised", "RuntimeError", "read again"))

    def test_a_gap_is_measured_by_its_len_and_read_by_its_iteration(self) -> None:
        # As the Python: two rows by `len`, and names, three of them, as
        # its iteration gives them.
        gap = _Gap(("a", "b"))
        self.assertEqual(len(gap), 2)
        self.assertEqual(
            self.answer_of(lambda: Alike((cast(Any, gap), ("c", "d")), "why")),
            ("answered", ""),
        )
        # Named twice, a gap unpacks to its rows as its iteration gives
        # them, which raises where it gives three.
        twice = (cast(Any, gap), cast(Any, _Gap(("a", "b"))))
        found = self.answer_of(lambda: Alike(twice, "why"))
        self.assertEqual(
            found, ("raised", "ValueError", "too many values to unpack (expected 2)")
        )
        # Its record would read it again: it types to none, which no check
        # of others reads (proposals/done/lowering_in_rust.md, Exactness).
        with self.assertRaises(ValueError):
            statements_messages.message_of(Alike((cast(Any, gap), ("c", "d")), "why"))

    def test_an_orders_layers_raise_as_they_raise(self) -> None:
        # The Python's check doesn't read an order's layers, which its
        # message reads (a restriction, decisions/routing.md): read
        # once, what reading them raises raises as itself, the TypeError of
        # layers that aren't iterable as the Python's message raised it.
        for layers, raised in (
            (_Nets(fails=0), ("RuntimeError", "read again")),
            (None, ("TypeError", "'NoneType' object is not iterable")),
        ):
            with self.subTest(raised=raised):
                made = Ordered("a", "b", "below", cast(Any, layers))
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

        found = self.answer_of(made)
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
                self.assertNotEqual(self.answer_of(made), ("answered", ""))
        # The names that a second iteration gives are joined as Python's
        # `join` joins them: no name, a TypeError.
        found = self.answer_of(lambda: SingleCuts(("n",), "why", cast(Any, _Twice())))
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
                found = self.answer_of(made)
                self.assertEqual(found[0], "answered")
                self.assertTrue(cast(str, found[1]).endswith(words))

    def test_a_cyclic_or_deep_field_is_read_as_python_reads_it(self) -> None:
        cyclic: list[object] = []
        cyclic.append(cyclic)
        words = (
            'width("a", [[...]]): [[...]]: a width is a whole number of nm, more than 0'
        )
        self.assertEqual(
            self.answer_of(lambda: Widened(("a",), cast(int, cyclic))),
            ("answered", words),
        )
        # Cyclic nets answer, rather than iterating for ever.
        self.answer_of(lambda: Widened(cast(Any, cyclic), 600))
        # The public constructor refuses it in the check's words.
        with self.assertRaises(LayoutError) as refused:
            rules.width("a", cast(int, cyclic))
        self.assertEqual(str(refused.exception), words)
        # Nested past what repr writes, nothing overflows the stack: repr
        # raises its RecursionError, as the Python's did.
        deep: list[object] = []
        for _ in range(100_000):
            deep = [deep]
        found = self.answer_of(lambda: Widened(("a",), cast(int, deep)))
        self.assertEqual(found[:2], ("raised", "RecursionError"))
        # As nets, it answers, or raises, rather than overflowing the stack.
        self.answer_of(lambda: Widened(cast(Any, deep), 600))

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
            found = self.answer_of(made)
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
        found = self.answer_of(lambda: CutChoices(_Mode.BAD))
        self.assertEqual(
            found,
            (
                "answered",
                "cut_choices(<_Mode.BAD: 'bad'>): \"auto\", one cut or two along "
                'either axis, or "heuristic", one cut or two along the wires\' axis',
            ),
        )
        self.assertEqual(
            self.answer_of(lambda: CutChoices(_Mode.AUTO)), ("answered", "")
        )
        # Of no type that the checks take, a str that doesn't encode is a
        # word of no set, written by its repr, and the text is Python's.
        found = self.answer_of(lambda: CutChoices("\ud800"))
        self.assertEqual(found[0], "answered")
        self.assertIn("cut_choices('\\ud800'): ", cast(str, found[1]))
        # Nor is it a name, which the Python took it for: a restriction.
        self.assertEqual(
            _answer(lambda: stated_problem(Shielded("\ud800", "vss"))),
            ("answered", 'shield("\ud800", by="vss"): name the net to shield'),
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

        found = self.answer_of(lambda: widened("a", cast(int, OddWidth())))
        self.assertEqual(
            found,
            (
                "answered",
                'width("a", OddWidth): OddWidth: a width is a whole number of nm, more '
                "than 0",
            ),
        )
        found = self.answer_of(lambda: Widened(("a",), cast(int, Unwritten())))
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

        self.assertEqual(self.answer_of(lambda: Custom(("a",), 600)), ("answered", ""))
        self.assertEqual(
            self.answer_of(lambda: Told(("a",), 0)),
            ("answered", "told: 0: a width is a whole number of nm, more than 0"),
        )
        for made in (unrelated, object):
            found = self.answer_of(cast(Callable[[], Stated], made))
            self.assertEqual(found[:2], ("raised", "AttributeError"))


class CrossChecksTest(unittest.TestCase):
    """The checks of a statement against others compare their values as
    Python does."""

    def test_a_statement_that_a_check_reads_raises_as_it_raises(self) -> None:
        # A width of other nm, whose nets raise where they are read, raises
        # what reading them raises; a statement of another kind, which the
        # check of widths doesn't read, isn't read, so a's width alone
        # answers, with nothing wrong.
        tech = Tech(pdk_lib.load("sky130A"))
        a = widened("a", 600)
        for other, expected in (
            (
                Widened(cast(Any, _Nets(fails=0)), 800),
                ("raised", "RuntimeError", "read again"),
            ),
            (SingleCuts(cast(Any, _Nets(fails=0)), "why"), ("answered", "")),
        ):
            with self.subTest(other=type(other).__name__):
                self.assertEqual(
                    _answer(
                        lambda: block_width_problem(tech, a, [a, other], {"a"}, "b")
                    ),
                    expected,
                )

    def test_a_check_reads_a_statement_of_the_kind_that_it_asks_for(self) -> None:
        # A width that is a spacing too is a width to the check of widths,
        # as its `isinstance` finds it, though its own check is a spacing's.
        tech = Tech(pdk_lib.load("sky130A"))
        a = widened("a", 600)
        other = _WidenedSpacing(("p",), ("q",), 2, ("a",), 800)
        found = block_width_problem(tech, a, [a, other], {"a"}, "b")
        self.assertIn("already 0.8 um wide", found)

    def test_a_shield_finds_its_own_net_in_a_spacing_by_pythons_in(self) -> None:
        # `held.net in apart.a` reads the shield's own net, whose `==`
        # finds it in a side that holds "x".
        shield = Shielded(_Like("q"), "vss")
        spacing = Spaced(("x",), ("vss",), 2)
        found = spaced_from_shield(shield, [shield, spacing])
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
                self.assertEqual(bool(found), refused)

    def test_a_shield_finds_its_nets_in_a_spacing_as_python_does(self) -> None:
        # "ab" is in the str "abc", which Python's `in` reads as a substring,
        # and in no side of the names "a" and "b", which `in` reads item by
        # item.
        shield = Shielded("ab", "x")
        self.assertTrue(
            spaced_from_shield(shield, [shield, Spaced(cast(Any, "abc"), ("x",), 2)])
        )
        self.assertEqual(
            spaced_from_shield(shield, [shield, Spaced(("a", "b"), ("x",), 2)]), ""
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


class BindingRulesTest(unittest.TestCase):
    """Rules of the Python boundary, each expectation derived beside it."""

    def test_an_empty_clear_refuses_without_formatting_the_statement(self) -> None:
        # The false-rows rule already supplies the whole refusal. Formatting
        # Cleared(0) would iterate an int; prefixing Cleared(()) would repeat
        # clear(). Both must return exactly the rule's words through _core.
        for rows in (0, ()):
            self.assertEqual(
                stated_problem(Cleared(cast(Any, rows))),
                "clear(): name the rows to keep clear",
            )

    def test_clear_reports_the_first_invalid_row(self) -> None:
        # Neither tuple is a row name. Their different reprs distinguish
        # the first-invalid-row rule from reporting the last invalid row.
        self.assertEqual(
            stated_problem(Cleared(cast(Any, (("a",), ("b", 1))))),
            "clear(\"('a',)\", \"('b', 1)\"): ('a',) names no row",
        )

    def test_spacing_checks_the_first_side_before_consuming_the_second(self) -> None:
        # The first side is invalid. Validation must leave the second side
        # for the refusal's formatting, which prints its two names. Checking
        # the second side first would exhaust it and print () instead.
        self.assertEqual(
            stated_problem(Spaced(("",), cast(Any, iter(("a", "b"))), 2)),
            'spacing("", ("a", "b"), times=2): name a net, or nets, on each side',
        )

    def test_alike_reports_the_first_invalid_gap(self) -> None:
        # The first gap has one row; the second has a non-name lower row.
        # Reporting the last invalid gap must not give the same diagnostic.
        self.assertEqual(
            stated_problem(Alike(cast(Any, (("a",), ("b", 1))), "w")),
            "alike(('a',), ('b', 1), why='w'): ('a',): "
            "name a gap by the row above it and the row below it",
        )

    def test_row_and_gap_validation_stop_before_later_names(self) -> None:
        class Unread(str):
            def isspace(self) -> bool:
                raise AssertionError("read a later row")

            def strip(self, chars: str | None = None) -> str:
                raise AssertionError("read a later gap")

        # Clear and Alike have their own loops outside Value::names.
        # Their first invalid item must stop validation, although formatting
        # may still print the later item's ordinary string contents.
        clear = Cleared((" ", Unread("later")))
        self.assertEqual(stated_problem(clear), f"{clear}: ' ' names no row")
        alike = Alike(cast(Any, (("a",), (Unread("later"), "b"))), "w")
        self.assertEqual(
            stated_problem(alike),
            f"{alike}: ('a',): name a gap by the row above it and the row below it",
        )

    def test_width_layer_checks_report_the_first_invalid_layer(self) -> None:
        # m2 passes; via1 and nope fail different PDK-layer rules. Checking
        # layers in reverse would report the unknown metal instead of the cut.
        tech = Tech(pdk_lib.load("sky130A"))
        statement = Widened(("a",), 400, ("m2", "via1", "nope"))
        self.assertEqual(
            layers_problem(tech, statement),
            f"{statement}: via1 is a cut, not a metal; a width sizes m2, m3, m4, m5",
        )

    def test_python_containers_sort_and_deduplicate_diagnostic_names(self) -> None:
        # Python containers use Held's count/set/sort path, separate from
        # Rust values. z occurs three times, a twice, in reverse order;
        # each offender must appear once in lexical order.
        names = ("z", "a", "z", "a", "z")
        for statement in (
            Cleared(names),
            SameMetal(names, "none"),
            SingleCuts(("n",), "w", names),
            rules.TwoCuts(names, "y"),
            rules.AllowUnrelatedConductors(names, "w"),
        ):
            self.assertEqual(
                stated_problem(statement), f"{statement}: names a and z twice"
            )
        # Whole gap pairs sort by both rows: the upper row ties here, so
        # sorting only by the upper row leaves the offenders reversed.
        gaps = (("a", "z"), ("a", "b"), ("a", "z"), ("a", "b"), ("a", "z"))
        alike = Alike(gaps, "w")
        self.assertEqual(
            stated_problem(alike), f"{alike}: names a to b and a to z twice"
        )
        # Set intersection also goes through Held, and must sort and
        # deduplicate before choosing the plural 'are'.
        spaced = Spaced(names, ("z", "a", "z"), 2)
        self.assertEqual(stated_problem(spaced), f"{spaced}: a and z are on both sides")

    def test_exact_ints_are_required_and_message_limits_follow_the_rule_checks(
        self,
    ) -> None:
        class Int(int):
            pass

        # Python's bool and an int subclass aren't `type(value) is int`.
        # A numeric coercion would accept them. The field helpers impose no
        # message limit; the statement check imposes it only after the rule.
        for value in (True, False, Int(2), 2.5, None):
            with self.subTest(value=value):
                self.assertEqual(
                    width_problem(("a",), value),
                    f"{value!r}: a width is a whole number of nm, more than 0",
                )
                self.assertEqual(
                    rules.spacing_problem(("a",), ("b",), value),
                    f"times={value!r}: a whole number of times each layer's least "
                    "spacing, at least 2 (once is the rule's own)",
                )
        for value in (2**63 - 1, 2**63):
            self.assertEqual(width_problem(("a",), value), "")
            self.assertEqual(rules.spacing_problem(("a",), ("b",), value), "")
            for statement, prefix in (
                (Widened(("a",), value), ""),
                (Spaced(("a",), ("b",), value), "times="),
            ):
                # The first is the largest message integer; the next is
                # positive but cannot be put in its signed 64-bit field.
                expected = (
                    ""
                    if value < 2**63
                    else (
                        f"{statement}: {prefix}{value} passes the 64 bits that a "
                        "statement's message holds"
                    )
                )
                self.assertEqual(stated_problem(statement), expected)
        # A large negative exact int breaks positivity before message fit.
        negative = -(2**63) - 1
        statement = Widened(("a",), negative)
        self.assertEqual(
            stated_problem(statement),
            f"{statement}: {negative}: a width is a whole number of nm, more than 0",
        )

    def test_a_word_equal_to_an_enum_word_must_still_be_a_string(self) -> None:
        class EqualWord:
            def __init__(self, word: str) -> None:
                self.word = word

            def __eq__(self, other: object) -> bool:
                return other == self.word

            def __repr__(self) -> str:
                return "EqualWord"

        class Word(str):
            pass

        cases: list[tuple[Callable[[Any], Stated], tuple[str, ...]]] = [
            (lambda w: SameMetal(("M1", "M2"), w), ("none", "equal")),
            (lambda w: rules.TwoCuts(("v",), w), ("x", "y")),
            (CutChoices, ("auto", "heuristic")),
            (lambda w: Ordered("a", "b", w), ("left of", "right of", "below", "above")),
        ]
        for make, words in cases:
            for word in words:
                with self.subTest(word=word):
                    statement = make(EqualWord(word))
                    # Membership by == passes, then the typed enum must
                    # refuse a non-str. Calling str() would mask this.
                    self.assertEqual(
                        stated_problem(statement),
                        f"{statement}: a value of no type that a statement's message holds",
                    )
                    self.assertEqual(stated_problem(make(Word(word))), "")
        # The raw field check has no typed-enum step.
        self.assertEqual(rules.same_metal_problem(("M1", "M2"), EqualWord("none")), "")
        for statement, words in (
            (rules.TwoCuts(("v", "v"), cast(Any, EqualWord("x"))), "names v twice"),
            (Ordered("a", "a", cast(Any, EqualWord("below"))), "names a twice"),
        ):
            # The equal-word restriction follows the ordinary validation,
            # including duplicate vias/objects; it must not mask that rule.
            self.assertEqual(stated_problem(statement), f"{statement}: {words}")

    def test_order_layers_are_strings_but_need_not_be_nonblank_names(self) -> None:
        # The extra message check uses strs(), not names(): blank strings
        # and repetition pass here, unlike width/relaxation layers.
        for layers in (("", " ", "m2", "m2"), ["m2"], "m2", ()):
            self.assertEqual(
                stated_problem(Ordered("a", "b", "below", cast(Any, layers))), ""
            )
        for layers in ((3,), ["m2", None]):
            statement = Ordered("a", "b", "below", cast(Any, layers))
            self.assertEqual(
                stated_problem(statement),
                f"{statement}: layers={layers!r}: name each layer by its name",
            )
        statement = Ordered("a", "b", "below", cast(Any, 7))
        # Iterating a noniterable raises TypeError, not a refusal string.
        self.assertEqual(
            _answer(lambda: stated_problem(statement)),
            ("raised", "TypeError", "'int' object is not iterable"),
        )

    def test_a_surrogate_is_not_a_name_or_reason_or_layer(self) -> None:
        # A lone surrogate cannot cross as UTF-8. Name/reason checks
        # therefore use their ordinary invalid-name words; order layers
        # have the additional message check. repr keeps the escape intact.
        bad = "\ud800"
        for statement, words in (
            (Shielded("a", bad), "name the net that shields it"),
            (Widened((bad,), 1), "name a net, or nets"),
            (
                SameMetal(("M", bad), "none"),
                "name each member, a device of the schematic's",
            ),
            (rules.NoMatchedEnclosures((bad,), "w"), "name valid devices"),
            (
                rules.LeastSpaces((), (), bad),
                "say why the block keeps this minimum rule",
            ),
            (
                Ordered("a", "b", "below", (bad,)),
                "layers=('\\ud800',): name each layer by its name",
            ),
        ):
            with self.subTest(kind=type(statement).__name__):
                self.assertEqual(stated_problem(statement), f"{statement}: {words}")

    def test_builtin_container_errors_keep_their_classes_and_words(self) -> None:
        # A set supplies iteration but no count; a generator supplies no
        # len. These fail in different operations, rather than returning
        # an invalid-name diagnostic or normalizing the container first.
        self.assertEqual(width_problem(cast(Any, range(2)), 1), "name a net, or nets")
        self.assertEqual(
            width_problem(cast(Any, frozenset()), 1), "name a net, or nets"
        )
        self.assertEqual(width_problem(("a",), 1, cast(Any, frozenset())), "")
        for statement, kind, words in (
            (
                rules.TwoCuts(cast(Any, {"v"}), "x"),
                AttributeError,
                "'set' object has no attribute 'count'",
            ),
            (
                Alike(cast(Any, iter((("a", "b"), ("c", "d")))), "w"),
                TypeError,
                "object of type 'tuple_iterator' has no len()",
            ),
            (
                rules.AllowUnrelatedConductors(cast(Any, iter(("M1", "M2"))), "w"),
                TypeError,
                "object of type 'tuple_iterator' has no len()",
            ),
            (
                SameMetal(cast(Any, [["M1"], ["M2"]]), "none"),
                None,
                "name each member, a device of the schematic's",
            ),
        ):
            if kind is None:
                # Invalid names precede the set/hash operation: there is
                # no unhashable-list TypeError for this input.
                self.assertEqual(stated_problem(statement), f"{statement}: {words}")
            else:
                with self.assertRaises(kind) as raised:
                    stated_problem(statement)
                self.assertIs(type(raised.exception), kind)
                self.assertEqual(str(raised.exception), words)

    def test_one_shot_iterators_are_not_materialized_before_the_checks(self) -> None:
        class NamedSame(SameMetal):
            def __str__(self) -> str:
                return "same"

        # Name validation consumes both generators. The later intersection
        # sees no elements, so even their identical names don't overlap.
        a, b = iter(("n",)), iter(("n",))
        self.assertEqual(stated_problem(Spaced(cast(Any, a), cast(Any, b), 2)), "")
        self.assertEqual((list(a), list(b)), ([], []))
        # The repeated-via pass also sees an exhausted iterator. A rewrite
        # using one materialized tuple would instead refuse duplicates.
        vias = iter(("v", "v"))
        self.assertEqual(stated_problem(SingleCuts(("n",), "w", cast(Any, vias))), "")
        self.assertEqual(list(vias), [])
        # SameMetal needs a distinct-members pass *after* the name pass:
        # its now empty set is too small despite two valid yielded names.
        self.assertEqual(
            stated_problem(NamedSame(cast(Any, iter(("M1", "M2"))), "none")),
            "same: name the members of a matched group, at least one device",
        )

    def test_unrecordable_gaps_pass_but_duplicate_unpacking_keeps_its_value_errors(
        self,
    ) -> None:
        for yielded, words in (
            ((), "not enough values to unpack (expected 2, got 0)"),
            (("a",), "not enough values to unpack (expected 2, got 1)"),
            (("a", "b", "c"), "too many values to unpack (expected 2)"),
        ):

            class Gap(tuple[str, ...]):
                def __iter__(self) -> Iterator[str]:
                    return iter(yielded)

            gap = Gap(("a", "b"))
            # Validation asks len == 2 and that every yielded item is a
            # name, not that iteration agrees with len. No typed record
            # holds these gaps, but their own check must still pass.
            unique = Alike((cast(Any, gap), ("c", "d")), "w")
            self.assertEqual(stated_problem(unique), "")
            with self.assertRaises(ValueError) as raised:
                statements_messages.message_of(unique)
            self.assertEqual(str(raised.exception), words)
            # Repetition uses the tuple's actual equality/hash. Describing
            # that duplicate unpacks it, which now raises the same error.
            with self.assertRaises(ValueError) as raised:
                stated_problem(Alike((cast(Any, gap), cast(Any, gap)), "w"))
            self.assertEqual(str(raised.exception), words)

    def test_name_validation_stops_at_the_first_invalid_item(self) -> None:
        visited: list[str] = []

        def names() -> Iterator[object]:
            visited.append("first")
            yield " "
            raise AssertionError("read beyond the invalid name")

        # The raw helper doesn't format its input on refusal. Eagerly
        # collecting the iterator would run past the rejected first name.
        self.assertEqual(width_problem(cast(Any, names()), 1), "name a net, or nets")
        self.assertEqual(visited, ["first"])

    def test_python_operation_exceptions_are_reraised_as_the_same_object(self) -> None:
        class ReadError(LookupError):
            pass

        error = ReadError("the requested operation failed")

        class Failing:
            def __bool__(self) -> bool:
                raise error

            def __iter__(self) -> Iterator[str]:
                raise error

            def __len__(self) -> int:
                raise error

            def __repr__(self) -> str:
                raise error

            def __eq__(self, other: object) -> bool:
                raise error

        class FailingCount(tuple[str, ...]):
            def count(self, value: object) -> int:
                raise error

        class FailingName(str):
            def strip(self, chars: str | None = None) -> str:
                raise error

            def isspace(self) -> bool:
                raise error

        class FailingHash(str):
            def __hash__(self) -> int:
                raise error

        class FailingSort(str):
            def __lt__(self, other: str) -> bool:
                raise error

        class FailingFormat(Widened):
            def __format__(self, spec: str) -> str:
                raise error

        checks: tuple[tuple[str, Callable[[], object]], ...] = (
            ("truth", lambda: width_problem(cast(Any, Failing()), 1)),
            ("iteration", lambda: width_problem(("a",), 1, cast(Any, Failing()))),
            ("length", lambda: stated_problem(Alike(cast(Any, Failing()), "w"))),
            ("repr", lambda: width_problem(("a",), Failing())),
            ("comparison", lambda: stated_problem(CutChoices(cast(Any, Failing())))),
            ("count", lambda: stated_problem(rules.TwoCuts(FailingCount(("v",)), "x"))),
            ("strip", lambda: stated_problem(Ordered(FailingName("a"), "b", "below"))),
            ("isspace", lambda: stated_problem(Shielded(FailingName("a"), "vss"))),
            # Blank-name checks use no hashing on an exact str. This
            # subclass hashes only in the subsequent distinct-members set.
            (
                "hash",
                lambda: rules.same_metal_problem((FailingHash("M1"), "M2"), "none"),
            ),
            (
                "sort",
                lambda: stated_problem(
                    rules.TwoCuts((FailingSort("z"), FailingSort("a")) * 2, "x")
                ),
            ),
            ("format", lambda: stated_problem(FailingFormat(("a",), 0))),
        )
        for operation, check in checks:
            with self.subTest(operation=operation):
                with self.assertRaises(ReadError) as raised:
                    check()
                self.assertIs(raised.exception, error)

    def test_cyclic_names_refuse_before_recursing_and_deep_text_raises_recursion_error(
        self,
    ) -> None:
        cyclic: list[object] = []
        cyclic.append(cyclic)
        # Its first member is a list, not a name. Only formatting reads
        # its repr, whose cycle marker gives a finite refusal.
        self.assertEqual(
            stated_problem(Widened(cast(Any, cyclic), 1)),
            "width([[...]], 1): name a net, or nets",
        )
        deep: list[object] = []
        for _ in range(100_000):
            deep = [deep]
        # There is no cycle to abbreviate: the refusal's repr exceeds
        # Python's recursion limit, which must propagate through PyO3.
        with self.assertRaises(RecursionError):
            stated_problem(Widened(cast(Any, deep), 1))

    def test_claiming_a_builtin_class_does_not_make_an_object_a_name(self) -> None:
        class Pretend:
            @property
            def __class__(self) -> type[str]:
                return str

            def isspace(self) -> bool:
                return False

            def __str__(self) -> str:
                return "pretend"

        value = Pretend()
        # The documented class-spoof restriction: isinstance consults
        # __class__, whereas the binding requires an actual str type.
        self.assertTrue(isinstance(value, str))
        self.assertEqual(
            stated_problem(Shielded(cast(Any, value), "vss")),
            'shield("pretend", by="vss"): name the net to shield',
        )

    def test_cross_widths_use_python_layer_equality_and_typed_diagnostics(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        for own, other, words in (
            (
                ("m2",),
                ["m2"],
                'width("a", 600, layers="m2"): a is already sized on m2 '
                '(width("a", 600, layers="m2")): one statement sizes a net\'s wires',
            ),
            (
                {"m2"},
                ["m2"],
                'width("a", 600, layers="m2"): a is already sized on m2 '
                '(width("a", 600, layers="m2")): one statement sizes a net\'s wires',
            ),
            ({"m2", "m3"}, {"m3", "m2"}, ""),
            (("m2",), ("m2",), ""),
        ):
            # Equal contents in a tuple and list aren't equal Python
            # scopes; two sets are. Comparing normalized records loses it.
            a = Widened(("a",), 600, cast(Any, own))
            b = Widened(("a",), 600, cast(Any, other))
            self.assertEqual(
                block_width_problem(tech, a, [a, b], {"a"}, "block"), words
            )

    def test_cross_shields_use_equality_membership_and_the_callers_objects(
        self,
    ) -> None:
        shield = Shielded("ab", "vss")
        spacing = Spaced(cast(Any, "abc"), ("vss",), 2)
        # Python substring membership finds "ab" in "abc"; character
        # iteration or conversion to a set would lose that relation.
        words = (
            'spacing(("a", "b", "c"), "vss", times=2): vss shields ab '
            '(shield("ab", by="vss")) within room for another wire of it, '
            "which a spacing of the two contradicts once it asks for that room "
            "(from 3 times the least spacing, where a layer's wires are as wide "
            "as its spacing) and short of it narrows: state one or the other"
        )
        # Equal but distinct queries must be relevant too, not just the
        # object present in the statements list.
        self.assertEqual(
            spaced_from_shield(Shielded("ab", "vss"), [shield, spacing]), words
        )
        self.assertEqual(
            spaced_from_shield(shield, [shield, Spaced(("a", "b"), ("vss",), 2)]), ""
        )

        original = "".join(("original_", "net_name_123456789"))
        received: list[object] = []

        class Side(tuple[str, ...]):
            def __contains__(self, value: object) -> bool:
                received.append(value)
                return value is original

        shield = Shielded(original, "vss")
        apart = Spaced(Side(("x",)), ("vss",), 2)
        # The custom container sees the caller's exact str, not a new str
        # made from its Rust text. Its iteration deliberately yields "x".
        self.assertEqual(
            spaced_from_shield(shield, [shield, apart]),
            f"{apart}: vss shields {original} ({shield}) within room for another wire of it, "
            "which a spacing of the two contradicts once it asks for that room "
            "(from 3 times the least spacing, where a layer's wires are as wide "
            "as its spacing) and short of it narrows: state one or the other",
        )
        self.assertEqual(len(received), 1)
        self.assertIs(received[0], original)

    def test_cross_checks_ignore_other_kinds_and_records_refused_by_their_own_rule(
        self,
    ) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        a = Widened(("a",), 600)
        # An invalid later width is not typed for a cross-check; its own
        # check will refuse it on its turn. The unrelated kind must not
        # read its raising nets, either.
        invalid = Widened(("a",), -1)
        unrelated = SingleCuts(cast(Any, _Nets(fails=0)), "w")
        self.assertEqual(
            block_width_problem(tech, a, [a, invalid, unrelated], {"a"}, "b"), ""
        )
        # A relevant width's field exception propagates; skipping an
        # invalid record must not catch and swallow an operation's error.
        with self.assertRaises(RuntimeError) as raised:
            block_width_problem(
                tech, a, [a, Widened(cast(Any, _Nets(fails=0)), 800)], {"a"}, "b"
            )
        self.assertEqual(str(raised.exception), "read again")
        self.assertEqual(
            stated_problem(invalid),
            'width("a", -1): -1: a width is a whole number of nm, more than 0',
        )
        # A well-formed conflicting width is read, and its number is
        # converted from nm to um: 800 / 1000 = 0.8.
        self.assertEqual(
            block_width_problem(tech, a, [a, Widened(("a",), 800)], {"a"}, "b"),
            'width("a", 600): a is already 0.8 um wide (width("a", 800)): '
            "a net's wires are one width",
        )
        # Cross-checks write typed records' text, even when the given
        # subclass has its own __str__; its own check still uses that str.
        self.assertEqual(
            block_width_problem(tech, _W(("a",), 600), [_W(("a",), 800)], {"a"}, "b"),
            'width("a", 600): a is already 0.8 um wide (width("a", 800)): '
            "a net's wires are one width",
        )

    def test_via_maps_keep_input_order_latest_owners_and_original_statement_identity(
        self,
    ) -> None:
        first = SingleCuts(("a",), "first", ("z", "a"))
        second = SingleCuts(("b",), "second", ("a", "m"))
        two_x = rules.TwoCuts(("z", "a"), "x")
        two_y = rules.TwoCuts(("a", "m"), "y")
        # Include unrelated kinds and an untypable record before the
        # owners: binding indices must refer to the original list.
        stated: list[Stated] = [
            CutChoices("auto"),
            SingleCuts((), "w"),
            first,
            two_x,
            second,
            two_y,
        ]
        one = rules.single_vias(stated)
        two = rules.stated_two_cut_vias(stated)
        # Updating a dict key replaces its value at its original place.
        self.assertEqual(list(one), ["z", "a", "m"])
        self.assertEqual(list(two), ["z", "a", "m"])
        for via, owner in (("z", first), ("a", second), ("m", second)):
            self.assertIs(one[via], owner)
        for via, axis, owner in (
            ("z", "x", two_x),
            ("a", "y", two_y),
            ("m", "y", two_y),
        ):
            self.assertEqual(two[via][0], axis)
            self.assertIs(two[via][1], owner)

    def test_gate_member_order_follows_the_statement_instead_of_sorting(self) -> None:
        channel = Rect(1, 0, 2, 2)
        shapes = [
            Shape("poly", Rect(1, -1, 2, 3), "g"),
            Shape("diff", Rect(0, 0, 1, 2), "s"),
            Shape("diff", channel),
            Shape("diff", Rect(2, 0, 3, 2), "d"),
        ]
        # Z's channel lies between source and drain; A has no device.
        # Put the known member first but lexicographically last so a
        # binding that sorts the result cannot accidentally pass.
        found = gates(
            shapes,
            SameMetal(("Z", "A"), "none"),
            {"Z": circuit_pb2.Mosfet(d="d", g="g", s="s", b="b")},
        )
        self.assertEqual(list(found), ["Z", "A"])
        self.assertEqual(found["A"], [])
        self.assertEqual(len(found["Z"]), 1)
        self.assertIs(found["Z"][0], channel)


class ConstructorsTest(unittest.TestCase):
    """All 19 statement constructors live in statements.py, normalize and
    validate their inputs, and raise LayoutError on invalid statements."""

    def test_valid_constructors(self) -> None:
        self.assertEqual(rules.shield("clk", by="vss"), Shielded("clk", "vss"))
        self.assertEqual(rules.clear("r1", "r2"), Cleared(("r1", "r2")))
        self.assertEqual(
            rules.alike(("a", "b"), ("c", "d"), why="symmetry"),
            Alike((("a", "b"), ("c", "d")), "symmetry"),
        )
        self.assertEqual(
            rules.spacing(["b", "a"], "c", times=2),
            Spaced(("a", "b"), ("c",), 2),
        )
        self.assertEqual(
            rules.width("a", 600, layers="m3"),
            Widened(("a",), 600, ("m3",)),
        )
        self.assertEqual(
            rules.same_metal("M1", "M2", coverage="none"),
            SameMetal(("M1", "M2"), "none"),
        )
        self.assertEqual(
            rules.single_cuts("a", at=["v2", "v1"], why="tight"),
            SingleCuts(("a",), "tight", ("v1", "v2")),
        )
        self.assertEqual(
            rules.two_cuts(["v2", "v1"], along="x"),
            rules.TwoCuts(("v1", "v2"), "x"),
        )
        self.assertEqual(rules.cut_choices("heuristic"), CutChoices("heuristic"))
        self.assertEqual(
            rules.no_matched_enclosures(["M2", "M1"], why="area"),
            rules.NoMatchedEnclosures(("M1", "M2"), "area"),
        )
        self.assertEqual(
            rules.order("a", "b", "left of", layers="m2"),
            Ordered("a", "b", "left of", ("m2",)),
        )
        self.assertEqual(
            rules.side("v", "other", "below", layer="m2", shape=0),
            rules.Sided("v", "other", "below", "m2", 0),
        )
        self.assertEqual(
            rules.allow_unrelated_conductors("M2", "M1", why="tight"),
            rules.AllowUnrelatedConductors(("M1", "M2"), "tight"),
        )
        self.assertEqual(
            rules.least_widths("a", layers="m2", why="tight"),
            rules.LeastWidths(("a",), ("m2",), "tight"),
        )
        self.assertEqual(
            rules.no_end_pads("a", layers="m2", why="tight", at=["v2", "v1"]),
            rules.NoEndPads(("a",), ("m2",), "tight", ("v1", "v2")),
        )
        self.assertEqual(
            rules.no_notch_fill("a", layers="m2", why="tight"),
            rules.NoNotchFill(("a",), ("m2",), "tight"),
        )
        self.assertEqual(
            rules.least_end_caps("g", why="tight"),
            rules.LeastEndCaps(("g",), (), "tight"),
        )
        self.assertEqual(
            rules.least_enclosures("a", layers="m2", why="tight"),
            rules.LeastEnclosures(("a",), ("m2",), "tight"),
        )
        self.assertEqual(
            rules.least_spaces("a", layers="m2", why="tight"),
            rules.LeastSpaces(("a",), ("m2",), "tight"),
        )

    def test_invalid_constructors_raise_layout_error(self) -> None:
        cases: tuple[tuple[Callable[[], object], str], ...] = (
            (
                lambda: rules.shield("a", by="a"),
                'shield("a", by="a"): a net can\'t shield itself; choose a supply or ground',
            ),
            (
                lambda: rules.clear(),
                "clear(): name the rows to keep clear",
            ),
            (
                lambda: rules.alike(("a", "b"), why="one"),
                "alike(('a', 'b'), why='one'): name two gaps or more, each by its two rows",
            ),
            (
                lambda: rules.spacing("a", "a", times=2),
                'spacing("a", "a", times=2): a is on both sides',
            ),
            (
                lambda: rules.width("a", 600, layers=[]),
                'width("a", 600): layers=(): name a metal, or metals, from m2 up',
            ),
            (
                lambda: rules.same_metal("M1", coverage="bad"),
                'same_metal("M1", coverage="bad"): coverage=\'bad\': say "none", no metal over any member\'s gates, or "equal", the same share of each member\'s gates under each metal',
            ),
            (
                lambda: rules.single_cuts("a", why=""),
                "single_cuts(\"a\", why=''): say why the nets keep single cuts (why=...), which the sign-off table names",
            ),
            (
                lambda: rules.two_cuts("v", along="z"),
                'two_cuts(at="v", along=\'z\'): along="x" or along="y", the axis of the two cuts',
            ),
            (
                lambda: rules.cut_choices("other"),
                'cut_choices(\'other\'): "auto", one cut or two along either axis, or "heuristic", one cut or two along the wires\' axis',
            ),
            (
                lambda: rules.no_matched_enclosures("M1", why=""),
                "no_matched_enclosures(\"M1\", why=''): say why the devices keep their cuts' least enclosures (why=...), which the sign-off table names",
            ),
            (
                lambda: rules.order("a", "a", "left of"),
                "order('a', 'a', 'left of'): names a twice",
            ),
            (
                lambda: rules.side("v", "v", "below", layer="m2"),
                "side('v', 'v', 'below', layer='m2'): names v twice",
            ),
            (
                lambda: rules.allow_unrelated_conductors("M1", why="one"),
                "allow_unrelated_conductors('M1', why='one'): name the matched group by all its members",
            ),
            (
                lambda: rules.least_widths("a", why=""),
                "least_widths(nets=\"a\", why=''): say why the block keeps this minimum rule",
            ),
            (
                lambda: rules.no_end_pads("a", why=""),
                "no_end_pads(nets=\"a\", why=''): say why the block keeps this minimum rule",
            ),
            (
                lambda: rules.no_notch_fill("a", why=""),
                "no_notch_fill(nets=\"a\", why=''): say why the block keeps this minimum rule",
            ),
            (
                lambda: rules.least_end_caps("g", why=""),
                "least_end_caps(nets=\"g\", why=''): say why the block keeps this minimum rule",
            ),
            (
                lambda: rules.least_enclosures("a", why=""),
                "least_enclosures(nets=\"a\", why=''): say why the block keeps this minimum rule",
            ),
            (
                lambda: rules.least_spaces("a", why=""),
                "least_spaces(nets=\"a\", why=''): say why the block keeps this minimum rule",
            ),
        )
        for call, expected in cases:
            with self.subTest(expected=expected):
                with self.assertRaises(LayoutError) as refused:
                    call()
                self.assertEqual(str(refused.exception), expected)

    def test_a_side_is_a_via_an_item_a_relation_and_a_layer(self) -> None:
        # Written as `side` states it, each by its repr; a relation of
        # none of the four, a shape that names none, or a via named as its
        # own item, refused (routing/lowering's sides_test.py held it until
        # layout_in_rust's step 17 deleted that test with `Layout`'s).
        stated = rules.side("vp", "w", "below", layer="m2")
        self.assertEqual(stated, rules.Sided("vp", "w", "below", "m2"))
        self.assertEqual(str(stated), "side('vp', 'w', 'below', layer='m2')")
        placed = rules.side("vp", "g", "below", layer="m2", shape=1)
        self.assertEqual(placed, rules.Sided("vp", "g", "below", "m2", 1))
        self.assertEqual(str(placed), "side('vp', 'g', 'below', layer='m2', shape=1)")
        with self.assertRaisesRegex(LayoutError, "shape=-1: name the item's shape"):
            rules.side("vp", "g", "below", layer="m2", shape=-1)
        with self.assertRaisesRegex(LayoutError, "relate the via's pads"):
            rules.side("vp", "w", "beside", layer="m2")
        with self.assertRaisesRegex(LayoutError, "names vp twice"):
            rules.side("vp", "vp", "below", layer="m2")


class ParametersStatementsTest(unittest.TestCase):
    """Parameter-message finders (`_stated_field`, `parameters_single_cuts`,
    `parameters_pins_field`, `parameters_no_matched_enclosures`) live in
    `statements.py` apart from `layout.py`, finding each top-level repeated
    field by type and refusing two fields in their exact words."""

    def test_stated_field_finds_one_top_level_repeated_field_or_refuses(self) -> None:
        def refusal(count: int, fields: str) -> str:
            return f"{count} fields: {fields}"

        for params, found in (
            (StatedParameters(), "single_cuts"),
            (NoParameters(), None),
            (Declined(), None),
            (Unstated(), None),
        ):
            with self.subTest(type(params).__name__):
                self.assertEqual(
                    rules._stated_field(params, ParametersSingleCuts, refusal), found
                )
        with self.assertRaises(LayoutError) as refused:
            rules._stated_field(TwiceStated(), ParametersSingleCuts, refusal)
        self.assertEqual(str(refused.exception), "2 fields: first, second")

    def test_parameters_single_cuts_and_no_matched_enclosures_and_pins(self) -> None:
        net_only = StatedParameters(w=units.um(1))
        net_only.single_cuts.add(nets=["a"], why="the test's subject")
        self.assertEqual(
            rules.parameters_single_cuts(net_only),
            (rules.single_cuts("a", why="the test's subject"),),
        )
        stated = StatedParameters(w=units.um(1))
        stated.single_cuts.add(nets=["a"], why="the test's subject", at=["v2", "v1"])
        self.assertEqual(
            rules.parameters_single_cuts(stated),
            (rules.single_cuts("a", at=("v1", "v2"), why="the test's subject"),),
        )
        self.assertEqual(rules.parameters_single_cuts(StatedParameters()), ())
        self.assertEqual(rules.parameters_single_cuts(NoParameters()), ())

        declined = Declined()
        declined.no_matched_enclosures.add(
            devices=["M2", "M1"], why="the test's subject"
        )
        declined.no_matched_enclosures.add(why="every matched device")
        self.assertEqual(
            rules.parameters_no_matched_enclosures(declined),
            (
                rules.no_matched_enclosures(("M1", "M2"), why="the test's subject"),
                rules.no_matched_enclosures(why="every matched device"),
            ),
        )
        self.assertEqual(rules.parameters_no_matched_enclosures(Declined()), ())
        self.assertEqual(rules.parameters_no_matched_enclosures(NoParameters()), ())
        with self.assertRaisesRegex(LayoutError, "say why the devices keep"):
            rules.no_matched_enclosures("M1", why=" ")

        self.assertEqual(rules.parameters_pins_field(Pinned(), "drawer"), "pins")
        self.assertIsNone(rules.parameters_pins_field(NoParameters(), "drawer"))

    def test_each_finder_refuses_two_fields_in_its_exact_words(self) -> None:
        cases: tuple[tuple[Callable[[], object], str], ...] = (
            (
                lambda: rules.parameters_single_cuts(TwiceStated()),
                "the parameters have 2 fields of single cuts (first, second): "
                "a block states them in one top-level repeated "
                "ledare.SingleCuts field",
            ),
            (
                lambda: rules.parameters_no_matched_enclosures(TwiceDeclined()),
                "the parameters have 2 fields of matched devices' least "
                "enclosures (first, second): a block states them in one "
                "top-level repeated ledare.NoMatchedEnclosures field",
            ),
            (
                lambda: rules.parameters_pins_field(
                    TwicePinned(), "twice_pinned_layout"
                ),
                "twice_pinned_layout: the parameters have 2 fields of stated "
                "pins (first, second): a block states where its pins stand in "
                "one top-level repeated ledare.EdgePin field",
            ),
        )
        for call, expected in cases:
            with self.subTest(expected=expected):
                with self.assertRaises(LayoutError) as refused:
                    call()
                self.assertEqual(str(refused.exception), expected)


class PathTest(unittest.TestCase):
    def test_a_placed_blocks_devices_are_named_by_their_paths(self) -> None:
        self.assertTrue(rules.by_path(("XC/M1", "XC/M2")))
        self.assertTrue(rules.by_path(("XC/M1", "M2")))
        self.assertFalse(rules.by_path(("M1", "M2")))


if __name__ == "__main__":
    unittest.main()
