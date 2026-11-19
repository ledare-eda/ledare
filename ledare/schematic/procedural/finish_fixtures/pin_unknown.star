"""A resistor with pins that resistors lack, which the host refuses."""

ports([inout("a"), inout("b"), ground("vss")])

resistor("R1", "poly_high", a = "a", b = "b", body = "vss", d = "b", c = "a", l = 4000)
