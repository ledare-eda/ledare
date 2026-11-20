"""A row's contacts of a net that it has none of."""

place_rows([
    rail("top", "vdd"),
    row("loads", "M3 M4", sd = "down"),
    row("pair", "M1 M2", sd = "up"),
    row("tail", "M0", sd = "up"),
    rail("ground", "vss"),
])

contacts("tail", "outp")
