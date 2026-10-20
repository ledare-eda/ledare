"""Small complete examples of declared connections, without coordinate wiring."""

from dataclasses import replace

from ic.ledare.layout.layout import (
    DrawnComposition,
    Layout,
    Plan,
    access,
    beside,
    capacitor,
    passive_stack,
    resistor,
    route,
    row,
    stack,
    tap,
)
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import Mirrored
from ic.ledare.schematic.schematic import Netlist, ground, inout, supply


def attachments(
    pdk: Pdk, *, cap_size: int = 10000, resistor_length: int = 5000, left: bool = False
) -> tuple[Layout, DrawnComposition]:
    """An inverter with series RC feedback, including its resistor body return."""
    netlist = Netlist()
    core = pdk.device_class("core")
    for name, make, bulk in (("MP", core.pmos, "vdd"), ("MN", core.nmos, "vss")):
        netlist.add(
            name,
            make(w=4000, l=core.min_length_nm, fingers=2),
            d="out",
            g="in",
            s=bulk,
            b=bulk,
        )
    netlist.add(
        "R",
        pdk.resistor_class("poly_high").resistor(l=resistor_length),
        a="out",
        b="n",
        body="vss",
    )
    netlist.add(
        "C", pdk.capacitor_class("mim").capacitor(w=cap_size, l=cap_size), a="n", b="in"
    )
    layout = Layout(
        netlist.build(
            "attached_feedback",
            [supply("vdd"), ground("vss"), inout("in", edge="top"), inout("out")],
        ),
        pdk,
    )
    transistors = stack(
        "inverter",
        rows=(
            tap("vdd"),
            row("MP", name="p"),
            row("MN", name="n"),
            tap("vss", name="ground"),
        ),
    )
    c = capacitor("C", contacts="right" if left else "left")
    r = resistor("R", flipped=True)
    feedback = passive_stack("feedback", c, r).join(c.terminal("a"), r.terminal("b"))
    accesses, routes = [], []
    for net, anchor, terminal in (
        ("out", transistors.row("n").terminal("MN", "d"), r.terminal("a")),
        ("in", transistors.row("n").terminal("MN", "g"), c.terminal("b")),
        ("vss", transistors.tap("ground"), r.terminal("body")),
    ):
        a = access(
            net,
            within=transistors,
            net=net,
            anchor=anchor,
            exit="left" if left else "right",
        )
        b = access(
            net,
            within=feedback,
            net=net,
            anchor=terminal,
            exit="right" if left else "left",
        )
        accesses.extend((a, b))
        routes.append(route(net, net=net, endpoints=(a, b)))
    order = (feedback, transistors) if left else (transistors, feedback)
    plan = layout.plan(
        Plan(
            placement=beside("feedback_amplifier", *order, align="top"),
            accesses=tuple(accesses),
            routes=tuple(routes),
        )
    )
    transistors = plan.placement.stack("inverter")
    plan = plan.with_placement(
        plan.placement.with_child(transistors, transistors.port("in", reach="top"))
    )
    return layout, layout.rows(plan)


def stages(
    pdk: Pdk,
    *,
    fanout: bool = False,
    fingers: int = 24,
    nested: bool = False,
    shielded: bool = False,
) -> tuple[Layout, DrawnComposition]:
    core = pdk.device_class("core")
    netlist = Netlist()
    for i in range(3 if nested else 2):
        for prefix, make in (("MP", core.pmos), ("MN", core.nmos)):
            bulk = "vdd" if prefix == "MP" else "vss"
            count = 4 if i == 0 else fingers
            netlist.add(
                f"{prefix}{i}",
                make(w=(1200 + 600 * i) * count, l=core.min_length_nm, fingers=count),
                d=("link", "out", "final")[i],
                g=("in", "link", "out")[i],
                s=bulk,
                b=bulk,
            )
    layout = Layout(
        netlist.build(
            "connected_stages",
            [
                supply("vdd"),
                ground("vss"),
                inout("in"),
                inout("final" if nested else "out"),
            ],
        ),
        pdk,
    )
    left = stack(
        "first",
        rows=(
            tap("vdd", name="well"),
            row("MP0 | MP0", name="p"),
            row("MN0 | MN0", name="n"),
            tap("vss", name="ground"),
        ),
    )
    right = stack(
        "second",
        rows=(
            tap("vdd", name="well"),
            row("MP1 | MP1", name="p0"),
            row("MP1 | MP1", name="p1"),
            row("MN1 | MN1", name="n0"),
            row("MN1 | MN1", name="n1"),
            tap("vss", name="ground"),
        ),
    )
    if shielded:
        left = left.shield("in", by="vss")
        right = right.shield("out", by="vss")
    placement = beside("stages", left, right)
    source = access(
        "signal",
        within=left,
        net="link",
        anchor=left.row("n").terminal("MN0", "d"),
        exit="right",
    )
    sink = access(
        "signal",
        within=right,
        net="link",
        anchor=right.row("n0").terminal("MN1", "g"),
        exit="left",
    )
    endpoints = (source, sink)
    if fanout:
        endpoints += (
            access(
                "other_gate",
                within=right,
                net="link",
                anchor=right.row("n1").terminal("MN1", "g"),
                exit="left",
            ),
        )
    accesses = list(endpoints)
    routes = [route("signal", net="link", endpoints=endpoints)]
    for label, net, tap_name in (("power", "vdd", "well"), ("ground", "vss", "ground")):
        a = access(label, within=left, net=net, anchor=left.tap(tap_name), exit="right")
        b = access(
            label, within=right, net=net, anchor=right.tap(tap_name), exit="left"
        )
        accesses.extend((a, b))
        routes.append(route(label, net=net, endpoints=(a, b)))
    if nested:
        last = stack(
            "third",
            rows=(
                tap("vdd", name="well"),
                row("MP2 | MP2", name="p"),
                row("MN2 | MN2", name="n"),
                tap("vss", name="ground"),
            ),
        )
        placement = beside("chain", placement, last, align="top")
        for label, net, a_anchor, b_anchor in (
            (
                "next_signal",
                "out",
                right.row("n1").terminal("MN1", "d"),
                last.row("n").terminal("MN2", "g"),
            ),
            ("next_power", "vdd", right.tap("well"), last.tap("well")),
            ("next_ground", "vss", right.tap("ground"), last.tap("ground")),
        ):
            a = access(label, within=right, net=net, anchor=a_anchor, exit="right")
            b = access(label, within=last, net=net, anchor=b_anchor, exit="left")
            accesses.extend((a, b))
            routes.append(route(label, net=net, endpoints=(a, b)))
    plan = layout.plan(
        Plan(placement=placement, accesses=tuple(accesses), routes=tuple(routes))
    )
    return layout, layout.rows(plan)


def opposing(pdk: Pdk, *, authored: bool = False) -> tuple[Layout, DrawnComposition]:
    """One opposing-arm level needs B left of A; other exits have distinct heights."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for side in ("L", "R"):
        for i in range(2):
            net = ("a" if i == 0 else "b") if side == "L" else ("b" if i == 0 else "a")
            width = 5000 if side == "R" and i == 1 else 1200
            netlist.add(
                f"M{side}{i}",
                core.nmos(w=width * 2, l=core.min_length_nm, fingers=2),
                d=f"o{side}{i}",
                g=net,
                s="vss",
                b="vss",
            )
    ports = [
        ground("vss"),
        inout("a"),
        inout("b"),
        *(inout(f"o{s}{i}") for s in ("L", "R") for i in range(2)),
    ]
    layout = Layout(netlist.build("opposing_exits", ports), pdk)
    left = stack(
        "left",
        rows=(
            row("ML0 | ML0", name="upper", sd="up"),
            row("ML1 | ML1", name="lower", sd="up"),
            tap("vss", name="ground"),
        ),
    )
    right = stack(
        "right",
        rows=(
            row("MR0 | MR0", name="upper", sd="up"),
            row("MR1 | MR1", name="lower", sd="up"),
            tap("vss", name="ground"),
        ),
    )
    placement = beside("pair", left, right)
    accesses, routes = [], []
    for net, lrow, lname, rrow, rname in (
        ("a", "upper", "ML0", "lower", "MR1"),
        ("b", "lower", "ML1", "upper", "MR0"),
    ):
        a = access(
            net,
            within=left,
            net=net,
            anchor=left.row(lrow).terminal(lname, "g"),
            exit="right",
        )
        b = access(
            net,
            within=right,
            net=net,
            anchor=right.row(rrow).terminal(rname, "g"),
            exit="left",
        )
        accesses.extend((a, b))
        routes.append(route(net, net=net, endpoints=(a, b)))
    a = access(
        "ground", within=left, net="vss", anchor=left.tap("ground"), exit="right"
    )
    b = access(
        "ground", within=right, net="vss", anchor=right.tap("ground"), exit="left"
    )
    accesses.extend((a, b))
    routes.append(route("ground", net="vss", endpoints=(a, b)))
    plan = layout.plan(
        Plan(placement=placement, accesses=tuple(accesses), routes=tuple(routes))
    )
    if authored:
        gap = plan.corridors[0]
        plan = plan.with_corridor(
            gap, replace(gap, lanes=(gap.lane("b"), gap.lane("a"), gap.lane("ground")))
        )
    return layout, layout.rows(plan)


def balanced(
    pdk: Pdk, *, inward: bool = False, split: bool = False
) -> tuple[Layout, DrawnComposition]:
    """A gate exit reflects a local stub onto the other net of a pair."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for suffix in ("L", "R"):
        netlist.add(
            f"M{suffix}",
            core.nmos(w=2400, l=core.min_length_nm, fingers=2),
            d=f"y{suffix}",
            g=f"a{suffix}",
            s="vss",
            b="vss",
        )
    netlist.add_intents(Mirrored(("ML", "MR")))
    netlist.add(
        "MN",
        core.nmos(w=4000, l=core.min_length_nm, fingers=2),
        d="z",
        g="aR",
        s="vss",
        b="vss",
    )
    layout = Layout(
        netlist.build(
            "balanced_exit",
            [
                ground("vss"),
                inout("aL"),
                inout("yL"),
                inout("yR"),
                inout("z"),
            ],
        ),
        pdk,
    )
    left = stack(
        "pair",
        rows=(
            row("MR | ML" if inward else "ML | MR", name="input", sd="up"),
            *((row("MR | ML", name="lower", sd="down"),) if split else ()),
            tap("vss", name="ground"),
        ),
    )
    right = stack(
        "load",
        rows=(
            row("MN | MN", name="device", sd="up"),
            tap("vss", name="ground"),
        ),
    )
    a = access(
        "signal",
        within=left,
        net="aR",
        anchor=left.row("input").terminal(
            "MR", "g", segment="right" if split else "whole"
        ),
        exit="right",
        balance="local_mate",
    )
    b = access(
        "signal",
        within=right,
        net="aR",
        anchor=right.row("device").terminal("MN", "g"),
        exit="left",
    )
    c = access(
        "ground", within=left, net="vss", anchor=left.tap("ground"), exit="right"
    )
    d = access(
        "ground", within=right, net="vss", anchor=right.tap("ground"), exit="left"
    )
    plan = layout.plan(
        Plan(
            placement=beside("stages", left, right),
            accesses=(a, b, c, d),
            routes=(
                route("signal", net="aR", endpoints=(a, b)),
                route("ground", net="vss", endpoints=(c, d)),
            ),
        )
    )
    return layout, layout.rows(plan)
