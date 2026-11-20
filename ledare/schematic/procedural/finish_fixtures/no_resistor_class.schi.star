"""A resistor of a class that neither PDK has, its call over several lines."""

ports([inout("a"), inout("b"), ground("vss")])

resistor(
    "R1",
    "poly_hi",
    a = "a",
    b = "b",
    body = "vss",
    l = 4000,
)
