"""A port's name stated twice, which fails at the second port's call."""

ports([
    out("top"),
    inp("b0"),
    inp("top"),
])
