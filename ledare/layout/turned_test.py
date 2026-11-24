"""Tests of turned.py: the devices that a cell turns a quarter, by module;
the top plates that stand turned a quarter in the top cell's frame, as the
placements compose their turns; the LVS reference's swap of a turned MIM
capacitor's width and length; and the flat extraction's swap back, of the
capacitors found by their plates."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from typing import Any, cast

from ledare import units
from ledare.circuit import circuit_pb2, external_spice
from ledare.circuit.external_spice import Spice
from ledare.layout import cell_pb2, turned
from ledare.pdk import pdk as pdk_lib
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


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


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

    def test_swap_takes_exactly_the_types_that_it_states(self) -> None:
        """A Module, as protobuf's serializer writes it, and a set or
        frozenset of str, each refused otherwise with the error that names
        it, never read another way, nor printed; a name is valid Unicode
        text. It swaps in place, through the message that it is given."""
        package = _pair(pdk_lib.load("gf180mcuD")).package
        module = circuit_pb2.Module()
        module.CopyFrom(package.modules[0])
        names = "turned must be a set or frozenset of str, not"
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "module must be a Module, not Package",
                lambda: turned.swap(cast(Any, package), {"C1"}),
            ),
            (
                TypeError,
                "module must be a Module, not Unprintable",
                lambda: turned.swap(cast(Any, Unprintable()), {"C1"}),
            ),
            (
                TypeError,
                f"{names} list",
                lambda: turned.swap(module, cast(Any, ["C1"])),
            ),
            (
                TypeError,
                f"{names} Unprintable",
                lambda: turned.swap(module, cast(Any, Unprintable())),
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
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))
        (c1,) = [d for d in module.netlist.devices if d.name == "C1"]
        turned.swap(module, frozenset({"C1"}))
        self.assertEqual(
            (c1.pdk_capacitor.width_nm, c1.pdk_capacitor.length_nm), (8000, 5000)
        )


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


if __name__ == "__main__":
    unittest.main()
