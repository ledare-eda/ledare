"""A gap between rows that aren't neighbours, at its word."""

place_rows(
    [
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ],
    gaps = [least_gap("loads", "tail", 100)],
)
