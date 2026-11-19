"""A field named as a keyword of Starlark's, `load`, which getattr reads."""

ports([inp("a"), out("b"), ground("vss")])
resistor("R1", "poly_high", a = "a", b = "b", body = "vss", l = 1000, multiplier = getattr(p(), "load"))
