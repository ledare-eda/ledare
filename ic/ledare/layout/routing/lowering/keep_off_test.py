"""Tests the keep-off (keep_off.py): the conflict that propagating the
discovery's choices finds (`keep_off._propagated`), each row that it shows of
the differences that rule an option out keeping the graph's object that it
comes from (`Row.source`); and its refusals of what it can't hold, each on
both sides of its boundary, of a request whose two matched MOSFETs, M1 and
M2, have a finger each, drawn before the routing in a row: a crossing's place
narrower than the grid, a gate's edge or a row pinned off it, gates less
than a grid square, an area past the 128 bits in which the rules measure it,
a crossing's band and a conflict's bound past the 64 bits in which their
messages hold them, and gates whose area passes the 64 bits in which the
drawing's check takes it."""

from __future__ import annotations

import unittest
from dataclasses import replace
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing import graph_pb2
from ic.ledare.layout.routing.lowering import keep_off, lowering_pb2, messages, passes
from ic.ledare.layout.routing.lowering.constraints import Constraints, Difference
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.lowering.results import (
    Clusters,
    Crossing,
    Decided,
    Found,
    band_unheld,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk.pdk import Pdk

TEXTPROTO = Path(__file__).parent / "testdata" / "drawing.txtpb"

# The largest int64.
MOST = 2**63 - 1


class PropagatedTest(unittest.TestCase):
    def test_a_conflicts_rows_keep_their_source(self) -> None:
        # p and q alike, a correspondence's equality, and r and s each at
        # most 50 nm past p: a choice of r or s 100 nm past q has no option
        # left, and the conflict shows the paths that rule each out, through
        # the equality, which keeps its source.
        c = Constraints(5)
        c.equal("p", "q", "p, q alike", source="alike")
        c.add("r", "p", -50, "r at most 50 nm past p")
        c.add("s", "p", -50, "s at most 50 nm past p")
        r_past: Difference = ("q", "r", 100, "r past q", ())
        s_past: Difference = ("q", "s", 100, "s past q", ())
        options: list[tuple[Difference, ...]] = [(r_past,), (s_past,)]
        pending = [(options, "r or s past q", "owner")]
        alive, conflict = keep_off._propagated(c, pending, False)
        self.assertEqual(alive, [[]])
        assert conflict is not None
        sources = {r.reason: r.source for r in conflict.rows}
        self.assertEqual(sources["p, q alike"], "alike")
        self.assertEqual(sources["r at most 50 nm past p"], "")


def _request(groups: str, same: str = "") -> Request:
    """The hand-written first request on sky130A, the block not finished,
    with M1 (d1, g, s) and M2 (d2, g, s) a matched group of ``groups``,
    ``nc``, ``eq`` or both, and a statement of the same metal of them, "e",
    of coverage ``same`` where it is given."""
    drawing = text_format.Parse(TEXTPROTO.read_text(), lowering_pb2.Drawing())
    m = drawing.first
    m.rules.CopyFrom(pdks.load("sky130A").descriptor)
    m.placed.frozen = False
    net = m.circuit.module.netlist
    for name, d in (("M1", "d1"), ("M2", "d2")):
        device = net.devices.add(name=name)
        device.mosfet.d, device.mosfet.g, device.mosfet.s = d, "g", "s"
        device.mosfet.b, device.mosfet.fingers, device.mosfet.multiplier = "b", 1, 1
    kinds = {
        "nc": circuit_pb2.MatchGroup.NO_UNRELATED_CONDUCTORS,
        "eq": circuit_pb2.MatchGroup.EQUAL_METAL_COVERAGE,
    }
    intent = net.intents.add()
    intent.match.members[:] = ["M1", "M2"]
    intent.match.geometry[:] = [kinds[k] for k in groups.split("+")]
    coverages = {"none": graph_pb2.SameMetal.NONE, "equal": graph_pb2.SameMetal.EQUAL}
    if same:
        m.graph.same_metals.add(
            name="e", members=["M1", "M2"], coverage=coverages[same]
        )
    return messages.request_of_message(m)


def _finger(x: int, length: int, height: int, d: str) -> list[Shape]:
    """A finger's channel from (x, 0), its poly, of g, and its diffusion, of
    s left of it and of ``d`` right of it."""
    return [
        Shape("diff", Rect(x, 0, x + length, height), ""),
        Shape("poly", Rect(x, -100, x + length, height + 100), "g"),
        Shape("diff", Rect(x - 200, 0, x, height), "s"),
        Shape("diff", Rect(x + length, 0, x + length + 200, height), d),
    ]


def _kept(
    request: Request,
    shapes: list[Shape],
    footprints: list[Footprint],
    *,
    row: int = 0,
    pinned: bool = True,
) -> list[keep_off.Gate]:
    """``kept_off`` of ``request`` and ``footprints``, ``shapes`` drawn
    before the routing, each in the row $row.r, at ``row``, which the
    Constraints pin where ``pinned``."""
    tech = Tech(Pdk(request.rules))
    c = Constraints(tech.grid, {"$row.r": row} if pinned else {})
    gates, _, _ = keep_off.kept_off(
        request,
        request.graph,
        c,
        footprints,
        shapes,
        {s: "$row.r" for s in shapes},
        {},
        {"$row.r": row},
        None,
        tech=tech,
    )
    return gates


def _column(half: int, y: str = "$row.r") -> Footprint:
    """A column of m2, a, ``2 half`` wide, its x free, across the row."""
    return Footprint(
        "col",
        "m2",
        "a",
        Expr("p.x", -half),
        Expr(y, -500),
        Expr("p.x", half),
        Expr(y, 1500),
    )


class RefusedTest(unittest.TestCase):
    def test_a_crossings_place_narrower_than_the_grid(self) -> None:
        # A column 2 x 248 nm wide across M1's gate, 500 wide: the place
        # where it stands from the gate's left edge plus 248 to its right
        # edge less 248 is 4 nm, less than sky130A's 5 nm grid; 2 x 247 nm
        # makes it 6.
        request = _request("eq", "equal")
        shapes = [*_finger(0, 500, 1000, "d1"), *_finger(1000, 500, 1000, "d2")]
        with self.assertRaisesRegex(
            LayoutError,
            r"^e: col \(m2, a\), over the gates of M1 and M2 from y = 0 to 1 um: "
            r"4 nm from x = 0.248 um to x = 0.252 um, where its edges meet a gate's, "
            r"less than the 5 nm grid on which the solve places it$",
        ):
            _kept(request, shapes, [_column(248)], pinned=False)
        self.assertEqual(len(_kept(request, shapes, [_column(247)], pinned=False)), 2)

    def test_a_gates_edge_off_the_grid_takes_its_share_off_the_grid(self) -> None:
        # M1's gate from x = 1 to 502, 1001 tall: a column of another net
        # across it crosses its edges, whose share of MP.10's 1 % is then off
        # the grid; 1000 tall, its edges' shares are on it.
        request = _request("nc")
        tall = [*_finger(1, 501, 1001, "d1"), *_finger(1000, 500, 1001, "d2")]
        with self.assertRaisesRegex(
            LayoutError,
            r"^no unrelated conductors over M1's gates: the routing crosses their "
            r"edges at x = 0.001 um, x = 0.502 um, off the 5 nm grid on which the "
            r"solve holds their share of MP.10's 1 %$",
        ):
            _kept(request, tall, [_column(100, "$zero")])
        whole = [*_finger(1, 501, 1000, "d1"), *_finger(1000, 500, 1000, "d2")]
        _kept(request, whole, [_column(100, "$zero")])

    def test_a_row_pinned_off_the_grid_under_a_crossing(self) -> None:
        # A track along the row, its y free: where the row is pinned off the
        # grid, 1 nm up, where it stands from the row is off the grid; 5 nm
        # up, on it.
        request = _request("eq", "equal")
        shapes = [*_finger(0, 500, 1000, "d1"), *_finger(1000, 500, 1000, "d2")]
        track = Footprint(
            "trk",
            "m1",
            "b",
            Expr("$zero", -500),
            Expr("q.y", -100),
            Expr("$zero", 2000),
            Expr("q.y", 100),
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"^e: trk \(m1, b\), along the gates of M1 and M2 from x = 0 to 1.5 um: "
            r"\$row.r pinned at 0.001 um, off the 5 nm grid on which the solve places "
            r"it$",
        ):
            _kept(request, shapes, [track], row=1)
        _kept(request, shapes, [track], row=5)

    def test_gates_less_than_a_grid_square(self) -> None:
        # Each member's gate 5 x 2 nm: less than sky130A's 25 nm2 grid square
        # in all; 5 x 5, a square each.
        request = _request("eq", "equal")
        flat = [*_finger(0, 5, 2, "d1"), *_finger(1000, 5, 2, "d2")]
        with self.assertRaisesRegex(
            LayoutError,
            r"^e: M1's and M2's gates each less than a 5 nm grid square in area, "
            r"which the solve's shares count$",
        ):
            _kept(request, flat, [])
        square = [*_finger(0, 5, 5, "d1"), *_finger(1000, 5, 5, "d2")]
        self.assertEqual(len(_kept(request, square, [])), 2)

    def test_an_area_past_the_rules_128_bits(self) -> None:
        # A gate nearly the whole plane, other nets' metal over it: its two
        # halves over 2^127 - 1 nm2, past what the rules measure an area in;
        # one half within it, which its halves measure exactly.
        big = MOST - 1000
        channel = Rect(-big, -big, big, big)
        top, bottom = Rect(-big, 0, big, big), Rect(-big, -big, big, 0)
        with self.assertRaisesRegex(
            LayoutError,
            r"^what, past the 128 bits in which the rules measure an area$",
        ):
            keep_off._union_held([top, bottom], channel, "what")
        self.assertEqual(keep_off._union_held([top], channel, "what"), 2 * big * big)
        self.assertGreater(channel.area, 2**127 - 1)
        small = Rect(0, 0, 10, 10)
        self.assertEqual(keep_off._union_held([Rect(0, 0, 5, 10)], small, "what"), 50)

    def test_a_crossings_band_past_64_bits(self) -> None:
        # Gates 2^63 - 808 nm above their row: the band that a column crosses
        # from 1000 more passes 64 bits. The keep-off holds the crossing
        # exact, and a decision's or a failure's message refuses it
        # (`band_unheld`); 5000 nm lower, a message holds it.
        request = _request("eq", "equal")
        shapes = [*_finger(0, 500, 1000, "d1"), *_finger(1000, 500, 1000, "d2")]

        def crossed(row: int) -> frozenset[Crossing]:
            column = Footprint(
                "col",
                "m2",
                "a",
                Expr("p.x", -100),
                Expr("$row.r", -row - 500),
                Expr("p.x", 100),
                Expr("$row.r", -row + 1500),
            )
            tech = Tech(Pdk(request.rules))
            _, _, found = keep_off.kept_off(
                request,
                request.graph,
                Constraints(tech.grid),
                [column],
                shapes,
                {s: "$row.r" for s in shapes},
                {},
                {"$row.r": row},
                None,
                tech=tech,
            )
            return found

        low = -(MOST - 807)
        (past,) = crossed(low)
        self.assertEqual((past.band.y0, past.band.y1), (MOST - 807, MOST + 193))
        words = (
            "e: the band that col (m2) crosses, 9223372036854775000 to "
            "9223372036854776000 nm from $row.r, past the 64 bits in which its "
            "message holds it"
        )
        self.assertEqual(band_unheld([past]), words)
        error = ConstraintError(kind="run_cycle")
        error.crossings = frozenset([past])
        refused = messages.failure_of(error)
        self.assertEqual(refused.WhichOneof("failure"), "refused")
        self.assertEqual(refused.refused.text, words)
        held = crossed(low + 5000)
        self.assertEqual(band_unheld(held), "")
        # A band's bottom past 64 bits, below them.
        (within,) = held
        below = replace(within, band=replace(within.band, y0=-MOST - 2))
        self.assertEqual(
            band_unheld([below]),
            "e: the band that col (m2) crosses, -9223372036854775809 to "
            "9223372036854771000 nm from $row.r, past the 64 bits in which its "
            "message holds it",
        )
        error.crossings = held
        self.assertEqual(messages.failure_of(error).WhichOneof("failure"), "conflict")
        with self.assertRaisesRegex(LayoutError, "^e: the band that col"):
            passes._decision(_decided(frozenset([past])), _CHOICES)

    def test_the_checks_gates_past_64_and_128_bits(self) -> None:
        # The drawing's check of equal coverage: two gates of 2^63 nm2 each,
        # which the matching test's shares measure as the Python's int, no
        # metal over them, pass; one half under m1, their shares part. A
        # gate of nearly 2^128 nm2 under two halves of m1, past the 128 bits
        # in which the rules measure an area, is refused; under the half
        # that M2's gate is in too, its share is measured.
        def gate(member: str, r: Rect) -> keep_off.Gate:
            at = Footprint(
                f"{member}'s gate",
                "diff",
                "",
                Expr("$zero", r.x0),
                Expr("$zero", r.y0),
                Expr("$zero", r.x1),
                Expr("$zero", r.y1),
            )
            return keep_off.Gate("e", "equal", member, r, at)

        two = [
            gate("M1", Rect(0, 0, 2**32, 2**31)),
            gate("M2", Rect(0, 2**31 + 1000, 2**32, 2**32 + 1000)),
        ]
        keep_off.check_kept_off(two, [], [])
        half = [Shape("m1", Rect(0, 0, 2**31, 2**31), "x")]
        with self.assertRaisesRegex(
            LayoutError, r"^e: m1 over 50 % of M1's, 0 % of M2's gate area, 50 % apart"
        ):
            keep_off.check_kept_off(two, [], half)
        big = MOST - 1
        huge = [
            gate("M1", Rect(-big, -big, big, big)),
            gate("M2", Rect(-1000, -1000, -500, -500)),
        ]
        top, bottom = Rect(-big, 0, big, big), Rect(-big, -big, big, 0)
        with self.assertRaisesRegex(
            LayoutError,
            r"^e: M1's gate at .* um: its area under m1, past the 128 bits in which "
            r"the rules measure an area$",
        ):
            keep_off.check_kept_off(
                huge, [], [Shape("m1", top, "x"), Shape("m1", bottom, "x")]
            )
        with self.assertRaisesRegex(
            LayoutError, r"^e: m1 over 100 % of M2's, 50 % of M1's gate area"
        ):
            keep_off.check_kept_off(huge, [], [Shape("m1", bottom, "x")])

    def test_a_conflicts_bound_past_64_bits(self) -> None:
        # On a grid of 1 nm, choice A's first option, b at most 2^63 below a,
        # is the one left it, and its row in the conflict that choice E's
        # options find, through it, is bounded at 2^63 + 1 below 0. The
        # keep-off holds it, and the failure's message refuses it, past the
        # 64 bits in which a conflict's message holds it; 2^63 - 1 below a,
        # the message holds it.
        def stated(apart: int) -> lowering_pb2.Failure:
            c = Constraints(1, {"p": 0, "q": 0})
            c.add("x", "a", 2**62, "a past x")
            c.add("b", "y", 2**62, "y past b")
            a: list[tuple[Difference, ...]] = [
                (("a", "b", -apart, "b well below a", ("o",)),),
                (("p", "q", 1, "q past p", ("o",)),),
            ]
            e: list[tuple[Difference, ...]] = [
                (("y", "x", 1, "x past y", ("o",)),),
                (("y", "x", 2, "x well past y", ("o",)),),
            ]
            request = _request("eq")
            conflict = keep_off._stated_choices(
                c, request, [(a, "A", "o"), (e, "E", "o")], 100_000
            )
            assert conflict is not None
            return messages.failure_of(ConstraintError.of(conflict))

        refused = stated(2**63)
        self.assertEqual(refused.WhichOneof("failure"), "refused")
        self.assertEqual(
            refused.refused.text,
            "b well below a: a bound of -9223372036854775809 grid steps, past the "
            "64 bits in which a conflict's message holds it",
        )
        self.assertEqual(stated(2**63 - 1).WhichOneof("failure"), "conflict")


# A single-cut pass that found nothing.
_CHOICES = passes._Choices({}, {}, frozenset(), [], Found())


def _decided(crossings: frozenset[Crossing]) -> Decided:
    """A decide pass's decision of nothing but ``crossings``."""
    return Decided(
        chosen={},
        offsets={},
        gaps=(),
        orders=(),
        apart=(),
        clusters=Clusters(),
        crossings=crossings,
    )


if __name__ == "__main__":
    unittest.main()
