"""Tests of reading what a block lists for its checks (listing.py)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ledare import exceptions_pb2
from ledare.listing import (
    Entry,
    TransientFigure,
    declined,
    listed,
    listed_children,
    overridden,
    transient_figures,
)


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


if __name__ == "__main__":
    unittest.main()
