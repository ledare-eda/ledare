"""Tests of reading what a block lists for its checks (listing.py)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from google.protobuf.message import DecodeError

from ledare import _listing, exceptions_pb2, listing
from ledare.listing import (
    Entry,
    TransientFigure,
    declined,
    known_fields,
    listed,
    listed_children,
    overridden,
    transient_figures,
)


class KnownFieldsTest(unittest.TestCase):
    def test_a_message_s_unknown_fields_are_none_to_the_binding(self) -> None:
        """A varint at a string's number, which Python's protobuf keeps as an
        unknown field, isn't sent; the message keeps it."""
        message = exceptions_pb2.CheckExceptions(check="voltages")
        message.MergeFromString(b"\x08\x01")
        sent = known_fields(message)
        self.assertEqual(
            exceptions_pb2.CheckExceptions.FromString(sent),
            exceptions_pb2.CheckExceptions(check="voltages"),
        )
        self.assertEqual(
            sent, exceptions_pb2.CheckExceptions(check="voltages").SerializeToString()
        )
        self.assertNotEqual(message.SerializeToString(), sent)


class EstimatesTest(unittest.TestCase):
    def test_reads_reasons_by_estimate(self) -> None:
        """A decline's reason, the same on every PDK, and an override's, by
        PDK; a reason keeps every `|`."""
        self.assertEqual(
            declined(["estimated_resistor_mismatch|why, with | in it"]),
            {"estimated_resistor_mismatch": "why, with | in it"},
        )
        self.assertEqual(
            overridden(
                [
                    "gf180mcuD|estimated_resistor_mismatch|why | this",
                    "sky130A|estimated_well_bias|another",
                ]
            ),
            {
                "gf180mcuD": {"estimated_resistor_mismatch": "why | this"},
                "sky130A": {"estimated_well_bias": "another"},
            },
        )
        self.assertEqual((declined([]), overridden([])), ({}, {}))

    def test_refuses_what_no_rule_writes(self) -> None:
        with self.assertRaisesRegex(ValueError, "isn't <estimate>"):
            declined(["estimated_resistor_mismatch"])
        with self.assertRaisesRegex(ValueError, "names estimated_x twice"):
            declined(["estimated_x|a", "estimated_x|b"])
        with self.assertRaisesRegex(ValueError, "isn't <pdk>"):
            overridden(["estimated_resistor_mismatch|why"])
        with self.assertRaisesRegex(ValueError, "names estimated_x on gf180mcuD twice"):
            overridden(["gf180mcuD|estimated_x|a", "gf180mcuD|estimated_x|b"])


class TransientFiguresTest(unittest.TestCase):
    def test_reads_figures_by_pdk_and_class(self) -> None:
        self.assertEqual(
            transient_figures(
                [
                    "gf180mcuD|core|1.05|0.05|why, with | in it",
                    "sky130A|core|1.1|0.05|another",
                    "sky130A|thick_oxide|1.2|0.1|a third",
                ]
            ),
            {
                "gf180mcuD": {"core": TransientFigure(1.05, 0.05, "why, with | in it")},
                "sky130A": {
                    "core": TransientFigure(1.1, 0.05, "another"),
                    "thick_oxide": TransientFigure(1.2, 0.1, "a third"),
                },
            },
        )
        self.assertEqual(transient_figures([]), {})

    def test_refuses_what_no_rule_writes(self) -> None:
        for argument in (
            "sky130A|core|1.1|0.05",
            "|core|1.1|0.05|why",
            "sky130A||1.1|0.05|why",
        ):
            with self.subTest(argument=argument):
                with self.assertRaisesRegex(ValueError, r"isn't <pdk>\|<class>"):
                    transient_figures([argument])
        with self.assertRaisesRegex(ValueError, "names core on sky130A twice"):
            transient_figures(["sky130A|core|1.1|0.05|a", "sky130A|core|1.2|0.1|b"])
        with self.assertRaises(ValueError):
            transient_figures(["sky130A|core|high|0.05|why"])


class ListedTest(unittest.TestCase):
    def _write(
        self, directory: Path, name: str, msg: exceptions_pb2.CheckExceptions
    ) -> str:
        path = directory / name
        path.write_bytes(msg.SerializeToString())
        return str(path)

    def test_reads_entries_and_unchecked(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            em = self._write(
                root,
                "em.binpb",
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="vdd: m3",
                            why="why | with pipe\nand newline",
                            at_most=1.3,
                        ),
                    ],
                ),
            )
            matching = self._write(
                root,
                "matching.binpb",
                exceptions_pb2.CheckExceptions(
                    check="matching",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="M1/M2: dummies", why="accepted"
                        ),
                    ],
                ),
            )
            zero_bound = self._write(
                root,
                "zero.binpb",
                exceptions_pb2.CheckExceptions(
                    check="voltages",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="outp: overshoot", why="explicit zero", at_most=0.0
                        ),
                    ],
                ),
            )
            drops = self._write(
                root,
                "drops.binpb",
                exceptions_pb2.CheckExceptions(
                    check="drops",
                    unchecked_why="clocked comparator",
                ),
            )
            entries, opted_out = listed(
                [
                    f"electromigration|{em}",
                    f"matching|{matching}",
                    f"voltages|{zero_bound}",
                    f"drops|{drops}",
                ],
                ("electromigration", "matching", "voltages", "drops", "symmetry"),
                locate=Path,
            )
            self.assertEqual(
                entries,
                {
                    "electromigration": {
                        "vdd: m3": Entry("why | with pipe\nand newline", 1.3)
                    },
                    "matching": {"M1/M2: dummies": Entry("accepted", None)},
                    "voltages": {"outp: overshoot": Entry("explicit zero", 0.0)},
                    "drops": {},
                    "symmetry": {},
                },
            )
            self.assertIsNotNone(entries["voltages"]["outp: overshoot"].at_most)
            self.assertEqual(entries["voltages"]["outp: overshoot"].at_most, 0.0)
            self.assertEqual(opted_out, {"drops": "clocked comparator"})

    def test_refuses_invalid_arguments_and_mismatched_messages(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            em = self._write(
                root,
                "em.binpb",
                exceptions_pb2.CheckExceptions(check="electromigration"),
            )
            dup = self._write(
                root,
                "dup.binpb",
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    items=[
                        exceptions_pb2.ExtractedItem(name="vdd: m1", why="a"),
                        exceptions_pb2.ExtractedItem(name="vdd: m1", why="b"),
                    ],
                ),
            )
            checks = ("electromigration", "matching")
            with self.assertRaisesRegex(ValueError, "isn't <check>"):
                listed(["electromigration"], checks, locate=Path)
            with self.assertRaisesRegex(
                ValueError, "names 'drc', which this test doesn't"
            ):
                listed([f"drc|{em}"], checks, locate=Path)
            with self.assertRaisesRegex(ValueError, "names electromigration twice"):
                listed(
                    [f"electromigration|{em}", f"electromigration|{em}"],
                    checks,
                    locate=Path,
                )
            with self.assertRaisesRegex(ValueError, "is for 'electromigration'"):
                listed([f"matching|{em}"], checks, locate=Path)
            with self.assertRaisesRegex(
                ValueError, "lists electromigration's vdd: m1 twice"
            ):
                listed([f"electromigration|{dup}"], checks, locate=Path)
            missing = root / "missing.binpb"
            with self.assertRaisesRegex(
                ValueError,
                r"cannot read CheckExceptions for electromigration.*missing\.binpb",
            ):
                listed([f"electromigration|{missing}"], checks, locate=Path)
            corrupt = root / "corrupt.binpb"
            corrupt.write_bytes(b"\xff\xff\xff\xff")
            with self.assertRaisesRegex(
                ValueError,
                r"corrupt CheckExceptions for electromigration.*corrupt\.binpb",
            ):
                listed([f"electromigration|{corrupt}"], checks, locate=Path)


class ListedChildrenTest(unittest.TestCase):
    def test_reads_children_entries_and_unchecked(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            inv = root / "inv.binpb"
            inv.write_bytes(
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="vdd: m1", why="why | child", at_most=1.5
                        ),
                    ],
                ).SerializeToString()
            )
            buf = root / "buf.binpb"
            buf.write_bytes(
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    unchecked_why="no DC state",
                ).SerializeToString()
            )
            entries, opted_out = listed_children(
                [
                    f"//t:inverter|electromigration|{inv}",
                    f"//t:buffer|electromigration|{buf}",
                ],
                ("electromigration",),
                locate=Path,
            )
            self.assertEqual(
                entries,
                {
                    "//t:inverter": {
                        "electromigration": {"vdd: m1": Entry("why | child", 1.5)}
                    },
                    "//t:buffer": {"electromigration": {}},
                },
            )
            self.assertEqual(
                opted_out, {"//t:buffer": {"electromigration": "no DC state"}}
            )
            with self.assertRaisesRegex(ValueError, "isn't <target>"):
                listed_children(["no_separator"], ("electromigration",), locate=Path)
            missing = root / "missing.binpb"
            with self.assertRaisesRegex(
                ValueError,
                r"cannot read CheckExceptions for electromigration.*missing\.binpb",
            ):
                listed_children(
                    [f"//t:inverter|electromigration|{missing}"],
                    ("electromigration",),
                    locate=Path,
                )
            corrupt = root / "corrupt.binpb"
            corrupt.write_bytes(b"\xff\xff\xff\xff")
            with self.assertRaisesRegex(
                ValueError,
                r"corrupt CheckExceptions for electromigration.*corrupt\.binpb",
            ):
                listed_children(
                    [f"//t:inverter|electromigration|{corrupt}"],
                    ("electromigration",),
                    locate=Path,
                )


class BoundaryTest(unittest.TestCase):
    """What crosses to the crate and back: each str's code points as they
    are, the types read before anything runs, and each refusal raised and
    chained as listing.py raised it."""

    def test_a_str_s_code_points_cross_whole(self) -> None:
        """Of a filesystem whose encoding isn't UTF-8, Python's argv holds a
        surrogate of each byte, "\\udcc3\\udca9" of "é"'s two; and a lone
        surrogate past those that `os.fsencode` encodes is a str too."""
        for value in ("\udcc3\udca9\udcff", "\ud800", "é\udcff", "\U0001f600"):
            self.assertEqual(declined([f"e|{value}"]), {"e": value})
        with self.assertRaises(ValueError) as raised:
            declined(["\udcc3|x", "\udcc3|y"])
        self.assertEqual(
            str(raised.exception), "--declined-estimate names \udcc3 twice"
        )

    def test_types_are_read_before_anything_runs(self) -> None:
        """The binding takes an exact list of exact bytes, not a list of
        ints; and `checks` is read before `arguments`, as listing.py read
        them."""
        with self.assertRaises(TypeError):
            _listing.declined([[97, 124, 98]])
        iterated: list[str] = []

        class Arguments(list[str]):
            def __iter__(self):  # noqa: ANN204 - a list's own.
                iterated.append("arguments")
                return super().__iter__()

        with self.assertRaises(TypeError):
            listed(Arguments(["x|y"]), 3)  # ty: ignore[invalid-argument-type]
        self.assertEqual(iterated, [])

    def test_a_refusal_s_chain_is_listing_py_s(self) -> None:
        """A file that doesn't decode is refused from protobuf's DecodeError,
        itself raised while the caller's handler handled its own; and an
        OSError whose words fail fails with that."""
        with tempfile.TemporaryDirectory() as directory:
            bad = Path(directory) / "bad.binpb"
            bad.write_bytes(b"\xff")
            outer = LookupError("outer")
            try:
                raise outer
            except LookupError:
                with self.assertRaises(ValueError) as raised:
                    listed(["drops|bad"], ["drops"], locate=lambda _: bad)
            cause = raised.exception.__cause__
            self.assertIsInstance(cause, DecodeError)
            assert cause is not None
            self.assertIs(cause.__context__, outer)
            self.assertIs(raised.exception.__context__, cause)

        class Unspeakable(OSError):
            def __str__(self) -> str:
                raise KeyError("its words")

        def locate(_: str) -> Path:
            raise Unspeakable()

        with self.assertRaises(KeyError) as raised_key:
            listed(["drops|x"], ["drops"], locate=locate)
        self.assertIsInstance(raised_key.exception.__context__, Unspeakable)

    def test_an_unread_file_s_error_keeps_its_own_context(self) -> None:
        """An OSError that `locate` raised while it handled a KeyError keeps
        that KeyError as its context, inside a caller's own handler."""

        def locate(_: str) -> Path:
            try:
                raise KeyError("looked up")
            except KeyError:
                raise FileNotFoundError("not there") from None

        try:
            raise LookupError("outer")
        except LookupError:
            with self.assertRaises(ValueError) as raised:
                listed(["drops|x"], ["drops"], locate=locate)
        unread = raised.exception.__cause__
        self.assertIsInstance(unread, FileNotFoundError)
        assert unread is not None
        self.assertIsInstance(unread.__context__, KeyError)
        self.assertTrue(unread.__suppress_context__)

    def test_a_path_is_named_only_where_its_bytes_don_t_decode(self) -> None:
        """A path whose words fail but whose bytes read is read, as
        listing.py named a path only in a corrupt file's refusal."""
        with tempfile.TemporaryDirectory() as directory:
            good = Path(directory) / "good.binpb"
            good.write_bytes(
                exceptions_pb2.CheckExceptions(check="drops").SerializeToString()
            )

            class Unnamed:
                """A path whose bytes read and whose words fail."""

                def read_bytes(self) -> bytes:
                    return good.read_bytes()

                def __str__(self) -> str:
                    raise KeyError("its words")

            unnamed = Unnamed()
            self.assertEqual(
                listed(
                    ["drops|g"],
                    ["drops"],
                    locate=lambda _: unnamed,  # ty: ignore[invalid-argument-type]
                ),
                ({"drops": {}}, {}),
            )


class TypeNameTest(unittest.TestCase):
    """A refused value's type is named as an exact str, without a hook of
    its metaclass's or of its name's (`type_name`), so that `a_float` and
    `a_pin` refuse with their TypeError."""

    def test_no_hook_runs(self) -> None:
        class Meta(type):
            def __getattribute__(cls, name: str) -> object:
                raise RuntimeError(f"{name} read")

        class Figure(metaclass=Meta):
            pass

        class Name(str):
            def __format__(self, spec: str) -> str:
                raise RuntimeError("__format__ ran")

        class Pin:
            pass

        Pin.__name__ = Name("Pin")
        self.assertEqual(listing.type_name(Figure()), "Figure")
        self.assertIs(type(listing.type_name(Pin())), str)
        for value in (Figure(), Pin()):
            with self.assertRaisesRegex(TypeError, "is a float, not (Figure|Pin)"):
                listing.a_float(value, "a figure")
            with self.assertRaises(TypeError):
                listing.a_pin(value)  # ty: ignore[invalid-argument-type]


if __name__ == "__main__":
    unittest.main()
