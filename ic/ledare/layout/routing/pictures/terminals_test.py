"""A passive row's labels in a picture (pictures.md, "Passive terminals"):
its devices' terminals by the schematic's names (``R1.a``), which a via
lands on, anywhere within the terminal's metal, and a run starts at; and
what the layout makes of resistor rows (`Layout.place_rows`): the
schematic's pairs, which they must mirror, and their strips, drawn once."""

from __future__ import annotations

import unittest
from collections.abc import Sequence

from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    clear,
    resistors,
    row,
    tap,
)
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    parse,
)
from ic.ledare.layout.routing.pictures.resistor_cases import (
    CASES,
    CHAIN,
    PAIR,
    chain,
    pair,
)
from ic.ledare.layout.routing.pictures.sources import Source
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    edit_outcomes,
    summary,
)
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import Mirrored, Symmetric
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
    supply,
)

_PDKS = ("gf180mcuD", "sky130A")

# What explain lists of the chain's contacts on gf180mcuD: its terminals,
# left to right, a resistor's two at its x, a before b, each with its net
# and the label that takes it.
CHAIN_CONTACTS = """\
  chain terminal
      -2.10  R0.a (vin)      L3C13 R0.a
      -2.10  R0.b (top1)     L5C13 R0.b
      -0.70  R1.a (top1)     L5C21 R1.a
      -0.70  R1.b (out)      L3C21 R1.b
       0.70  R2.a (out)      L3C48 R2.a
       0.70  R2.b (bottom1)  L5C36 R2.b
       2.10  R3.a (bottom1)  L5C44 R3.a
       2.10  R3.b (vss)      L3C56 R3.b"""


def _placed(name: str, pdk_name: str = "gf180mcuD") -> tuple[Layout, NativeRows]:
    pdk = pdks.load(pdk_name)
    layout = Layout(CASES[name].block(pdk), pdk)
    return layout, CASES[name].place(layout)


def _expanded(name: str, text: str | None = None) -> Expansion:
    case = CASES[name]
    _, native = _placed(name)
    picture = parse(case.text if text is None else text)
    return expand(picture, native, name=name, symmetry=case.symmetry)


class ParseTest(unittest.TestCase):
    def test_a_terminal_is_a_label_of_its_own(self) -> None:
        picture = parse(CHAIN)
        terminals = sorted(
            (lb.text, lb.line) for lb in picture.labels if lb.kind == "terminal"
        )
        self.assertEqual(
            terminals,
            [
                ("R0.a", 2),
                ("R0.b", 4),
                ("R1.a", 4),
                ("R1.b", 2),
                ("R2.a", 2),
                ("R2.b", 4),
                ("R3.a", 4),
                ("R3.b", 2),
            ],
        )
        (r0a,) = [lb for lb in picture.labels if lb.text == "R0.a"]
        self.assertEqual((r0a.device, r0a.arrow), (("R0", "a"), None))
        for text in (CHAIN, PAIR):
            self.assertEqual(parse(text).formatted(), text.strip("\n") + "\n")

    def test_a_terminal_has_no_arrow_and_stands_in_its_rows_brackets(self) -> None:
        for text, message in (
            (
                "r  [ R1.a↑ ]\n   [─ vss ─]",
                "R1.a names a passive device's terminal, which has no arrow",
            ),
            ("r  [ R1.a v ]\n   [─ vss ──]", "which has no arrow"),
            ("r  [ R1.a :  ]\n   [─ vss ───]", "which has no arrow"),
            (
                "     R1.a\nr  [       ]\n   [─ vss ─]",
                "stands within its row's brackets",
            ),
        ):
            with self.subTest(text=text):
                with self.assertRaisesRegex(PictureError, message):
                    parse(text)


class ExpandTest(unittest.TestCase):
    def test_a_via_lands_on_the_terminal_and_a_run_starts_at_it(self) -> None:
        expansion = _expanded("chain")
        nodes = {n.name: n for n in expansion.graph.nodes}
        landing = nodes["chain.R0.a.landing"]
        assert isinstance(landing, core.Via)
        self.assertEqual(
            (landing.bottom, landing.top, landing.at), ("m1", "m3", "chain.R0.a.pin")
        )
        pin = nodes["chain.R0.a.pin"]
        assert isinstance(pin, core.Pin)
        self.assertEqual(pin.source, "chain.R0.a")
        # The m1 runs between two terminals' labels, each from a pin of its
        # own terminal.
        sources = {
            n.name: n.source for n in expansion.graph.nodes if isinstance(n, core.Pin)
        }
        joints = sorted(
            (sources[s.start], sources[s.end])
            for s in expansion.graph.segments
            if s.start in sources and s.end in sources
        )
        self.assertEqual(
            joints, [("chain.R0.b", "chain.R1.a"), ("chain.R2.b", "chain.R3.a")]
        )
        self.assertIn(
            ((2, 16), "• landing on chain's R0.a (vin), m1 to m3"), expansion.notes
        )

    def test_explain_lists_the_terminals_among_the_contacts(self) -> None:
        # A row of resistors' contacts are its terminals, left to right by
        # their labels, each with its net and the labels that take it.
        text = _expanded("chain").explain("gf180mcuD")
        listing = text.split("\nContacts on gf180mcuD, left to right: ")[1]
        listing = listing.split("\nClaims that the contacts contradict")[0]
        self.assertEqual(listing.split("\n", 1)[1], CHAIN_CONTACTS)

    def test_what_a_terminal_label_cant_say(self) -> None:
        # The lines of the text, the header first.
        lines = CHAIN.strip("\n").splitlines()

        def edited(line: int, old: str, new: str) -> str:
            changed: list[str] = list(lines)
            assert old in changed[line], (changed[line], old)
            changed[line] = changed[line].replace(old, new, 1)
            return "\n".join(changed)

        below = "\n".join([*lines, "          [" + " " * 51 + "]"])
        for text, message in (
            (
                edited(5, "R0.b ── R1.a", "R0.b ━━ R1.a"),
                "starts at the terminal, on its metal, m1, not m2",
            ),
            (edited(5, "R0.b ── R1.a", "R9.b ── R1.a"), "chain has no terminal R9.b"),
            (edited(5, "R0.b ── R1.a", "R0.b    R1.a"), "R0.b touches nothing"),
            (below, "chain is a row of resistors, whose last line is its tap's rail"),
        ):
            with self.subTest(message=message):
                with self.assertRaisesRegex(PictureError, message):
                    _expanded("chain", text)

    def test_a_label_on_the_wrong_line(self) -> None:
        # R0.b is at R0's bottom: its label stands below the row's first
        # line, above the rail's.
        text = CHAIN.replace("[ R0.a•   R1.b", "[ R0.b•   R1.b").replace(
            "[ R0.b ── R1.a", "[ R0.a ── R1.a"
        )
        with self.assertRaisesRegex(
            PictureError,
            "R0.b is at R0's bottom, so its label stands on a line of chain below "
            "its first and above its rail's, lines 4 to 5",
        ):
            _expanded("chain", text)

    def test_a_landing_on_a_terminal_joins_a_layer_above_it(self) -> None:
        text = CHAIN.replace("R0.b ── R1.a", "R0.b•── R1.a")
        with self.assertRaisesRegex(
            PictureError, "a landing on R0.b joins m1 alone, which a via can't"
        ):
            _expanded("chain", text)

    def test_a_terminal_is_a_resistor_rows(self) -> None:
        lines = PAIR.strip("\n").splitlines()
        pair_line = next(k for k, line in enumerate(lines) if line.startswith("pair"))
        lines[pair_line] = lines[pair_line].replace("[      ", "[ M1.a•", 1)
        with self.assertRaisesRegex(
            PictureError,
            "M1.a names a passive device's terminal, but pair is no passive row",
        ):
            _expanded("pair", "\n".join(lines))

    def test_rows_strap_to_tap_rows_rails_only(self) -> None:
        # The pair's sources can't strap up to the loads' rail, their body.
        lines = PAIR.strip("\n").splitlines()
        pair_line = next(k for k, line in enumerate(lines) if line.startswith("pair"))
        lines[pair_line] = lines[pair_line].replace("[         ", "[ tail.sd↑", 1)
        with self.assertRaisesRegex(PictureError, "no tap row up from pair"):
            _expanded("pair", "\n".join(lines))


class DrawTest(unittest.TestCase):
    def test_landings_and_runs_stand_within_their_terminals(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native = _placed("chain", pdk)
                case = CASES["chain"]
                drawn = draw(
                    layout, expand(case.routing(), native, name="chain"), native
                )
                layout.finish()
                at = {n: (x, y) for n, x, y in drawn.lowered.points}
                (placed,) = native.rows
                for pin, source in (
                    ("chain.R0.a.pin", ("R0", "a")),
                    ("chain.R0.b.pin", ("R0", "b")),
                    ("chain.R1.a.pin", ("R1", "a")),
                ):
                    terminal = placed.terminal(*source)
                    assert terminal is not None
                    x, y = at[pin]
                    rect = terminal.shape.rect
                    self.assertTrue(
                        rect.x0 < x < rect.x1 and rect.y0 < y < rect.y1,
                        (pin, rect, x, y),
                    )
                # The landing's m1 pad within R0.a's metal.
                terminal = placed.terminal("R0", "a")
                assert terminal is not None
                pads = [
                    shape
                    for name, shape in drawn.lowered.shapes
                    if name == "chain.R0.a.landing" and shape.layer == "m1"
                ]
                self.assertTrue(pads)
                for pad in pads:
                    self.assertTrue(
                        terminal.shape.rect.contains(pad.rect), (pad, terminal)
                    )
                self.assertEqual(layout.drawn, {"R0": 1, "R1": 1, "R2": 1, "R3": 1})

    def test_the_loads_vdd_stands_on_the_axis(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout, native = _placed("pair", pdk)
                case = CASES["pair"]
                expansion = expand(
                    case.routing(), native, name="pair", symmetry=case.symmetry
                )
                self.assertEqual(expansion.asymmetric, ())
                drawn = draw(layout, expansion, native)
                layout.finish()
                at = {n: (x, y) for n, x, y in drawn.lowered.points}
                x, y = at["via.T.loads"]
                self.assertEqual(x, 0)
                # The routing widened the gap below the loads, which moved
                # with the rows placed again: the via stands on R1.a there.
                widened = layout.native_rows
                assert widened is not None
                gap = widened.rows[0].envelope.y0 - widened.rows[1].envelope.y1
                placed = native.rows[0].envelope.y0 - native.rows[1].envelope.y1
                self.assertGreater(gap, placed)
                terminal = widened.rows[0].terminal("R1", "a")
                assert terminal is not None
                self.assertTrue(terminal.shape.rect.y0 < y < terminal.shape.rect.y1)


def _unpaired(pdk: pdks.Pdk) -> Block:
    """The pair's loads without their pairing: the circuit is symmetric, so
    a layout that mirrors them asks for it to be declared."""
    core_class = pdk.device_class("core")
    device = core_class.nmos(w=2000, l=core_class.min_length_nm, fingers=2)
    load = pdk.resistor_class("poly_high").resistor(l=5000)
    netlist = Netlist()
    netlist.add("M1", device, d="outn", g="inp", s="vss", b="vss")
    netlist.add("M2", device, d="outp", g="inn", s="vss", b="vss")
    netlist.add("R1", load, a="vdd", b="outn", body="vss")
    netlist.add("R2", load, a="vdd", b="outp", body="vss")
    return netlist.build(
        "unpaired",
        [
            supply("vdd"),
            inp("inp"),
            inp("inn"),
            out("outp"),
            out("outn"),
            ground("vss"),
        ],
    )


def _written_round(pdk: pdks.Pdk) -> Block:
    """A symmetric pair of resistors whose ends the schematic writes the
    other way round, as a resistor's ends may be in a symmetry: R2's a is
    on outp where R1's is on vdd."""
    one = pdk.resistor_class("poly_high").resistor(l=2000)
    netlist = Netlist()
    netlist.add("R1", one, a="vdd", b="outn", body="vss")
    netlist.add("R2", one, a="outp", b="vdd", body="vss")
    netlist.add_intents(Symmetric(("R1", "R2")))
    return netlist.build(
        "written_round",
        [inout("outp"), inout("outn"), supply("vdd"), ground("vss")],
    )


def _mirrored_loads(pdk: pdks.Pdk) -> Block:
    """A current mirror's resistor loads, mirrored to match them in a
    circuit that isn't symmetric: x, the diode's drain, and out have no
    mirror image, vdd is its own."""
    core_class = pdk.device_class("core")
    device = core_class.nmos(w=2000, l=core_class.min_length_nm)
    one = pdk.resistor_class("poly_high").resistor(l=2000)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="out", g="x", s="vss", b="vss")
    netlist.add("R1", one, a="vdd", b="x", body="vss")
    netlist.add("R2", one, a="vdd", b="out", body="vss")
    netlist.add_intents(Mirrored(("M1", "M2")), Mirrored(("R1", "R2")))
    return netlist.build("mirrored_loads", [out("out"), supply("vdd"), ground("vss")])


class LayoutTest(unittest.TestCase):
    def test_a_mirrored_pair_is_turned_by_its_nets(self) -> None:
        # A resistor's ends are either way round in the circuit's symmetry,
        # so its mirror image is turned by the nets at its ends, not by
        # their letters.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(_written_round(pdk), pdk)
        with self.assertRaisesRegex(
            LayoutError,
            "R1 and R2 are mirror images, but R1's top is on vdd and R2's on "
            r"outp, which isn't vdd's mirror image, vdd: turn R2 over \(name it "
            r"in flipped\), or R1",
        ):
            layout.place_rows(resistors("R1 | R2", name="loads"))
        for flipped in (("R2",), ("R1",)):
            with self.subTest(flipped=flipped):
                layout = Layout(_written_round(pdk), pdk)
                layout.place_rows(resistors("R1 | R2", name="loads", flipped=flipped))
        # A mirrored pair's nets that have a mirror image face it: vdd its
        # own, where x and out, which have none, may stand anywhere.
        layout = Layout(_mirrored_loads(pdk), pdk)
        layout.place_rows(resistors("R1 | R2", name="loads"))
        layout = Layout(_mirrored_loads(pdk), pdk)
        with self.assertRaisesRegex(
            LayoutError,
            "R1's top is on vdd and R2's on out, which isn't vdd's mirror image, "
            r"vdd: turn R2 over \(leave it out of flipped\), or R1",
        ):
            layout.place_rows(resistors("R1 | R2", name="loads", flipped=("R2",)))

    def test_a_resistor_is_drawn_once(self) -> None:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(chain(pdk), pdk)
        layout.resistors("R1")
        with self.assertRaisesRegex(LayoutError, "R1 is drawn more than once"):
            layout.place_rows(resistors("R0 R1 R2 R3", name="chain"))
        layout = Layout(chain(pdk), pdk)
        layout.place_rows(resistors("R0 R1 R2 R3", name="chain"))
        with self.assertRaisesRegex(LayoutError, "R1 is drawn more than once"):
            layout.resistors("R1")

    def test_the_schematics_pairs_are_mirrored(self) -> None:
        # Whether or not another row has an axis: a row of resistors names
        # each once, so one without an axis mirrors no pair.
        pdk = pdks.load("gf180mcuD")
        for pair_row in ("M1 | M2", "M1 M2"):
            with self.subTest(pair_row=pair_row):
                layout = Layout(pair(pdk), pdk)
                with self.assertRaisesRegex(
                    LayoutError,
                    r"resistors\('R1 R2', name='loads'\): the schematic pairs R1 "
                    "with R2, but R1 is in no row with an axis",
                ) as raised:
                    layout.place_rows(
                        resistors("R1 R2", name="loads"),
                        row(pair_row, name="pair", sd="up"),
                        tap("vss", name="vss"),
                    )
                # Where no row has an axis, the pair of transistors isn't
                # checked.
                if pair_row == "M1 M2":
                    self.assertNotIn("M1", str(raised.exception))

    def test_a_mirrored_pair_is_declared(self) -> None:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(_unpaired(pdk), pdk)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), which with \(R1, R2\) is a symmetry|"
            r"the rows mirror \(M1, M2\), \(R1, R2\), which is a symmetry",
        ):
            layout.place_rows(
                resistors("R1 | R2", name="loads"),
                row("M1 | M2", name="pair", sd="up"),
                tap("vss", name="vss"),
            )

    def test_clear_keeps_rows_of_transistors_clear(self) -> None:
        layout, _ = _placed("pair")
        with self.assertRaisesRegex(LayoutError, "loads is a row of resistors"):
            layout.state(clear("loads", "pair"))


# Every edit of the cases' pictures that the tools accept, on gf180mcuD:
# none changes the routing. The loads' row is ordered against the outputs'
# columns past vdd's column and via within its brackets on each of its
# lines, so that deleting its blank line, the only one where nothing stands
# between them, keeps the order.
EDITS = {
    "pair": """
PAIR
  PAIR: 22 same, 77 symmetry
    moves and swaps: 19 symmetry
    symmetry: insert_columns 12-34 37-59 61-79, delete_columns 12-14 35 36 43 53-55 76-78, move_column 19>(12-15 21-23) 45>(37 47 54) 71>(68-70 76-79), swap_columns 25>27 63>65
""",
    "chain": """
CHAIN
  CHAIN: 70 same
    moves and swaps: 1 same
""",
    "between": """
BETWEEN
  BETWEEN: 21 same, 57 symmetry
    moves and swaps: 3 symmetry
    symmetry: insert_columns 12-30 35 41-50 57-71, delete_columns 12 13 21-24 58-61 69 70, move_column 41>(43), swap_columns 25>27 55>57
""",
}


class EditTest(unittest.TestCase):
    def test_every_accepted_edit_keeps_the_routing(self) -> None:
        for name, case in CASES.items():
            with self.subTest(name=name):
                _, native = _placed(name)

                def expanded(
                    picture: Picture,
                    symmetry: Sequence[Symmetry],
                    native: NativeRows = native,
                    name: str = name,
                ) -> Expansion:
                    return expand(picture, native, name=name, symmetry=symmetry)

                composition = Composition((name.upper(),))
                outcomes = edit_outcomes(
                    [Source(name.upper(), case.text)],
                    composition,
                    expanded,
                    case.symmetry,
                )
                self.assertEqual(
                    summary(composition, outcomes), EDITS[name].lstrip("\n")
                )


if __name__ == "__main__":
    unittest.main()
