# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every word of the format, with its keywords."""

current = value_in(p().reference_current, "A")
if current <= 0:
    fail("the reference current is %r A, and no current is" % current)

right = child("right")

ports([
    inp("inp", edge = "bottom"),
    out("out", edge = "top"),
    inout("io", edge = "left"),
    port_group(
        "clocks",
        [
            clock("clk", edge = "top", complement = "clkb"),
            clock("clkb", edge = "top", complement = "clk"),
        ],
    ),
    bias("nbias", edge = "right"),
    supply("vdd"),
    ground("vss"),
    ground("sub", no_connect = True),
])

nmos("M1", "core", d = "io", g = "inp", s = "vss", b = "vss", w = 1000, l = 180, fingers = 2, multiplier = 3)
pmos("M2", "thick_oxide", d = "io", g = "nbias", s = "vdd", b = "vdd", size = p().header)
nmos("M3", "core", d = "io", g = "inp", s = "vss", b = "vss", size = p().header, copies = 3)
nmos("M4", "core", d = "io", g = "clkb", s = "io", b = "vss", size = dummy_switch_size(p().header, (1, 2)))
resistor("R1", "poly_high", a = "inp", b = "mid", body = "vss", l = 4000, w = 800, multiplier = 2)
resistor("R2", p().label, a = "mid", b = "out", body = "vss", l = p().unit_length)
capacitor("C1", "mim", a = "out", b = "vss", w = p().unit_width, l = p().unit_width, multiplier = 4)
diode("D1", "ndiode", a = "vss", c = "inp", w = 500, l = 500)
instance("XR", right, inp = "inp", out = "out", clk = "clk", clkb = "clkb", nbias = "nbias", vdd = "vdd", vss = "vss")
instance("XL", child("left"), a = "mid", b = no_connect(), vss = no_connect("spare"))

intents([
    precise_match(["R1", "R2"], electrical = ["wiring_drop_match"], without = ["end_dummies"]),
    moderate_match(["M1", "M2"], electrical = []),
    minimal_match(["C1", "D1"]),
    symmetric("R1", "R2"),
    parasitic_symmetry(nets = ["inp", "out"], capacitance = False, resistance = True, exclude_capacitances = [("out", "vdd"), ["inp", "vss"]]),
    aging_critical("M1"),
    sensitive("inp"),
    aggressor("clk"),
    speed_critical("clk"),
    resistance_critical("mid"),
    forward_biased("M2", "d", why = "io swings above vdd"),
    mirrored("C1", "D1"),
    dummy_switch("M2", switch = "M1", node = "io", ratio = (1, 2)),
    unit_devices(["R1", "R2"]),
    gate_direction(["R1", "R2"]),
    proximity(["R1", "R2"]),
    same_well(["R1", "R2"]),
    same_contact_positions(["R1", "R2"]),
    current_direction(["R1", "R2"]),
    interdigitation(["R1", "R2"]),
    end_dummies(["R1", "R2"]),
    equal_diffusion_lengths(["R1", "R2"]),
    equal_metal_coverage(["R1", "R2"]),
    no_mim_above(["R1", "R2"]),
    non_minimum_size(["R1", "R2"]),
    equal_wiring(["R1", "R2"]),
    common_centroid(["R1", "R2"]),
    equal_second_moments(["R1", "R2"]),
    compact_placement(["R1", "R2"]),
    equal_well_edges(["R1", "R2"]),
    no_unrelated_conductors(["R1", "R2"]),
    wiring_drop_match(["R1", "R2"]),
    equal_coupling_per_unit(["R1", "R2"]),
])
