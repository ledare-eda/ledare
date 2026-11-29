# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of turned.py: the devices that a cell turns a quarter, by module;
the top plates that stand turned a quarter in the top cell's frame, as the
placements compose their turns; the LVS reference's swap of a turned MIM
capacitor's width and length; and the flat extraction's swap back, of the
capacitors found by their plates."""

from __future__ import annotations

import dataclasses
import unittest
from collections import OrderedDict
from collections.abc import Callable
from typing import Any, cast

from ledare import units
from ledare.circuit import circuit_pb2, external_spice
from ledare.circuit.external_spice import Spice
from ledare.layout import cell_pb2, turned
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.schematic import Block, Netlist, inout

# The pair's capacitors' top plates in its own frame: C1's, which the pair
# turns, 8 um along x, and C2's, upright, 5 um along x.
_C1 = (0, 0, 8000, 5000)
_C2 = (10000, 0, 15000, 8000)


def _pair(pdk: pdk_lib.Pdk) -> Block:
    """Two MIM capacitors 5 um wide and 8 um long, C1 from a to b and C2
    from a to c, and a resistor, R1, from b to c."""
    netlist = Netlist()
    mim = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(8))
    netlist.add("C1", mim, a="a", b="b")
    netlist.add("C2", mim, a="a", b="c")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4))
    netlist.add("R1", unit, a="b", b="c", body="a")
    return netlist.build("pair", [inout("a"), inout("b"), inout("c")])


def _two(pdk: pdk_lib.Pdk) -> Block:
    """Two `_pair`s, X1 and X2, on nets of their own but a."""
    netlist = Netlist()
    pair = _pair(pdk)
    netlist.add("X1", pair, a="p", b="q1", c="r1")
    netlist.add("X2", pair, a="p", b="q2", c="r2")
    ports = ("p", "q1", "r1", "q2", "r2")
    return netlist.build("two", [inout(n) for n in ports])


def _module(package: circuit_pb2.Package, prefix: str) -> str:
    (name,) = [m.name for m in package.modules if m.name.startswith(prefix)]
    return name


def _plate() -> str:
    return pdk_lib.load("gf180mcuD").descriptor.layout.capacitors[0].plate


def _library(
    package: circuit_pb2.Package,
    x1: tuple[int, bool],
    x2: tuple[int, bool],
) -> cell_pb2.Library:
    """The cells of `_two`: the pair's, with C1's and C2's top plates, which
    turns C1 and R1 a quarter in its own frame, placed as X1 at the origin
    and X2 at x = 100 um, turned and mirrored as given."""
    pair, two = _module(package, "pair"), _module(package, "two")
    library = cell_pb2.Library(top=two, pdk="gf180mcuD")
    child = library.cells.add(name=pair)
    for x0, y0, x1_, y1 in (_C1, _C2):
        child.geometry.shapes.add(
            layer=_plate(), rect=cell_pb2.Rect(x0=x0, y0=y0, x1=x1_, y1=y1), net="a"
        )
    child.geometry.turned.add(
        device="C1",
        rotation=90,
        plates=[cell_pb2.Rect(x0=_C1[0], y0=_C1[1], x1=_C1[2], y1=_C1[3])],
    )
    child.geometry.turned.add(device="R1", rotation=270, mirror=True)
    top = library.cells.add(name=two)
    for name, x, (rotation, mirror) in (("X1", 0, x1), ("X2", 100_000, x2)):
        top.geometry.placements.add(
            name=name, cell=pair, x=x, rotation=rotation, mirror=mirror
        )
    return library


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class ByModuleTest(unittest.TestCase):
    def test_the_cells_that_turn_devices(self) -> None:
        package = _two(pdk_lib.load("gf180mcuD")).package
        library = _library(package, (0, False), (0, False))
        self.assertEqual(
            turned.by_module(library), {_module(package, "pair"): {"C1", "R1"}}
        )


class StandingTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD").descriptor
        self.package = _two(pdk_lib.load("gf180mcuD")).package

    def test_the_placements_compose_the_turns(self) -> None:
        # X1 turned a quarter: C2's plate, which its cell doesn't turn,
        # stands turned, (x, y) to (-y, x); C1's, which it turns, is turned
        # twice, which swaps nothing. X2 half turned and mirrored, (x, y) to
        # (-x, y), then moved 100 um: C1's, as its own cell turns it.
        library = _library(self.package, (90, False), (180, True))
        self.assertEqual(
            turned.standing(library, self.pdk),
            [(-8000, 10_000, 0, 15_000), (92_000, 0, 100_000, 5000)],
        )

    def test_a_mirror_turns_nothing_a_quarter(self) -> None:
        library = _library(self.package, (0, True), (0, False))
        self.assertEqual(
            turned.standing(library, self.pdk),
            [(0, -5000, 8000, 0), (100_000, 0, 108_000, 5000)],
        )

    def test_nested_placements_compose(self) -> None:
        # The top places `two`'s cell turned a quarter, as X9: X1, turned
        # there too, is turned twice, so C1 stands turned as its cell turns
        # it; X2, upright there, once, so C2 stands turned.
        netlist = Netlist()
        two = _two(pdk_lib.load("gf180mcuD"))
        netlist.add("X9", two, p="p", q1="q1", r1="r1", q2="q2", r2="r2")
        top = netlist.build("top", [inout(n) for n in ("p", "q1", "r1", "q2", "r2")])
        library = _library(two.package, (90, False), (0, False))
        outer = library.cells.add(name=top.package.top)
        outer.geometry.placements.add(
            name="X9", cell=_module(two.package, "two"), rotation=90
        )
        library.top = top.package.top
        self.assertEqual(
            turned.standing(library, self.pdk),
            [(-8000, -5000, 0, 0), (-8000, 110_000, 0, 115_000)],
        )

    def test_a_black_box_is_left_out(self) -> None:
        library = _library(self.package, (90, False), (0, False))
        for cell in library.cells:
            if cell.name.startswith("pair"):
                cell.ClearField("geometry")
                cell.external_gds.SetInParent()
        self.assertEqual(turned.standing(library, self.pdk), [])


class SwapTest(unittest.TestCase):
    def test_a_turned_capacitors_width_and_length_swap(self) -> None:
        package = _pair(pdk_lib.load("gf180mcuD")).package
        module = circuit_pb2.Module()
        module.CopyFrom(package.modules[0])
        turned.swap(module, {"C1", "R1"})
        sizes = {
            d.name: (d.pdk_capacitor.width_nm, d.pdk_capacitor.length_nm)
            for d in module.netlist.devices
            if d.HasField("pdk_capacitor")
        }
        self.assertEqual(sizes, {"C1": (8000, 5000), "C2": (5000, 8000)})
        (r1,) = [d for d in module.netlist.devices if d.name == "R1"]
        (before,) = [d for d in package.modules[0].netlist.devices if d.name == "R1"]
        self.assertEqual(r1, before)


class IntendedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        (mim,) = [c for c in self.pdk.descriptor.capacitor_classes if c.name == "mim"]
        self.cell = mim.extracted_cell

    def _spice(self, *cards: tuple[str, str, str]) -> Spice:
        """A flat extraction of capacitors, each its nodes, width and
        length, named X0, X1, ... in order."""
        lines = [
            f"X{k} {nodes} {self.cell} c_width={w} c_length={l}"
            for k, (nodes, w, l) in enumerate(cards)
        ]
        text = "\n".join([".subckt flat p q r", *lines, ".ends"]) + "\n"
        return external_spice.parse(
            "flat", text, external_spice.vocabulary(self.pdk.descriptor)
        )

    def _sizes(self, spice: Spice) -> list[tuple[str, str]]:
        return [
            (card.parameters["c_width"], card.parameters["c_length"])
            for card in spice.cards
        ]

    def test_the_capacitor_on_a_turned_plate_is_swapped_back(self) -> None:
        # Two in parallel on p and q, both read 8 by 5: X0, on a plate that
        # stands turned, a 5 by 8 turned; X1, beside it, an 8 by 5 upright,
        # which keeps its figures, though its nets are X0's.
        spice = self._spice(
            ("p q", "8u", "5u"), ("p q", "8u", "5u"), ("p r", "8u", "5u")
        )
        back = turned.intended(
            spice,
            self.pdk.descriptor,
            {"X0": (0, 0), "X1": (20_000, 0), "X2": (40_000, 0)},
            [(0, 0, 8000, 5000)],
        )
        self.assertEqual(self._sizes(back), [("5u", "8u"), ("8u", "5u"), ("8u", "5u")])

    def test_a_capacitor_with_no_point_keeps_its_figures(self) -> None:
        spice = self._spice(("p q", "8u", "5u"))
        self.assertIs(
            turned.intended(spice, self.pdk.descriptor, {}, [(0, 0, 8000, 5000)]),
            spice,
        )


class BoundaryTest(unittest.TestCase):
    """Each function takes exactly the types that it states, refusing any
    other with a TypeError that names its type, never read another way,
    nor printed, as its `__repr__` could raise in the TypeError's place;
    names are valid Unicode text, and lengths ints of 64 bits."""

    def setUp(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        self.pdk = pdk.descriptor
        self.package = _two(pdk).package
        self.library = _library(self.package, (90, False), (0, False))
        (mim,) = [c for c in self.pdk.capacitor_classes if c.name == "mim"]
        text = f".subckt flat p q\nX0 p q {mim.extracted_cell} c_width=8u c_length=5u\n.ends\n"
        self.spice = external_spice.parse(
            "flat", text, external_spice.vocabulary(self.pdk)
        )

    def test_each_refusal(self) -> None:
        library, pdk, spice = self.library, self.pdk, self.spice
        module = circuit_pb2.Module()
        module.CopyFrom(_pair(pdk_lib.load("gf180mcuD")).package.modules[0])
        far = cell_pb2.Library()
        far.CopyFrom(library)
        far.cells[-1].geometry.placements[1].x = 2**63 - 1
        looped = cell_pb2.Library()
        looped.CopyFrom(library)
        looped.cells[-1].geometry.placements.add(name="X9", cell=library.top)
        points = {"X0": (0, 0)}
        plates = [(0, 0, 8000, 5000)]
        some = "points must be a dict of str to a tuple of two ints, not"
        many = "plates must be a list or tuple of tuples of four ints, not"
        names = "turned must be a set or frozenset of str, not"
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "library must be a Library, not Cell",
                lambda: turned.by_module(cast(Any, library.cells[0])),
            ),
            (
                TypeError,
                "library must be a Library, not Unprintable",
                lambda: turned.standing(cast(Any, Unprintable()), pdk),
            ),
            (
                TypeError,
                "pdk must be a Pdk, not LayoutRules",
                lambda: turned.standing(library, cast(Any, pdk.layout)),
            ),
            (
                OverflowError,
                "a plate stands at (9223372036854775807, 0, 9223372036854783807, "
                "5000), past the 64 bits of a length in nm",
                lambda: turned.standing(far, pdk),
            ),
            (
                RecursionError,
                f"cell {library.top} places itself",
                lambda: turned.standing(looped, pdk),
            ),
            (
                TypeError,
                "module must be a Module, not Package",
                lambda: turned.swap(cast(Any, self.package), {"C1"}),
            ),
            (
                TypeError,
                f"{names} list",
                lambda: turned.swap(module, cast(Any, ["C1"])),
            ),
            (
                TypeError,
                f"{names} one holding a value of type int",
                lambda: turned.swap(module, cast(Any, {1})),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: turned.swap(module, {"x\ud800"}),
            ),
            (
                ValueError,
                "module's bytes don't decode and encode back to themselves",
                lambda: turned.swap(
                    circuit_pb2.Module.FromString(bytes.fromhex("a0068100")), {"C1"}
                ),
            ),
            (
                ValueError,
                "module's bytes don't decode and encode back to themselves",
                lambda: turned.swap(
                    circuit_pb2.Module.FromString(bytes.fromhex("0801")), {"C1"}
                ),
            ),
            (
                ValueError,
                "library's bytes don't decode and encode back to themselves",
                lambda: turned.standing(
                    cell_pb2.Library.FromString(bytes.fromhex("a0068100")), pdk
                ),
            ),
            (
                ValueError,
                "pdk's bytes don't decode and encode back to themselves",
                lambda: turned.intended(
                    spice, pdk_pb2.Pdk.FromString(bytes.fromhex("0801")), points, plates
                ),
            ),
            (
                TypeError,
                "spice must be a Spice, not str",
                lambda: turned.intended(cast(Any, "X0"), pdk, points, plates),
            ),
            (
                TypeError,
                "spice's body must hold Cards and strs, not int",
                lambda: turned.intended(
                    dataclasses.replace(spice, body=cast(Any, (1,))),
                    pdk,
                    points,
                    plates,
                ),
            ),
            (
                TypeError,
                f"{some} OrderedDict",
                lambda: turned.intended(
                    spice, pdk, cast(Any, OrderedDict(points)), plates
                ),
            ),
            (
                TypeError,
                f"{some} one that maps 'X0' to a value of type list",
                lambda: turned.intended(spice, pdk, cast(Any, {"X0": [0, 0]}), plates),
            ),
            (
                TypeError,
                f"{some} one that maps 'X0' to a value of type tuple of 3 items",
                lambda: turned.intended(
                    spice, pdk, cast(Any, {"X0": (0, 0, 0)}), plates
                ),
            ),
            (
                TypeError,
                f"{some} one that maps 'X0' to a value of type bool",
                lambda: turned.intended(
                    spice, pdk, cast(Any, {"X0": (True, 0)}), plates
                ),
            ),
            (
                TypeError,
                f"{some} one that maps 'X0' to a value of type Unprintable",
                lambda: turned.intended(
                    spice, pdk, cast(Any, {"X0": Unprintable()}), plates
                ),
            ),
            (
                OverflowError,
                "points['X0'][1] is 9223372036854775808, past the 64 bits of a length "
                "in nm",
                lambda: turned.intended(spice, pdk, {"X0": (0, 2**63)}, plates),
            ),
            (
                TypeError,
                f"{many} set",
                lambda: turned.intended(spice, pdk, points, cast(Any, set(plates))),
            ),
            (
                TypeError,
                f"{many} one holding a value of type list",
                lambda: turned.intended(spice, pdk, points, cast(Any, [[0, 0, 1, 1]])),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: turned.intended(spice, pdk, {"x\ud800": (0, 0)}, plates),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))

    def test_a_hierarchy_of_any_depth_is_walked(self) -> None:
        """A chain of 30,000 cells, each placing the next 1 nm right of it,
        the last a plate that it turns: deeper than Python's recursion
        walked, and walked on a stack of the walk's own."""
        depth = 30_000
        library = cell_pb2.Library(top="c0", pdk="gf180mcuD")
        for k in range(depth - 1):
            cell = library.cells.add(name=f"c{k}")
            cell.geometry.placements.add(name="X", cell=f"c{k + 1}", x=1)
        last = library.cells.add(name=f"c{depth - 1}")
        plate = cell_pb2.Rect(x0=0, y0=0, x1=8000, y1=5000)
        last.geometry.shapes.add(layer=_plate(), rect=plate, net="a")
        last.geometry.turned.add(device="C1", rotation=90, plates=[plate])
        shift = depth - 1
        self.assertEqual(
            turned.standing(library, self.pdk), [(shift, 0, 8000 + shift, 5000)]
        )

    def test_by_module_reads_the_fields_as_the_python_did(self) -> None:
        """`by_module` reads each cell's name and turned records through the
        message, for a drawing's speed, as the Python read them: a library
        that holds an unknown field or a field of another wire type, at its
        root or in a cell, gives what the library without it gives, where
        `standing`, which takes the message whole, refuses it."""
        found = turned.by_module(self.library)
        for data in ("a0068100", "0801"):
            with self.subTest(data=data):
                odd = cell_pb2.Library()
                odd.CopyFrom(self.library)
                odd.MergeFromString(bytes.fromhex(data))
                odd.cells[0].MergeFromString(bytes.fromhex(data))
                self.assertNotEqual(
                    odd.SerializeToString(), self.library.SerializeToString()
                )
                self.assertEqual(turned.by_module(odd), found)
                with self.assertRaisesRegex(
                    ValueError, "library's bytes don't decode and encode back"
                ):
                    turned.standing(odd, self.pdk)

    def test_swap_writes_through_the_message(self) -> None:
        """`swap` swaps in place, through the message given: a reference
        held into it sees the swap."""
        module = circuit_pb2.Module()
        module.CopyFrom(_pair(pdk_lib.load("gf180mcuD")).package.modules[0])
        (c1,) = [d for d in module.netlist.devices if d.name == "C1"]
        turned.swap(module, frozenset({"C1"}))
        self.assertEqual(
            (c1.pdk_capacitor.width_nm, c1.pdk_capacitor.length_nm), (8000, 5000)
        )

    def test_what_they_take(self) -> None:
        """The types that they state, each answer of its own: a dict of
        frozensets, a list of tuples, a new Spice where one is swapped, and
        the Spice given where none is."""
        found = turned.by_module(self.library)
        self.assertIs(type(found), dict)
        self.assertEqual({type(v) for v in found.values()}, {frozenset})
        self.assertIs(type(turned.standing(self.library, self.pdk)), list)
        back = turned.intended(self.spice, self.pdk, {"X0": (0, 0)}, ((0, 0, 1, 1),))
        self.assertIsNot(back, self.spice)
        self.assertEqual(back.cards[0].parameters["c_width"], "5u")
        self.assertIs(turned.intended(self.spice, self.pdk, {}, []), self.spice)

    def test_a_swapped_card_without_its_width_is_a_key_error(self) -> None:
        (card,) = self.spice.cards
        words = tuple(w for w in card.words if not w.startswith("c_width="))
        spice = dataclasses.replace(
            self.spice, body=(dataclasses.replace(card, words=words),)
        )
        with self.assertRaises(KeyError) as raised:
            turned.intended(spice, self.pdk, {"X0": (0, 0)}, [(0, 0, 1, 1)])
        self.assertEqual(raised.exception.args, ("c_width",))


if __name__ == "__main__":
    unittest.main()
