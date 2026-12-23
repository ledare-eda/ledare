# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A fixture of Ledare's, which alike.py states with a Python `Netlist` too: a
differential pair with its loads, its tail and an equalizer, a chain of
resistors that biases the tail, binary-weighted capacitors, a diode and a
child with a connection left open. It states every word of the format."""

tail_ua = value_in(p().tail_current, "uA")
if tail_ua <= 0:
    fail("the tail current is %r uA, and a tail's current is positive" % tail_ua)

ports([
    inp("inp"),
    inp("inn"),
    out("outp"),
    out("outn"),
    inout("mid"),
    bias("vb"),
    clock("clk", complement = port("clkb")),
    clock("clkb", complement = port("clk")),
    supply("vdd"),
    ground("vss"),
    ground("sub", no_connect = True),
])

for name, gate, drain in [("M1", "inp", "outp"), ("M2", "inn", "outn")]:
    nmos(
        name,
        "core",
        d = net(drain),
        g = net(gate),
        s = net("tail"),
        b = net("vss"),
        w = p().input_width,
        l = p().input_length,
        fingers = p().input_fingers,
        multiplier = p().input_multiplier,
    )
nmos(
    "M3",
    "core",
    d = net("tail"),
    g = net("vb"),
    s = net("vss"),
    b = net("vss"),
    w = p().input_width,
    l = p().input_length,
    multiplier = int(tail_ua // 10),
)
nmos("M4", "core", d = net("outp"), g = net("clkb"), s = net("outn"), b = net("vss"), w = p().input_width, l = p().input_length)

# M4's dummy switches, one on each of its nodes, each half as wide, their
# gates on clk, the complement of M4's clock.
for name, node in [("MDP", "outp"), ("MDN", "outn")]:
    nmos(name, "core", d = net(node), g = net("clk"), s = net(node), b = net("vss"), w = p().input_width // 2, l = p().input_length)
for name, drain in [("M5", "outp"), ("M6", "outn")]:
    pmos(name, "core", d = net(drain), g = net("clk"), s = net("vdd"), b = net("vdd"), size = p().load_size)

taps = ["vdd"] + ["r%d" % k for k in range(1, p().units)] + ["vb"]
chain = ["R%d" % k for k in range(p().units)]
for k, name in enumerate(chain):
    resistor(
        name,
        "poly_high",
        a = net(taps[k]),
        b = net(taps[k + 1]),
        body = net("vss"),
        l = p().resistor_length,
        w = p().resistor_width,
    )
resistor("RD", "poly_high", a = net("mid"), b = net("vss"), body = net("vss"), l = p().resistor_length)

unit = dict(w = p().capacitor_side, l = p().capacitor_side)
bank = ["C%d" % k for k in range(p().bits)]
for k, name in enumerate(bank):
    capacitor(name, "mim", a = net("vdd"), b = net("vss"), multiplier = 1 << k, **unit)

diode("D1", "ndiode", a = net("vss"), c = net("mid"), w = p().diode_side, l = p().diode_side)
instance("XR", child("leg"), a = net("mid"), b = no_connect(), vss = net("vss"))

intents([
    symmetric(part("M1"), part("M2")),
    symmetric(part("M5"), part("M6")),
    minimal_match([part("M1"), part("M2")]),
    moderate_match([part(name) for name in chain], electrical = []),
    precise_match([part(name) for name in bank], electrical = ["wiring_drop_match"], without = ["end_dummies"]),
    parasitic_symmetry(nets = [net("outp"), net("outn")], exclude_capacitances = [(net("outp"), net("vdd"))]),
    aging_critical(part("M3")),
    mirrored(part("R0"), part("R1")),
    sensitive(net("vb")),
    aggressor(net("clk")),
    speed_critical(net("clk")),
    resistance_critical(net("tail")),
    forward_biased(term("M4.d"), why = "clkb's feedthrough kicks outp below vss as M4 turns off"),
    symmetric(part("MDP"), part("MDN")),
    dummy_switch(part("MDP"), switch = part("M4"), node = net("outp"), ratio = (1, 2)),
    dummy_switch(part("MDN"), switch = part("M4"), node = net("outn"), ratio = (1, 2)),
    unit_devices([part("M5"), part("M6")]),
    gate_direction([part("M5"), part("M6")]),
    proximity([part("M5"), part("M6")]),
    same_well([part("M5"), part("M6")]),
    same_contact_positions([part("M5"), part("M6")]),
    current_direction([part("M5"), part("M6")]),
    interdigitation([part("M5"), part("M6")]),
    end_dummies([part("M5"), part("M6")]),
    equal_diffusion_lengths([part("M5"), part("M6")]),
    equal_metal_coverage([part("M5"), part("M6")]),
    no_mim_above([part("M5"), part("M6")]),
    non_minimum_size([part("M5"), part("M6")]),
    equal_wiring([part("M5"), part("M6")]),
    common_centroid([part("M5"), part("M6")]),
    equal_second_moments([part("M5"), part("M6")]),
    compact_placement([part("M5"), part("M6")]),
    equal_well_edges([part("M5"), part("M6")]),
    no_unrelated_conductors([part("M5"), part("M6")]),
    wiring_drop_match([part("M5"), part("M6")]),
    equal_coupling_per_unit([part("M5"), part("M6")]),
])
