"""Every word of the format, with its keywords."""

current = value_in(p().reference_current, "A")
if current <= 0:
    fail("the reference current is %r A, and no current is" % current)

right = child("right")

ports([
    inp("inp", edge = "bottom"),
    out("out", edge = "top"),
    inout("io", edge = "left"),
    clock("clk", edge = "top", complement = "clkb"),
    clock("clkb", edge = "top", complement = "clk"),
    bias("nbias", edge = "right"),
    supply("vdd"),
    ground("vss"),
    ground("sub", no_connect = True),
])

nmos("M1", "core", d = "io", g = "inp", s = "vss", b = "vss", w = 1000, l = 180, fingers = 2, multiplier = 3)
pmos("M2", "thick_oxide", d = "io", g = "nbias", s = "vdd", b = "vdd", size = p().header)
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
])
