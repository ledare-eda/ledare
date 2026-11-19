"""An intent that names no part of the module."""

ports([inp("a"), out("b"), ground("vss")])
nmos("MP", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
nmos("MN", "core", d = "b", g = "a", s = "vss", b = "vss", w = 1000, l = 180)
intents([
    symmetric("MP", "XQ"),
    aging_critical("M3"),
])
