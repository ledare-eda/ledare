# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Fixtures for the tests of the rows' placement: the PDKs they draw on and
their rules (`tech`, and `varied` for rules of one's own); schematics'
MOSFETs as layouts get them (`devices`), with pictures of them, gathered
in `pictures`; random pictures (`random_pictures`); a picture's rows
(`rows_of`, of row strings that `parse_row` reads), placed (`placed`); the
rows placed of devices given by name (`place`, `place_frames`), as
`Layout.place_rows` and `place_frames` place a layout's; and placed rows
moved (`shifted`). The rows' crate's own tests share copies of the
pictures and their transistors (rows/fixtures_tests.rs).

A picture lists rows from the top down, a line each: device names from
left to right, with "|" for the axis of a mirrored row, or `tap <net>`,
and "#" before a comment. The tests keep their corpora of rows as
pictures, which `rows_of` reads into the rows that layouts declare with
`row` and `tap`; and a row of cells (`instances`), as Stick's `cells`
declares one; blocks can't import this module."""

from __future__ import annotations

import copy
import dataclasses
import functools
import random
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence
from types import MappingProxyType

from ledare.circuit import circuit_pb2
from ledare.circuit.devices import terminals
from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.rows import declarations_pb2
from ledare.layout.rows.declarations import (
    CellRow,
    RowsError,
    Sd,
    Taps,
    Transistors,
    _caller,
    crate,
)
from ledare.layout.rows.native import (
    AtLeast,
    Frame,
    Gap,
    Instances,
    Native,
    NativeRows,
    TapDistance,
    _mirrored_wrong,
    request,
)
from ledare.layout.rows.native import (
    placed as placed_request,
)
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Netlist
from ledare.schematic.testing import fragment

# The PDKs that the tests draw on. A new PDK's name goes here, and its
# descriptor in the "testing" target's deps.
PDKS = ("gf180mcuD", "sky130A")


@functools.cache
def tech(name: str) -> Tech:
    """The layout rules of PDK `name`, loaded once for all of a test's
    cases."""
    return Tech(pdk_testing.load(name))


def varied(
    name: str,
    layers: Mapping[tuple[str, str], int] | None = None,
    grid: int = 0,
    change: Callable[[pdk_pb2.Pdk], None] | None = None,
) -> Tech:
    """The rules of PDK `name`, for a test of rules that the PDKs don't
    have: with some of its layers' rules changed, by layer and field, on
    another grid if `grid` is given, and as `change` changes its
    descriptor."""
    pdk = tech(name).pdk
    descriptor = copy.deepcopy(pdk.descriptor)
    found = {layer.name: layer for layer in descriptor.layout.layers}
    for (layer, field), value in (layers or {}).items():
        setattr(found[layer], field, value)
    if grid:
        descriptor.grid_nm = grid
    if change:
        change(descriptor)
    return Tech(dataclasses.replace(pdk, descriptor=descriptor))


def devices(netlist: Netlist) -> dict[str, circuit_pb2.Mosfet]:
    """The MOSFETs of `netlist`, by name, as layouts get them: in a
    fragment of a circuit (`fragment`), so that each gate has a path to a
    port."""
    block = fragment(netlist, "rows")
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


# The inverter's well and substrate taps back to back between its
# transistors, as in standard cells turned inside out.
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
    """A cross-coupled pair and its outputs, in one row."""
    return nmos(
        pdk,
        ("M1", "q", "qb", "vss", 1),
        ("M2", "qb", "q", "vss", 1),
        ("M3", "o1", "q", "vss", 1),
        ("M4", "o2", "qb", "vss", 1),
    )


# Rows of both polarities between their taps.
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


# Rows of NMOS of one and two fingers on many nets, above their tap.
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


# A picture to place: its text, and its transistors by name.
Drawable = tuple[str, dict[str, circuit_pb2.Mosfet]]


def pictures(pdk: pdk_lib.Pdk) -> dict[str, Drawable]:
    """The pictures above with their transistors, by name."""
    return {
        "inverter": (INVERTER, inverter(pdk)),
        "pair": (PAIR, pair(pdk)),
        "mirror": (MIRROR, mirror(pdk)),
        "quad": (QUAD, quad(pdk)),
        "mirror_load": (MIRROR_LOAD, mirror_load(pdk)),
        "cascoded_load": (CASCODED_LOAD, mirror_load(pdk, cascoded=True)),
        "three_lost": (THREE_LOST, three_lost(pdk)),
        "turned": (TURNED, turned(pdk)),
        "stuck": (STUCK, stuck(pdk)),
        "taps_between": (TAPS_BETWEEN, inverter(pdk, fingers=2)),
        "latch_in_a_row": (LATCH_IN_A_ROW, latch_in_a_row(pdk)),
    }


# Nets of random pictures: pairs that mirror to each other, and nets that
# are their own images.
_PAIRS = {"p": "q", "q": "p", "r": "s", "s": "r", "u": "w", "w": "u"}
_OWN = ("t", "vss")


def random_picture(
    rng: random.Random, most: int = 4, tap_above: bool = False
) -> tuple[str, list[tuple[str, str, str, str, int]]]:
    """A picture of two to `most` rows of NMOS transistors above a tap row
    (and below another, if `tap_above`), each row mirrored (a transistor
    across the axis, or pairs whose nets are mostly mirror images) or a
    centred row that isn't, of one finger or two, on random nets; its
    transistors as `nmos` takes them."""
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
    # Some of the nets were drawn as ports, which nothing reads now; the
    # draws stay, so that each seed gives the pictures that it gave.
    for _ in used:
        rng.random()
    return "\n".join(lines), devices


# The families of random pictures that the tests draw on each PDK: their
# name, how many, their seed ("{pdk}" is the PDK's name), and
# `random_picture`'s `most` and `tap_above`.
RANDOM_FAMILIES = (
    ("random", 300, "{pdk}", 4, False),
    ("tall", 100, "{pdk} tall", 6, True),
)


def random_pictures(
    tech: Tech,
) -> Iterator[tuple[str, str, dict[str, circuit_pb2.Mosfet]]]:
    """The random pictures of `RANDOM_FAMILIES` on `tech`'s PDK, by name
    ("random 17", "tall 4"): each picture with its transistors, as `nmos`
    makes them."""
    for family, count, seed, most, tap_above in RANDOM_FAMILIES:
        rng = random.Random(seed.format(pdk=tech.pdk.name))
        for k in range(count):
            picture, transistors = random_picture(rng, most, tap_above)
            yield f"{family} {k}", picture, nmos(tech.pdk, *transistors)


def parse_row(
    text: str,
) -> tuple[tuple[str, ...], tuple[str, ...] | None, tuple[str, ...]]:
    """The left and the right side of row string `text` (see `row`), the
    right None for a row without an axis, and the marks between the left
    side's neighbours, () where it has none; a `RowsError` if it isn't a
    row (rows/declarations.rs's `parse_row`)."""
    left, right, marks = crate.parse_row(text)
    return tuple(left), None if right is None else tuple(right), tuple(marks)


def instances(
    names: str,
    *,
    name: str,
    mirrored: Collection[str] = (),
    turned: Mapping[str, int] | None = None,
) -> Instances:
    """A row of cells for the rows' placement, as Stick's `cells` declares
    one: ``names``, the schematic's instances, left to right, separated by
    spaces, with ``|``, the axis, between the halves of a mirrored row;
    ``mirrored``, those mirrored left to right; and ``turned``, each turned
    counterclockwise after it is mirrored, by name, by 90, 180 or 270
    degrees, so that a cell flipped top to bottom is mirrored and turned by
    180: instances("X1 X2", name="stages"), instances("X1 X2", name="pair",
    mirrored=("X1",), turned={"X2": 180}). It declares the row as the
    deleted `native.instances` did, the caller's line its source: a row
    string that isn't one, a name twice, a mirrored or turned instance that
    isn't the row's, and a turn of none of the three, are a RowsError,
    after that line."""
    source = _caller()
    left, right = crate.instances(names, name, source)
    if isinstance(mirrored, str):
        raise _mirrored_wrong(source, names, name, mirrored)
    return Instances(
        tuple(left),
        None if right is None else tuple(right),
        name,
        tuple(mirrored),
        tuple((turned or {}).items()),
        source=source,
    )


def rows_of(picture: str, sd: Sd | None = None) -> tuple[CellRow, ...]:
    """The rows of `picture`, from the top down, as `row` and `tap` declare
    them: each named after its line ("line3"), with the line as its source
    ("line 3"), and turned as `sd` says, or open."""
    rows: list[CellRow] = []
    for number, text in enumerate(picture.splitlines(), start=1):
        text = text.split("#", 1)[0].strip()
        if not text:
            continue
        name, source = f"line{number}", f"line {number}"
        words = text.split()
        if words[0] == "tap":
            if len(words) != 2:
                raise RowsError(f"{source}: a tap row is `tap <net>`")
            rows.append(Taps(words[1], name=name, source=source))
            continue
        if words.count("|") > 1:
            raise RowsError(f"{source}: a row has at most one `|`")
        left, right, marks = parse_row(text)
        rows.append(
            Transistors(left, right, sd=sd, name=name, marks=marks, source=source)
        )
    if not rows:
        raise RowsError("the picture has no rows")
    return tuple(rows)


def placed(
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    sd: Sd = "up",
    dummies: int = 0,
) -> NativeRows:
    """The rows of `picture` placed as `Layout.place_rows` places them,
    each row of transistors turned as `sd` says, with `dummies` at its
    ends, every gap as near as the rules let the rows be."""
    rows = [
        dataclasses.replace(r, dummies=dummies) if isinstance(r, Transistors) else r
        for r in rows_of(picture, sd)
    ]
    return place(tech, rows, devices)


def shifted(placed: NativeRows, dx: int, dy: int = 0) -> NativeRows:
    """``placed`` moved by ``dx`` across and ``dy`` up, as far as the facing
    of frames reads it (`facing.clearance`): its rows' offsets, envelopes
    and active regions, its shapes, and the shapes that its owners and
    edges key."""

    def shape(s: Shape) -> Shape:
        return Shape(s.layer, s.rect.moved(dx, dy), s.net)

    return dataclasses.replace(
        placed,
        rows=tuple(
            dataclasses.replace(
                r,
                active=r.active.moved(dx, dy),
                envelope=r.envelope.moved(dx, dy),
                offset=r.offset + dy,
            )
            for r in placed.rows
        ),
        shapes=tuple(shape(s) for s in placed.shapes),
        owners={shape(s): r for s, r in placed.owners.items()},
        edges={shape(s): e for s, e in placed.edges.items()},
    )


def module(
    devices: Mapping[str, circuit_pb2.Mosfet],
    resistors: Mapping[str, circuit_pb2.PdkResistor] = MappingProxyType({}),
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor] = MappingProxyType({}),
    instances: Sequence[circuit_pb2.Instance] = (),
    grounds: Collection[str] = (),
    ports: Collection[str] = (),
    groups: Sequence[Collection[str]] = (),
) -> circuit_pb2.Module:
    """A module of the devices given by name, and of ``instances``, as a
    request holds a schematic's, with a ground port on each net of
    ``grounds``, which a tap row of no transistor's bulk may tie the
    substrate to, a signal port on each of ``ports``, which the rows
    never draw without a contact, and a matched group of each of
    ``groups``' members, which the rows keep contacted alike
    (rows/uncontacted.rs). Its nets are those of its ports, its devices'
    terminals and its instances' connections, each once, in the order
    first named, as a schematic lists them, which a tap row's net is one of
    (rows/checking.rs's `unknown_nets`)."""
    module = circuit_pb2.Module()
    for net in grounds:
        module.ports.add(name=net, role=circuit_pb2.Port.GROUND)
    for net in ports:
        module.ports.add(name=net, role=circuit_pb2.Port.SIGNAL)
    found = module.netlist.devices
    for name, mosfet in devices.items():
        found.add(name=name, mosfet=mosfet)
    for name, resistor in resistors.items():
        found.add(name=name, pdk_resistor=resistor)
    for name, capacitor in capacitors.items():
        found.add(name=name, pdk_capacitor=capacitor)
    module.netlist.instances.extend(instances)
    for members in groups:
        module.netlist.intents.add().match.members.extend(sorted(members))
    named = [p.name for p in module.ports]
    named += [net for device in found for _, net in terminals(device)]
    named += [c.net for i in instances for c in i.connections]
    module.netlist.nets.extend(list(dict.fromkeys(n for n in named if n)))
    return module


def _nm(gap: Gap) -> int:
    """A gap that a lowering found, in nm."""
    return gap.nm if isinstance(gap, AtLeast) else gap


def place(
    tech: Tech,
    rows: Sequence[Native],
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    resistors: Mapping[str, circuit_pb2.PdkResistor] = MappingProxyType({}),
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor] = MappingProxyType({}),
    gaps: Sequence[Gap] = (),
    stated: Sequence[Gap] | None = None,
    rail_widths: Mapping[str, int] | None = None,
    matched: Collection[str] = (),
    current: Sequence[Collection[str]] = (),
    single: Collection[str] = (),
    instances: Sequence[circuit_pb2.Instance] = (),
    cells: Sequence[cell_pb2.Library] = (),
    modules: Sequence[circuit_pb2.Module] = (),
    meets: Sequence[declarations_pb2.Meet] = (),
    fill_groups: Sequence[declarations_pb2.FillGroup] = (),
    grounds: Collection[str] = (),
    ports: Collection[str] = (),
    groups: Sequence[Collection[str]] = (),
) -> NativeRows:
    """``rows`` placed as `Layout.place_rows` places a layout's, from the
    top down, of the schematic's ``devices`` given by name, its ground ports
    on ``grounds``, its other ports on ``ports`` and its matched groups
    ``groups``, each by its members, with minimum adjacent
    gaps in nm, through the placement's request (`request`). A
    row of cells places the schematic's ``instances`` as ``cells``, their
    blocks' Libraries, of ``modules``, their blocks' modules, ``meets``
    join rows of cells' pins, as a stick diagram's do, and the cells of each
    of ``fill_groups``' instances keep no fill marker's space from each
    other, as a diagram's `exclude_fill` merges their fill exclusions.

    Orientations must be stated. Omitted, every gap is ``auto``: as near as
    the PDK's clearances let the rows be. Tap rails span the native diffusion
    width, and the lowest row keeps its primitive origin; each is the least
    that holds a via's pad, or as tall as `tap(..., rail_width=nm)` states, or
    the legacy ``rail_widths`` for taps without a declared width, not both.
    A gap given as a number is pinned: a route cannot move the rows apart
    there; one that is ``AtLeast`` a number, the lowering may widen. Where
    the lowering places the rows again, wider, at ``gaps``, ``stated`` are
    the gaps as the layout stated them. A resistor row
    draws ``resistors``, the schematic's, by name, and a
    capacitor row ``capacitors``. The transistors of
    ``matched``, the schematic's matched ones, have their cuts enclosed as
    the PDK asks for a matched transistor's (`mos.Group.matched`), and the
    rows that hold the members of ``current``, the schematic's matched
    groups that ask for the same current direction, are turned for it where
    turning them can (rows/planning.rs's `plan`). A gate's head holds two cuts at
    least, but on the nets of ``single``, those that the block states keep
    single cuts (`Layout.single_cuts`), one (mos.rs's `mos_row`)."""
    found = request(
        tech,
        module(devices, resistors, capacitors, instances, grounds, ports, groups),
        rows=rows,
        gaps=gaps if stated is None else stated,
        rail_widths=rail_widths,
        matched=matched,
        current=current,
        single=single,
        at=None if stated is None else [[_nm(g) for g in gaps]],
        cells=cells,
        modules=modules,
        meets=meets,
        fill_groups=fill_groups,
    )
    return placed_request(found, rows=rows, mosfets=devices, rail_widths=rail_widths)


def place_frames(
    tech: Tech,
    frames: Sequence[Frame],
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    resistors: Mapping[str, circuit_pb2.PdkResistor] = MappingProxyType({}),
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor] = MappingProxyType({}),
    gaps: Sequence[Gap] = (),
    align: str | tuple[str, ...],
    rail_widths: Mapping[str, int] | None = None,
    at: Sequence[Sequence[int]] | None = None,
    apart: Sequence[int] | None = None,
    matched: Collection[str] = (),
    current: Sequence[Collection[str]] = (),
    single: Collection[str] = (),
) -> NativeRows:
    """``frames`` placed as `Layout.place_frames` places a layout's, side
    by side, left to right, of the schematic's ``devices`` given by name:
    each frame's rows as
    `place` places one frame's, about an axis of its own, with its gaps;
    the frames aligned at their top rows' tops or their bottom rows'
    bottoms (``align``), or at the middles of the rails of the rows that
    ``align`` names, one row with a rail in each frame, left to right (a
    tap row, or a resistor row with its tap), the first where `place` puts
    it, its axis at x = 0 and its bottom row's origin at y = 0; and each
    frame as near the frames before it as the rules between their shapes
    allow, implants and wells among them, a passive row's drawing's
    clearance kept from its envelope, and n+ and p+ implants not
    overlapping, but at least the gap stated from the one before, envelope
    to envelope.
    ``gaps`` gives one between each two neighbouring frames, as `place`
    takes a gap between rows: ``auto``, ``at_least(n)``, which a lowering
    may widen, or a number of nm, pinned; omitted, every one is ``auto``.
    Where a lowering places the frames again (`Layout._widened`), ``at`` are
    each frame's gaps between its rows, and ``apart`` the gaps between the
    frames where its solve put them, the pinned too: each frame then stands
    there, refused where that breaks the gap stated before it or the rules
    between their shapes. ``rail_widths``, by tap rows'
    names, unique across the frames as all rows' names are, ``matched`` and
    ``current`` are as `place` takes them, each frame's rows turned for
    ``current`` by what they hold, apart from the others'."""
    found = request(
        tech,
        module(devices, resistors, capacitors),
        frames=frames,
        gaps=gaps,
        align=align,
        rail_widths=rail_widths,
        matched=matched,
        current=current,
        single=single,
        at=at,
        apart=apart,
    )
    return placed_request(
        found, frames=frames, mosfets=devices, rail_widths=rail_widths
    )


def tap_distance_words(found: TapDistance) -> str:
    """What the rows' description says of a row's tap distance, as the
    crate writes it (rows/native.rs's `TapDistance::describe`), which a
    test holds the description to: its furthest point and distance in um,
    the PDK's limit, and the tap rows that hold it."""
    far = found.furthest
    rows = "tap row" if len(found.taps) == 1 else "tap rows"
    return (
        f"furthest point ({far.x / 1000:g}, {far.y / 1000:g}) um, "
        f"tap distance {far.distance / 1000:.3f} um, "
        f"limit {found.limit / 1000:g} um, held by {rows} " + " and ".join(found.taps)
    )


def tap_distance_moved(found: TapDistance, dx: int, dy: int) -> TapDistance:
    """A row's tap distance where its frame moved by (dx, dy): its furthest
    point moved, its distance, limit and tap rows kept, as the crate moves
    it (rows/native.rs's `TapDistance::moved`)."""
    far = found.furthest
    return dataclasses.replace(
        found, furthest=dataclasses.replace(far, x=far.x + dx, y=far.y + dy)
    )
