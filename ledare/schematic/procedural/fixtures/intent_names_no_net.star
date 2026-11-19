"""An intent that names no net of the module."""

ports([inp("a"), out("b"), ground("vss")])
resistor("R1", "poly_high", a = "a", b = "b", body = "vss", l = 2000)
intents([parasitic_symmetry(nets = ["a", "c"], exclude_capacitances = [("b", "vdd")])])
