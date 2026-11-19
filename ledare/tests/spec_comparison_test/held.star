"""A fixture of Ledare's, the spec comparison's: one resistor of poly_high
from its input to ground, its body on ground, which a source at its input
holds."""

ports([inp("a"), ground("vss")])

resistor("R0", "poly_high", a = "a", b = "vss", body = "vss", l = p().length)
