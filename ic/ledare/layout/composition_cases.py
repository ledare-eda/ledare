"""Small flat-module layouts exercising independent frames on both PDKs.

Supply straps intentionally use the existing metal API. They are fixture
wiring, not a prototype of the future inter-stack routing language.
"""

from typing import Literal

from ic.ledare.layout.layout import (
    DrawnComposition,
    Layout,
    beside,
    row,
    stack,
    tap,
)
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, ground, inout, supply


def unequal(
    pdk: Pdk,
    *,
    align: Literal["bottom", "top"] = "bottom",
    nested: bool = False,
    shielded: bool = False,
) -> tuple[Layout, DrawnComposition]:
    core = pdk.device_class("core")
    netlist = Netlist()
    count = 3 if nested else 2
    for i in range(count):
        for name, make in (("MP", core.pmos), ("MN", core.nmos)):
            net = "vdd" if name == "MP" else "vss"
            # Right-hand stack is wider and has twice as many transistor rows.
            fingers = 24 if i == 1 else 4
            netlist.add(
                f"{name}{i}",
                make(
                    w=(1200 + 600 * i) * fingers, l=core.min_length_nm, fingers=fingers
                ),
                d=f"y{i}",
                g=f"a{i}",
                s=net,
                b=net,
            )
    ports = [supply("vdd"), ground("vss")]
    for i in range(count):
        ports.extend((inout(f"a{i}"), inout(f"y{i}")))
    block = netlist.build("unequal_stacks", ports)
    layout = Layout(block, pdk)
    children = []
    for i in range(count):
        p = tuple(row(f"MP{i} | MP{i}", name=f"p{j}") for j in range(1 + (i == 1)))
        n = tuple(row(f"MN{i} | MN{i}", name=f"n{j}") for j in range(1 + (i == 1)))
        children.append(
            stack(
                f"stage{i}",
                rows=(tap("vdd", name="supply"), *p, *n, tap("vss", name="ground")),
            )
        )
        if shielded:
            # The nested outer frame also exercises an exported drain whose
            # outer flank does not coincide with an ordinary supply column.
            victim = f"y{i}" if nested and i == count - 1 else f"a{i}"
            children[-1] = children[-1].shield(victim, by="vss")
    placement = (
        beside("stages", *children, align=align)
        if not nested
        else beside(
            "stages",
            children[0],
            beside("pair", *children[1:], align="top"),
            align=align,
        )
    )
    drawn = layout.rows(placement)
    strap_supplies(layout, drawn)
    return layout, drawn


def strap_supplies(layout: Layout, drawn: DrawnComposition) -> None:
    tech = layout.tech
    inset = tech.snap_up(max(tech.width("m4"), 1000))
    for net, y in (("vss", drawn.bbox.y0 + inset), ("vdd", drawn.bbox.y1 - inset)):
        xs = [p.rect.cx for p in drawn.pins if p.net == net]
        for x in xs:
            layout.via(net, x, y, "m3", "m4", landed=("m3", "m4"))
        layout.wire(net, "m4", (min(xs), y), (max(xs), y))


def split_pair(pdk: Pdk, *, crossed: bool = False) -> tuple[Layout, DrawnComposition]:
    """A schematic pair folded across two local reflection frames."""
    from ic.ledare.schematic.intents import Symmetric

    core = pdk.device_class("core")
    netlist = Netlist()
    for suffix in ("L", "R"):
        netlist.add(
            f"M{suffix}",
            core.nmos(w=8000, l=core.min_length_nm, fingers=4),
            d=f"y{suffix}",
            g=("yR" if suffix == "L" else "yL") if crossed else f"a{suffix}",
            s="vss",
            b="vss",
        )
    netlist.add_intents(Symmetric(("ML", "MR")))
    layout = Layout(
        netlist.build(
            "split_pair",
            [
                ground("vss"),
                inout("yL"),
                inout("yR"),
                *([] if crossed else [inout("aL"), inout("aR")]),
            ],
        ),
        pdk,
    )
    drawn = layout.rows(
        beside(
            "halves",
            *(
                stack(
                    name,
                    rows=(
                        row(
                            "ML MR | ML MR" if crossed else "ML | MR",
                            name="pair",
                            dummies=int(crossed),
                        ),
                        tap("vss", name="ground"),
                    ),
                )
                for name in ("first", "second")
            ),
        )
    )
    # Root columns already reach the common envelope; five ordinary m4 straps
    # join the folded device's terminals. Width is chosen to contain via pads.
    cut = layout.tech.cut_between("m3", "m4")
    enclosure = layout.tech.enclosure("m4", cut.name)
    width = max(
        layout.tech.width("m4"), cut.size_nm + 2 * max(enclosure.sides, enclosure.ends)
    )
    inset = layout.tech.snap_up(max(width, 700))
    pitch = layout.tech.snap_up(width + layout.tech.space("m4"))
    nets = ("vss", "yL", "yR") if crossed else ("vss", "aL", "yL", "aR", "yR")
    for i, net in enumerate(nets):
        y = drawn.bbox.y0 + inset + i * pitch
        assert y + width // 2 <= drawn.bbox.y1
        xs = [p.rect.cx for p in drawn.pins if p.net == net]
        for x in xs:
            layout.via(net, x, y, "m3", "m4", landed=("m3", "m4"))
        layout.wire(net, "m4", (min(xs), y), (max(xs), y), width=width)
    return layout, drawn
