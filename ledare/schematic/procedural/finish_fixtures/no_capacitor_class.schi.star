"""A capacitor of a class that neither PDK has."""

ports([inout("a"), inout("b")])

capacitor("C1", "mimm", a = "a", b = "b", w = 6000, l = 6000)
