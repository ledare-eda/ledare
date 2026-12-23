# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's wiring ablation of the buffer's delays after layout: by its plan's
listing, the cases of the extraction and the one session that is the check's, of
all of the wiring; and by its tables, a figure of each case, whose effects are
those of a gate's loads, and which its text gives as figures.arrow does."""

import itertools
import re
import sys
import unittest

from ledare.spec.look.dumped import located
from ledare.spec.look.tables import Tables, open_runfile, unit

TABLES: Tables | None = None
PLAN = ""

# The buffer's nets, its input, its first stage's output and its own.
NETS = ["a", "mid", "vdd", "vss", "y"]

QUERIES = ["delay", "fewer"]

FEMTO = {"fF": 1.0, "aF": 1e-3, "zF": 1e-6}


def listing() -> list[str]:
    with open(located(PLAN), encoding="utf-8") as listed:
        return listed.read().splitlines()


def cases(query: str) -> list[tuple[str, float | None]]:
    """The cases that the listing gives of `query`, each its name and what it
    leaves out, in fF, by its place."""
    lines = listing()
    (start,) = [k for k, line in enumerate(lines) if line.startswith(f"query {query}:")]
    found: list[tuple[str, float | None]] = []
    for line in lines[start + 2 :]:
        listed = re.fullmatch(r"    (\d+) ([^,]+)(?:, (\S+) (\S+))?", line)
        if not listed:
            break
        place, name, size, unit = listed.groups()
        assert int(place) == len(found), line
        found.append((name, float(size) * FEMTO[unit] if size else None))
    return found


def effects(query: str, field: str) -> dict[str, float]:
    """What each case of `query` changes the delay `field` by, in s."""
    assert TABLES is not None
    calls = [c for c in TABLES.calls.to_pylist() if c["query"] == query]
    assert {c["status"] for c in calls} == {"measured"}, calls
    values = {
        str(f["call"]): float(f["value"])
        for f in TABLES.figures.to_pylist()
        if f["query"] == query and f["field"] == field
    }
    delays = [values[f"{query}/0/delays/{place}"] for place in range(len(calls))]
    return {
        name: delay - delays[0]
        for (name, _), delay in zip(cases(query), delays, strict=True)
    }


# A case's row of a figure's text: its name, what it takes out, its figure and
# the figure's difference from all of the wiring's.
ROW = re.compile(
    r"  (\S+(?: \S+)?)(?: {3,}(\S+) ([afz]F))? {3,}(\S+) ps(?: {3,}(\S+))?"
)


class WiringTest(unittest.TestCase):
    def test_the_plan_lists_the_cases_and_what_each_leaves_out(self) -> None:
        found = cases("delay")
        names = [name for name, _ in found]
        self.assertEqual(names[:4], ["all wiring", "no wiring", "C", "R"])
        classes = {name: size for name, size in found if "|" in name}
        self.assertEqual(names[4 + len(classes) :], [f"R {net}" for net in NETS])
        for name in classes:
            first, second = name.removeprefix("C ").split("|")
            self.assertIn(first, NETS)
            self.assertIn(second, NETS)
            self.assertLess(first, second)
        sizes = [size for size in classes.values() if size is not None]
        self.assertEqual(sizes, sorted(sizes, reverse=True))
        total = dict(found)["C"]
        assert total is not None
        self.assertAlmostEqual(sum(sizes), total, delta=0.05)
        # The largest two apart are the first two of every class.
        self.assertEqual(
            [name for name, _ in cases("fewer")],
            names[:6] + ["C rest"] + names[4 + len(classes) :],
        )

    def test_a_call_says_what_it_goes_without_and_all_wiring_is_the_checks(
        self,
    ) -> None:
        lines = listing()
        largest = cases("delay")[4][0]
        for place, words in [(1, ", no wiring"), (2, ", without C")] + [
            (4, f", without {largest}")
        ]:
            at = lines.index(f"  call delay/0/delays/{place}")
            self.assertTrue(lines[at + 2].endswith(words), lines[at + 2])
        whole = lines.index("  call delay/0/delays/0")
        self.assertEqual(
            lines[whole + 1].split(": ", 1)[1], lines[whole + 2].split(": ", 1)[1]
        )
        checked = [
            line.split(", of calls ", 1)[1]
            for line in lines
            if line.startswith("  session ")
            and line.endswith(": in the block's check's first round too")
        ]
        self.assertEqual(
            checked,
            [
                "delay/0/delays/0, fewer/0/delays/0: in the block's check's first round too"
            ],
        )

    def test_each_effect_is_of_a_load_and_the_classes_add_up(self) -> None:
        for field in ("rising", "falling"):
            found = effects("delay", field)
            # Each net's load slows a gate, and the wires' resistance too.
            self.assertLess(found["no wiring"], found["C"])
            self.assertLess(found["C"], -1e-11)
            self.assertLess(found["R"], 0.0)
            classes = sum(found[name] for name in found if "|" in name)
            self.assertAlmostEqual(classes / found["C"], 1.0, delta=0.1)
            # Between the supplies, whose ideal sources hold them, there is
            # nothing to slow.
            self.assertLess(abs(found["C vdd|vss"]), 1e-13)
            fewer = effects("fewer", field)
            for name, effect in fewer.items():
                if name != "C rest":
                    self.assertEqual(effect, found[name], name)
            apart = [name for name in fewer if "|" in name]
            self.assertAlmostEqual(
                fewer["C rest"] / (classes - sum(found[name] for name in apart)),
                1.0,
                delta=0.1,
            )

    def test_calls_have_their_case_and_what_it_takes_out(self) -> None:
        assert TABLES is not None
        for query in ("delay", "fewer"):
            calls = [c for c in TABLES.calls.to_pylist() if c["query"] == query]
            listed = cases(query)
            self.assertEqual(
                [c["wiring_ablation"] for c in calls], [name for name, _ in listed]
            )
            for call, (name, size) in zip(calls, listed, strict=True):
                farads = call["wiring_ablation_capacitance"]
                if size is None:
                    self.assertIsNone(farads, name)
                else:
                    self.assertAlmostEqual(farads * 1e15 / size, 1.0, delta=0.005)
        self.assertEqual(unit(TABLES.calls, "wiring_ablation_capacitance"), "F")

    def test_a_figures_text_is_what_figures_arrow_has(self) -> None:
        assert TABLES is not None
        root = TABLES.directory / "wiring_ablation"
        self.assertEqual(sorted(path.name for path in root.iterdir()), QUERIES)
        for query, field in itertools.product(QUERIES, ("rising", "falling")):
            text = (root / query / "delays" / f"{field}.txt").read_text()
            head, table = text.split("\n\n")
            wiring = [TABLES.wiring] if TABLES.wiring else []
            self.assertEqual(head.splitlines(), [field, *wiring])
            condition, headings, *lines, last = table.splitlines()
            self.assertTrue(condition.startswith("corner tt, "), condition)
            self.assertEqual(
                headings.split(), ["case", "takes", "out", "figure", "change"]
            )
            lines.remove("taken out of all wiring:")
            rows = [ROW.fullmatch(line) for line in lines]
            found = effects(query, field)
            sizes = dict(cases(query))
            names = []
            for row, line in zip(rows, lines, strict=True):
                assert row is not None, line
                name, size, prefixed, value, difference = row.groups()
                names.append(name)
                whole = self.figure(query, field)
                self.assertAlmostEqual(
                    float(value), (whole + found[name]) * 1e12, delta=0.006
                )
                if name != "all wiring":
                    self.assertAlmostEqual(
                        float(difference), found[name] * 1e12, delta=0.006
                    )
                self.assertEqual(
                    float(size) * FEMTO[prefixed] if size else None, sizes[name]
                )
            # Each kind by the size of its effect.
            by_effect = sorted(found, key=lambda name: -abs(found[name]))
            self.assertEqual(
                names,
                ["no wiring", "all wiring"]
                + ["C", *(name for name in by_effect if name.startswith("C "))]
                + ["R", *(name for name in by_effect if name.startswith("R "))],
            )
            sums = re.fullmatch(
                r"the classes add up to: C (\S+) of (\S+), R (\S+) of (\S+)", last
            )
            assert sums is not None, last
            for kind, (parts, whole) in zip(
                "CR", itertools.batched(map(float, sums.groups()), 2), strict=True
            ):
                self.assertAlmostEqual(whole, found[kind] * 1e12, delta=0.006)
                each = sum(e for name, e in found.items() if name[:2] == f"{kind} ")
                self.assertAlmostEqual(parts, each * 1e12, delta=0.006)

    def figure(self, query: str, field: str) -> float:
        """The delay `field` of `query` with all of the wiring, in s."""
        assert TABLES is not None
        (value,) = [
            float(f["value"])
            for f in TABLES.figures.to_pylist()
            if f["call"] == f"{query}/0/delays/0" and f["field"] == field
        ]
        return value


if __name__ == "__main__":
    # The tables' runfiles path, and the plan's script's, whose listing is
    # the text beside the script, of its stem (ledare/look.bzl).
    TABLES = open_runfile(sys.argv[1])
    PLAN = sys.argv[2].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
