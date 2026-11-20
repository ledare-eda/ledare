"""`ports` called a second time."""

ports([inp("a"), out("b")])
resistor("R1", "poly_high", a = "a", b = "b", body = "b", l = 2000)
ports([inp("c")])
