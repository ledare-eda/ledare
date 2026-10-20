"""Fixtures for the rows engine's tests: the PDKs they draw on and their
rules (`tech`, and `varied` for rules of one's own); schematics' MOSFETs as
layouts get them (`devices`), with pictures of them, gathered with their
ports in `pictures`, and pictures that can't be laid out (`faulty`); random
pictures (`random_picture`), and those that the rows engine's golden test
pins (`random_pictures`); a picture's rows, as items for `Layout.rows`
(`rows_of`); pictures drawn as `Layout.rows` draws their rows (`draw`); a
picture's rows planned by the generator one way of turning them or
another, and routed as `draw` routes the plan (`Picture`); and the
geometry that tests compare drawn shapes with.

A picture lists rows from the top down, a line each: device names from
left to right, with "|" for the axis of a mirrored row, or `tap <net>`,
and "#" before a comment. The tests keep their corpora of rows as
pictures, which `rows_of` reads into the rows that blocks write as items;
blocks can't import this module."""

from __future__ import annotations

import copy
import dataclasses
import functools
import itertools
import random
from collections import defaultdict
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import (
    building,
    drawing,
    generating,
    mirroring,
    planning,
    routing,
)
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.drawing import DrawnRows
from ic.ledare.layout.rows.picture import parse
from ic.ledare.layout.rows.plan import CellRow, Crossing, Plan, Reach, RowsError, Stack
from ic.ledare.layout.rows.routing import Routes
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.schematic.schematic import Netlist

# The PDKs that the tests draw on. A new PDK's name goes here, and its
# descriptor in the "testing" target's deps.
PDKS = ("gf180mcuD", "sky130A")


@functools.cache
def tech(name: str) -> Tech:
    """The layout rules of PDK `name`, loaded once for all of a test's
    cases."""
    return Tech(pdk_lib.load(name))


def varied(
    name: str,
    layers: Mapping[tuple[str, str], int] | None = None,
    grid: int = 0,
    change: Callable[[pdk_pb2.LayoutRules], None] | None = None,
) -> Tech:
    """The rules of PDK `name`, for a test of rules that the PDKs don't
    have: with some of its layers' rules changed, by layer and field, on
    another grid if `grid` is given, and as `change` changes them."""
    pdk = tech(name).pdk
    descriptor = copy.deepcopy(pdk.descriptor)
    found = {layer.name: layer for layer in descriptor.layout.layers}
    for (layer, field), value in (layers or {}).items():
        setattr(found[layer], field, value)
    if grid:
        descriptor.grid_nm = grid
    if change:
        change(descriptor.layout)
    return Tech(dataclasses.replace(pdk, descriptor=descriptor))


def devices(netlist: Netlist) -> dict[str, circuit_pb2.Mosfet]:
    """The MOSFETs of `netlist`, by name, as layouts get them."""
    block = netlist.build("rows", [])
    return {d.name: d.mosfet for d in block.module.netlist.devices}


def inverter(pdk: pdk_lib.Pdk, fingers: int = 1) -> dict[str, circuit_pb2.Mosfet]:
    """An inverter: MP's fingers twice as wide as MN's, of the least length."""
    core = pdk.device_class("core")
    netlist = Netlist()
    l = core.min_length_nm
    netlist.add(
        "MP",
        core.pmos(w=2000 * fingers, l=l, fingers=fingers),
        d="y",
        g="a",
        s="vdd",
        b="vdd",
    )
    netlist.add(
        "MN",
        core.nmos(w=1000 * fingers, l=l, fingers=fingers),
        d="y",
        g="a",
        s="vss",
        b="vss",
    )
    return devices(netlist)


INVERTER = """
    tap vdd
    MP
    MN
    tap vss
"""


# The alternative inverter of layout_test, whose NMOS is below its tap.
INVERTER_BELOW_TAP = "tap vdd\nMP\ntap vss\nMN"
# rows_check_test's back-to-back well and substrate taps between the devices.
TAPS_BETWEEN = "MP\ntap vdd\ntap vss\nMN"


def pair(pdk: pdk_lib.Pdk, w2: int = 2000) -> dict[str, circuit_pb2.Mosfet]:
    """A differential pair with its tail, of two fingers each."""
    core = pdk.device_class("core")
    l = 2 * core.min_length_nm
    netlist = Netlist()
    for name, d, g, w in (("M1", "o1", "i1", 2000), ("M2", "o2", "i2", w2)):
        netlist.add(name, core.nmos(w=w, l=l, fingers=2), d=d, g=g, s="t", b="vss")
    netlist.add(
        "M0", core.nmos(w=2000, l=l, fingers=2), d="t", g="bias", s="vss", b="vss"
    )
    return devices(netlist)


PAIR = """
    M1 | M2  # the pair
    M0 | M0  # the tail, split across the axis
    tap vss
"""
PAIR_IMAGE = {"i1": "i2", "i2": "i1", "o1": "o2", "o2": "o1"}


def mirror(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """A current mirror: M2 is two of M1, and they share their gate."""
    core = pdk.device_class("core")
    l = core.min_length_nm
    netlist = Netlist()
    netlist.add("M1", core.nmos(w=1000, l=l), d="iin", g="iin", s="vss", b="vss")
    netlist.add(
        "M2", core.nmos(w=1000, l=l, multiplier=2), d="iout", g="iin", s="vss", b="vss"
    )
    return devices(netlist)


MIRROR = """
    M1 M2
    tap vss
"""

# A cross-coupled quad: M1 and M2 a differential pair, each on both sides of
# the axis, and M3 and M4 their loads.
QUAD = """
    tap vdd
    M3 | M4
    M1 M2 | M1 M2
    M2 M1 | M2 M1
    M0 | M0
    tap vss
"""


def quad(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """The transistors of `QUAD`: the pair's drains (o1, o2) and gates
    (i1, i2) both cross the axis."""
    core = pdk.device_class("core")
    l = core.min_length_nm
    netlist = Netlist()
    pair = core.nmos(w=2000, l=2 * l, fingers=2, multiplier=4)
    for device, d, g in (("M1", "o1", "i1"), ("M2", "o2", "i2")):
        netlist.add(device, pair, d=d, g=g, s="t", b="vss")
    for device, d in (("M3", "o1"), ("M4", "o2")):
        netlist.add(device, core.pmos(w=1000, l=l), d=d, g="b", s="vdd", b="vdd")
    tail = core.nmos(w=2000, l=l, fingers=2)
    netlist.add("M0", tail, d="t", g="bias", s="vss", b="vss")
    return devices(netlist)


def mirror_load(
    pdk: pdk_lib.Pdk, cascoded: bool = False
) -> dict[str, circuit_pb2.Mosfet]:
    """A five-transistor OTA: a differential pair (M1, M2), its tail (M5),
    and a current-mirror load (M3, M4) whose diode is on one side, so that
    x, the diode's node, and the output, out, have no image. If
    `cascoded`, a telescopic OTA: cascodes (M6, M7) on gate c between the
    pair, whose drains are then a and b, and the load."""
    core = pdk.device_class("core")
    l = 2 * core.min_length_nm
    netlist = Netlist()
    for name, d, g in (("M3", "x", "x"), ("M4", "out", "x")):
        netlist.add(name, core.pmos(w=2000, l=l), d=d, g=g, s="vdd", b="vdd")
    pair = [("M1", "x", "inp", "t"), ("M2", "out", "inn", "t")]
    if cascoded:
        pair = [
            ("M6", "x", "c", "a"),
            ("M7", "out", "c", "b"),
            ("M1", "a", "inp", "t"),
            ("M2", "b", "inn", "t"),
        ]
    for name, d, g, s in pair:
        netlist.add(name, core.nmos(w=2000, l=l), d=d, g=g, s=s, b="vss")
    tail = core.nmos(w=4000, l=l, fingers=2)
    netlist.add("M5", tail, d="t", g="bias", s="vss", b="vss")
    return devices(netlist)


MIRROR_LOAD = """
    tap vdd
    M3 | M4  # the load
    M1 | M2  # the pair
    M5 | M5  # the tail, split across the axis
    tap vss
"""
CASCODED_LOAD = """
    tap vdd
    M3 | M4  # the load
    M6 | M7  # the cascodes
    M1 | M2  # the pair
    M5 | M5  # the tail, split across the axis
    tap vss
"""


def three_lost(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """Two transistors on x mirrored to one on y and one on z in
    `THREE_LOST`, so that x would mirror to both, and none of x, y and z
    has an image."""
    return nmos(
        pdk,
        ("M1", "x", "a", "vss", 1),
        ("M2", "x", "c", "vss", 1),
        ("M3", "y", "e", "vss", 1),
        ("M4", "z", "b", "vss", 1),
    )


THREE_LOST = """
    M1 M2 | M3 M4
    tap vss
"""


def mosfet(
    s: str, d: str, width: int = 1000, g: str = "g", b: str = "vss", fingers: int = 1
) -> circuit_pb2.Mosfet:
    """A core NMOS transistor outside any schematic, with `fingers` fingers
    `width` nm wide: all that the stages before drawing need of one."""
    return circuit_pb2.Mosfet(
        d=d,
        g=g,
        s=s,
        b=b,
        cell="nfet",
        device_class="core",
        polarity=circuit_pb2.NMOS,
        finger_width_nm=width,
        length_nm=150,
        fingers=fingers,
        multiplier=1,
    )


def nmos(
    pdk: pdk_lib.Pdk, *transistors: tuple[str, str, str, str, int]
) -> dict[str, circuit_pb2.Mosfet]:
    """NMOS transistors of the least length on bulk vss, with fingers 1 um
    wide, as layouts get them: (name, drain, gate, source, fingers) each."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for name, d, g, s, fingers in transistors:
        mosfet = core.nmos(w=1000 * fingers, l=core.min_length_nm, fingers=fingers)
        netlist.add(name, mosfet, d=d, g=g, s=s, b="vss")
    return devices(netlist)


LATCH_IN_A_ROW = "M3 M1 | M2 M4\ntap vss"


def latch_in_a_row(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """A cross-coupled pair and its outputs, as rows_test draws them."""
    return nmos(
        pdk,
        ("M1", "q", "qb", "vss", 1),
        ("M2", "qb", "q", "vss", 1),
        ("M3", "o1", "q", "vss", 1),
        ("M4", "o2", "qb", "vss", 1),
    )


# Rows whose straps cross in the channel between the transistor rows if
# turned the way that joins nets in the fewest places, but not if turned
# another way.
TURNED = """
    tap vdd
    M1 M2
    M3 M4
    tap vss
"""


def turned(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """The transistors of `TURNED`."""
    core = pdk.device_class("core")
    l = core.min_length_nm
    netlist = Netlist()
    for device, d, g, s in (("M1", "d", "b", "f"), ("M2", "a", "b", "f")):
        netlist.add(device, core.pmos(w=1000, l=l), d=d, g=g, s=s, b="vdd")
    netlist.add("M3", core.nmos(w=2000, l=l, fingers=2), d="f", g="a", s="d", b="vss")
    netlist.add("M4", core.nmos(w=1000, l=l), d="d", g="vss", s="f", b="vss")
    return devices(netlist)


# Rows whose straps cross in a channel however they are turned, on sky130A.
STUCK = """
    M1 M2 M3 M4
    M5 M6 M7
    tap vss
"""


def stuck(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """The transistors of `STUCK`."""
    return nmos(
        pdk,
        ("M1", "c", "b", "a", 1),
        ("M2", "b", "c", "a", 2),
        ("M3", "a", "b", "d", 1),
        ("M4", "b", "c", "d", 1),
        ("M5", "d", "b", "c", 2),
        ("M6", "c", "a", "b", 1),
        ("M7", "a", "c", "b", 2),
    )


# A picture to draw: its text, its transistors by name, and the nets that
# are ports.
Drawable = tuple[str, dict[str, circuit_pb2.Mosfet], list[str]]


def pictures(pdk: pdk_lib.Pdk) -> dict[str, Drawable]:
    """The pictures above with their transistors, by name, each with ports:
    those that the tests draw it with; for `three_lost`, which routing_test
    draws below another row, the ports of its nets there; and for `stuck`,
    which the tests draw without ports, its nets a to d. `golden_test` pins
    each on every PDK with these ports and with none."""
    return {
        "inverter": (INVERTER, inverter(pdk), ["a", "y", "vdd", "vss"]),
        "pair": (PAIR, pair(pdk), ["i1", "i2", "o1", "o2", "bias", "vss"]),
        "mirror": (MIRROR, mirror(pdk), ["iin", "iout", "vss"]),
        "quad": (
            QUAD,
            quad(pdk),
            ["i1", "i2", "o1", "o2", "b", "bias", "vdd", "vss"],
        ),
        "mirror_load": (
            MIRROR_LOAD,
            mirror_load(pdk),
            ["inp", "inn", "out", "bias", "vdd", "vss"],
        ),
        "cascoded_load": (
            CASCODED_LOAD,
            mirror_load(pdk, cascoded=True),
            ["inp", "inn", "out", "c", "bias", "vdd", "vss"],
        ),
        "three_lost": (THREE_LOST, three_lost(pdk), ["x", "y", "z"]),
        "turned": (TURNED, turned(pdk), ["a", "b", "d", "f", "vdd", "vss"]),
        "stuck": (STUCK, stuck(pdk), ["a", "b", "c", "d"]),
        "inverter_below_tap": (
            INVERTER_BELOW_TAP,
            inverter(pdk),
            ["a", "y", "vdd", "vss"],
        ),
        "taps_between": (
            TAPS_BETWEEN,
            inverter(pdk, fingers=2),
            ["a", "y", "vdd", "vss"],
        ),
        "latch_in_a_row": (LATCH_IN_A_ROW, latch_in_a_row(pdk), ["o1", "o2"]),
    }


def faulty(pdk: pdk_lib.Pdk) -> dict[str, Drawable]:
    """Pictures that can't be laid out, by what is wrong with them, with
    their transistors (the inverter's and the pair's, and MP2, as MP) and a
    port: what rows_test checks the errors of, and `golden_test` pins on
    every PDK."""
    devices = {**inverter(pdk), **pair(pdk)}
    devices["MP2"] = devices["MP"]
    return {
        "well_tap_alone": ("tap vdd\nMN\nMP\ntap vss", devices, ["a"]),
        "no_substrate_tap": ("MN\nMP\ntap vdd", devices, ["a"]),
        "substrate_tap_across_a_well": ("tap vss\nMP\ntap vdd\nMN", devices, ["a"]),
        "well_without_tap": ("tap vdd\nMP\nMN\ntap vss\nMP2", devices, ["a"]),
        "both_polarities": ("MN MP\ntap vss", devices, ["a"]),
        "port_off_the_rows": (INVERTER, devices, ["q"]),
        "unknown_device": ("M1 | M22\ntap vss", devices, ["o1"]),
        "unequal_images": ("M1 | M2\nM1\ntap vss", devices, ["o1"]),
    }


# Nets of random pictures: pairs that mirror to each other, and nets that
# are their own images.
_PAIRS = {"p": "q", "q": "p", "r": "s", "s": "r", "u": "w", "w": "u"}
_OWN = ("t", "vss")


def random_picture(
    rng: random.Random, most: int = 4, tap_above: bool = False
) -> tuple[str, list[tuple[str, str, str, str, int]], list[str]]:
    """A picture of two to `most` rows of NMOS transistors above a tap row
    (and below another, if `tap_above`), each row mirrored (a transistor
    across the axis, or pairs whose nets are mostly mirror images) or a
    centred row that isn't, of one finger or two, on random nets; its
    transistors as `nmos` takes them, and some of its nets as ports."""
    nets = [*_PAIRS, *_OWN]

    def image(net: str) -> str:
        """The net of a terminal's image: mostly `net`'s mirror image."""
        return rng.choice(nets) if rng.random() < 0.1 else _PAIRS.get(net, net)

    devices: list[tuple[str, str, str, str, int]] = []
    lines: list[str] = ["tap vss"] if tap_above else []
    for _ in range(rng.randint(2, most)):
        if rng.random() < 0.6:
            left: list[str] = []
            right: list[str] = []
            for k in range(rng.randint(1, 2)):
                d, g, s = (rng.choice(nets) for _ in range(3))
                fingers = rng.randint(1, 2)
                name = f"M{len(devices)}"
                if k == 0 and rng.random() < 0.15:
                    devices.append((name, d, g, s, 2 * fingers))
                    left.append(name)
                    right.append(name)
                    continue
                devices.append((name, d, g, s, fingers))
                devices.append(
                    (f"M{len(devices)}", image(d), image(g), image(s), fingers)
                )
                left.append(name)
                right.append(devices[-1][0])
            lines.append(" ".join(left) + " | " + " ".join(reversed(right)))
        else:
            name = f"M{len(devices)}"
            d, g, s = (rng.choice(nets) for _ in range(3))
            devices.append((name, d, g, s, rng.randint(1, 2)))
            lines.append(name)
    lines.append("tap vss")
    used = sorted({net for device in devices for net in device[1:4]})
    return "\n".join(lines), devices, [n for n in used if rng.random() < 0.3]


# The families of random pictures that the rows engine's golden test pins
# on each PDK: their name, how many, their seed ("{pdk}" is the PDK's
# name), and `random_picture`'s `most` and `tap_above`.
RANDOM_FAMILIES = (
    ("random", 300, "{pdk}", 4, False),
    ("tall", 100, "{pdk} tall", 6, True),
)


def random_pictures(
    tech: Tech,
) -> Iterator[tuple[str, str, dict[str, circuit_pb2.Mosfet], list[str]]]:
    """The random pictures of `RANDOM_FAMILIES` on `tech`'s PDK, by name
    ("random 17", "tall 4"): each picture with its transistors, as `nmos`
    makes them, and its ports."""
    for family, count, seed, most, tap_above in RANDOM_FAMILIES:
        rng = random.Random(seed.format(pdk=tech.pdk.name))
        for k in range(count):
            picture, transistors, ports = random_picture(rng, most, tap_above)
            yield f"{family} {k}", picture, nmos(tech.pdk, *transistors), ports


def rows_of(picture: str) -> tuple[CellRow, ...]:
    """The rows of `picture` as a partial plan's, from the top down, as the
    generator first makes them: each with its line as its source, and with
    its turning open. They are items too: `Layout.rows(*rows_of(picture))`
    draws what a block's items for the same rows draw."""
    return generating.picture_rows(parse(picture))


def planned(
    picture: str, devices: Mapping[str, circuit_pb2.Mosfet]
) -> tuple[list[planning.Row], dict[str, str]]:
    """The rows of `picture`, bottom up, planned as the generator plans
    them before it turns them, and each net's image."""
    rows = rows_of(picture)
    device_image, image = mirroring.mirror_map(rows, devices)
    return planning.plan(rows, devices, image, device_image), image


def draw(
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> DrawnRows:
    """`picture` drawn as `Layout.rows` draws it: the generator's plan of
    it, drawn by the library."""
    plan = generating.generate(tech, picture, devices, ports)
    return drawing.draw(tech, Plan(placement=plan), devices, ports)


class Picture:
    """A picture's rows, planned and drawn upright as the generator plans
    and draws them, but without its checks of the taps and the ports, to
    plan one way of turning them or another, with the generator's other
    choices, and route the plan by the library's steps (`routing.resolve`),
    without validating it."""

    def __init__(
        self,
        tech: Tech,
        picture: str,
        devices: Mapping[str, circuit_pb2.Mosfet],
        ports: Sequence[str] = (),
    ) -> None:
        self.tech = tech
        self.devices = devices
        self.ports = ports
        # As `generating.draft` makes it, but without the checks of the
        # taps and the ports, so that a test may route rows without taps.
        rows = generating.picture_rows(parse(picture))
        self.device_image, image = mirroring.mirror_map(rows, devices)
        planned = planning.plan(rows, devices, image, self.device_image)
        lost = planning.lost_nets(planned, image)
        self.draft = generating.Draft(
            tree=rows,
            rows=rows,
            planned=tuple(planned),
            upright=tuple(building.upright(tech, planned)),
            image=image,
            lost=frozenset(lost),
            twins=generating.twin_nets(planned, lost),
            ways=tuple(generating.orientations(planned)),
            routing=dimensions(tech),
        )
        # Bottom up, sources and drains up (their turnings are open), and
        # drawn so.
        self.rows = list(self.draft.planned)
        self.upright = list(self.draft.upright)
        self.image = self.draft.image
        # The nets of mirrored rows without an image, and the twins among
        # them.
        self.lost = self.draft.lost
        self.twins = self.draft.twins
        # The ways to turn the rows, those that join nets in the fewest
        # places first.
        self.ways = list(self.draft.ways)

    def plan(
        self,
        ups: Sequence[bool],
        *,
        twins: Mapping[str, str] | None = None,
        crossings: Sequence[Crossing] | None = None,
        reaches: Mapping[str, Reach] | None = None,
    ) -> Stack:
        """The generator's plan of the rows turned as `ups` says; with
        `twins` (each twin's twin, both ways), `crossings` and `reaches` (by
        port) as given, if they are, and the generator's columns and tracks
        for them."""
        return generating.plan_way(
            self.tech,
            self.draft,
            ups,
            self.ports,
            twins=twins,
            crossings=crossings,
            reaches=reaches,
        )

    def resolved(self, plan: Stack) -> tuple[list[planning.Row], Routes]:
        """`plan`'s rows, planned (bottom up, turned as it turns them), and
        their routing (`routing.resolve`), without validating the plan.
        `draw` runs the same steps with validation's checks between them
        (`validating.checked`, then `routing.routed`), which plans_test
        checks give what `routing.place` gives."""
        rows = planning.plan(
            plan.cell_rows(), self.devices, self.image, self.device_image
        )
        built = building.facing(rows, self.upright)
        routes = routing.resolve(
            self.tech,
            rows,
            built,
            plan,
            self.image,
            self.ports,
            self.lost,
            dimensions(self.tech),
        )
        return rows, routes

    def placed(self, plan: Stack) -> routing.Placed:
        """`plan`'s routing as far as placing its columns and taking its
        tracks' extents (`routing.place`), which validation gives `draw`
        too: what a plan's channels must list, whatever they list."""
        rows = planning.plan(
            plan.cell_rows(), self.devices, self.image, self.device_image
        )
        built = building.facing(rows, self.upright)
        return routing.place(
            self.tech,
            rows,
            built,
            plan,
            self.image,
            self.ports,
            self.lost,
            dimensions(self.tech),
        )

    def routed(self, ups: Sequence[bool]) -> Routes:
        """The rows turned as `ups` says, planned by the generator and
        routed."""
        return self.resolved(self.plan(ups))[1]

    def error(self, ups: Sequence[bool]) -> str:
        """Why the rows turned as `ups` says can't be planned."""
        try:
            self.plan(ups)
        except RowsError as error:
            return str(error)
        raise AssertionError(f"the rows route turned as {ups}")


def routes(
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> tuple[list[planning.Row], Routes]:
    """The rows of `picture`, planned (bottom up) and routed as `draw`
    routes the generator's plan: turned the first way whose channels'
    tracks can be ordered."""
    drawn = Picture(tech, picture, devices, ports)
    plan = generating.first_way(tech, drawn.draft, drawn.ways, ports)
    return drawn.resolved(plan)


def mirrored(shape: Shape, image: dict[str, str]) -> Shape:
    """`shape`'s mirror image under the axis, on its net's image."""
    r = shape.rect
    return Shape(
        shape.layer, Rect(-r.x1, r.y0, -r.x0, r.y1), image.get(shape.net, shape.net)
    )


def split(shapes: Collection[Shape], x: int) -> tuple[set[Shape], set[Shape]]:
    """The parts of `shapes` at least `x` from the axis, and those nearer."""
    outside: set[Shape] = set()
    inside: set[Shape] = set()
    for s in shapes:
        r = s.rect
        if r.x0 < -x:
            outside.add(Shape(s.layer, Rect(r.x0, r.y0, min(r.x1, -x), r.y1), s.net))
        if r.x1 > x:
            outside.add(Shape(s.layer, Rect(max(r.x0, x), r.y0, r.x1, r.y1), s.net))
        if r.x0 < x and r.x1 > -x:
            inside.add(
                Shape(s.layer, Rect(max(r.x0, -x), r.y0, min(r.x1, x), r.y1), s.net)
            )
    return outside, inside


def closer(shapes: Collection[Shape], space: int) -> list[tuple[Shape, Shape]]:
    """The pairs of `shapes` on one layer and on different nets that are
    nearer each other than `space`, or that touch if it is 0."""
    return [
        (a, b)
        for a, b in itertools.combinations(shapes, 2)
        if a.layer == b.layer
        and a.net
        and b.net
        and a.net != b.net
        and (a.rect.distance(b.rect) < space if space else a.rect.touches(b.rect))
    ]


def along(shapes: Collection[Shape], y: int) -> dict[str, list[tuple[int, int]]]:
    """The spans of x that each net's `shapes` cover along y, from the
    left."""
    spans: dict[str, list[tuple[int, int]]] = defaultdict(list)
    for s in sorted(shapes, key=lambda s: s.rect.x0):
        r = s.rect
        if not r.y0 < y < r.y1:
            continue
        net = spans[s.net]
        if net and r.x0 <= net[-1][1]:
            net[-1] = (net[-1][0], max(net[-1][1], r.x1))
        else:
            net.append((r.x0, r.x1))
    return dict(spans)
