"""A keyword of `intent.aging_critical`, which takes none."""

ports([inp("a"), out("b"), ground("vss")])
nmos("M1", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
intent.aging_critical("M1", stress = "hci")
