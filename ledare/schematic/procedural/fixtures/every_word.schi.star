# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every word of the format, with its keywords."""

current = value_in(p().reference_current, "A")
if current <= 0:
    fail("the reference current is %r A, and no current is" % current)

right = child("right")

ports([
    inp("inp"),
    out("out"),
    inout("io"),
    port_group(
        "clocks",
        [
            clock("clk", complement = port("clkb")),
            clock("clkb", complement = port("clk")),
        ],
    ),
    bias("nbias"),
    supply("vdd"),
    ground("vss"),
    ground("sub", no_connect = True),
])

nmos("M1", "core", d = net("io"), g = net("inp"), s = net("vss"), b = net("vss"), w = 1000, l = 180, fingers = 2, multiplier = 3)
pmos("M2", "thick_oxide", d = net("io"), g = net("nbias"), s = net("vdd"), b = net("vdd"), size = p().header)
nmos("M3", "core", d = net("io"), g = net("inp"), s = net("vss"), b = net("vss"), size = p().header, copies = 3)
nmos("M4", "core", d = net("io"), g = net("clkb"), s = net("io"), b = net("vss"), size = dummy_switch_size(p().header, (1, 2)))
resistor("R1", "poly_high", a = net("inp"), b = net("mid"), body = net("vss"), l = 4000, w = 800, multiplier = 2)
resistor("R2", p().label, a = net("mid"), b = net("out"), body = net("vss"), l = p().unit_length)
capacitor("C1", "mim", a = net("out"), b = net("vss"), w = p().unit_width, l = p().unit_width, multiplier = 4)
diode("D1", "ndiode", a = net("vss"), c = net("inp"), w = 500, l = 500)
instance("XR", right, inp = net("inp"), out = net("out"), clk = net("clk"), clkb = net("clkb"), nbias = net("nbias"), vdd = net("vdd"), vss = net("vss"))
instance("XL", child("left"), a = net("mid"), b = no_connect(), vss = no_connect("spare"))

intents([
    precise_match([part("R1"), part("R2")], electrical = ["wiring_drop_match"], without = ["end_dummies"]),
    moderate_match([part("M1"), part("M2")], electrical = []),
    minimal_match([part("C1"), part("D1")]),
    symmetric(part("R1"), part("R2")),
    parasitic_symmetry(nets = [net("inp"), net("out")], capacitance = False, resistance = True, exclude_capacitances = [(net("out"), net("vdd")), [net("inp"), net("vss")]]),
    aging_critical(part("M1")),
    sensitive(net("inp")),
    aggressor(net("clk")),
    speed_critical(net("clk")),
    resistance_critical(net("mid")),
    forward_biased(term("M2.d"), why = "io swings above vdd"),
    mirrored(part("C1"), part("D1")),
    dummy_switch(part("M2"), switch = part("M1"), node = net("io"), ratio = (1, 2)),
    unit_devices([part("R1"), part("R2")]),
    gate_direction([part("R1"), part("R2")]),
    proximity([part("R1"), part("R2")]),
    same_well([part("R1"), part("R2")]),
    same_contact_positions([part("R1"), part("R2")]),
    current_direction([part("R1"), part("R2")]),
    interdigitation([part("R1"), part("R2")]),
    end_dummies([part("R1"), part("R2")]),
    equal_diffusion_lengths([part("R1"), part("R2")]),
    equal_metal_coverage([part("R1"), part("R2")]),
    no_mim_above([part("R1"), part("R2")]),
    non_minimum_size([part("R1"), part("R2")]),
    equal_wiring([part("R1"), part("R2")]),
    common_centroid([part("R1"), part("R2")]),
    equal_second_moments([part("R1"), part("R2")]),
    compact_placement([part("R1"), part("R2")]),
    equal_well_edges([part("R1"), part("R2")]),
    no_unrelated_conductors([part("R1"), part("R2")]),
    wiring_drop_match([part("R1"), part("R2")]),
    equal_coupling_per_unit([part("R1"), part("R2")]),
])
