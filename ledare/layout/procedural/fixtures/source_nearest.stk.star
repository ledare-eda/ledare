"""A terminal's source that the rows lack, naming the nearest."""

place_rows([
    rail("top", "vdd"),
    row("loads", "M3 M4", sd = "down"),
    row("pair", "M1 M2", sd = "up"),
    row("tail", "M0", sd = "up"),
    rail("ground", "vss"),
])

terminal("t", source = "ground.rial")
