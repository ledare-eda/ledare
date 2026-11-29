# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A fixture of Ledare's, which alike.py states with a Python `Netlist` too: a
differential pair with its loads, its tail and an equalizer, a chain of
resistors that biases the tail, binary-weighted capacitors, a diode and a
child with a pin left open. It states every word of the format."""

tail_ua = value_in(p().tail_current, "uA")
if tail_ua <= 0:
    fail("the tail current is %r uA, and a tail's current is positive" % tail_ua)

ports([
    inp("inp", edge = "bottom"),
    inp("inn", edge = "bottom"),
    out("outp", edge = "top"),
    out("outn", edge = "top"),
    inout("mid", edge = "left"),
    bias("vb", edge = "right"),
    clock("clk", edge = "top", complement = "clkb"),
    clock("clkb", edge = "top", complement = "clk"),
    supply("vdd"),
    ground("vss"),
    ground("sub", no_connect = True),
])

for name, gate, drain in [("M1", "inp", "outp"), ("M2", "inn", "outn")]:
    nmos(
        name,
        "core",
        d = drain,
        g = gate,
        s = "tail",
        b = "vss",
        w = p().input_width,
        l = p().input_length,
        fingers = p().input_fingers,
        multiplier = p().input_multiplier,
    )
nmos(
    "M3",
    "core",
    d = "tail",
    g = "vb",
    s = "vss",
    b = "vss",
    w = p().input_width,
    l = p().input_length,
    multiplier = int(tail_ua // 10),
)
nmos("M4", "core", d = "outp", g = "clkb", s = "outn", b = "vss", w = p().input_width, l = p().input_length)

# M4's dummy switches, one on each of its nodes, each half as wide, their
# gates on clk, the complement of M4's clock.
for name, node in [("MDP", "outp"), ("MDN", "outn")]:
    nmos(name, "core", d = node, g = "clk", s = node, b = "vss", w = p().input_width // 2, l = p().input_length)
for name, drain in [("M5", "outp"), ("M6", "outn")]:
    pmos(name, "core", d = drain, g = "clk", s = "vdd", b = "vdd", size = p().load_size)

taps = ["vdd"] + ["r%d" % k for k in range(1, p().units)] + ["vb"]
chain = ["R%d" % k for k in range(p().units)]
for k, name in enumerate(chain):
    resistor(
        name,
        "poly_high",
        a = taps[k],
        b = taps[k + 1],
        body = "vss",
        l = p().resistor_length,
        w = p().resistor_width,
    )
resistor("RD", "poly_high", a = "mid", b = "vss", body = "vss", l = p().resistor_length)

unit = dict(w = p().capacitor_side, l = p().capacitor_side)
bank = ["C%d" % k for k in range(p().bits)]
for k, name in enumerate(bank):
    capacitor(name, "mim", a = "vdd", b = "vss", multiplier = 1 << k, **unit)

diode("D1", "ndiode", a = "vss", c = "mid", w = p().diode_side, l = p().diode_side)
instance("XR", child("leg"), a = "mid", b = no_connect(), vss = "vss")

intents([
    symmetric("M1", "M2"),
    symmetric("M5", "M6"),
    minimal_match(["M1", "M2"]),
    moderate_match(chain, electrical = []),
    precise_match(bank, electrical = ["wiring_drop_match"], without = ["end_dummies"]),
    parasitic_symmetry(nets = ["outp", "outn"], exclude_capacitances = [("outp", "vdd")]),
    aging_critical("M3"),
    mirrored("R0", "R1"),
    sensitive("vb"),
    aggressor("clk"),
    speed_critical("clk"),
    resistance_critical("tail"),
    forward_biased("M4", "d", why = "clkb's feedthrough kicks outp below vss as M4 turns off"),
    symmetric("MDP", "MDN"),
    dummy_switch("MDP", switch = "M4", node = "outp", ratio = (1, 2)),
    dummy_switch("MDN", switch = "M4", node = "outn", ratio = (1, 2)),
    unit_devices(["M5", "M6"]),
    gate_direction(["M5", "M6"]),
    proximity(["M5", "M6"]),
    same_well(["M5", "M6"]),
    same_contact_positions(["M5", "M6"]),
    current_direction(["M5", "M6"]),
    interdigitation(["M5", "M6"]),
    end_dummies(["M5", "M6"]),
    equal_diffusion_lengths(["M5", "M6"]),
    equal_metal_coverage(["M5", "M6"]),
    no_mim_above(["M5", "M6"]),
    non_minimum_size(["M5", "M6"]),
    equal_wiring(["M5", "M6"]),
    common_centroid(["M5", "M6"]),
    equal_second_moments(["M5", "M6"]),
    compact_placement(["M5", "M6"]),
    equal_well_edges(["M5", "M6"]),
    no_unrelated_conductors(["M5", "M6"]),
    wiring_drop_match(["M5", "M6"]),
    equal_coupling_per_unit(["M5", "M6"]),
])
