"""The schematic's pair of outp, which `fail` shows."""

outputs = matched_nets("outp")
fail("%s and %s, capacitance %s, resistance %s" % (
    outputs.a,
    outputs.b,
    outputs.capacitance,
    outputs.resistance,
))
