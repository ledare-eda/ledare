# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A resistive voltage divider: two chains of identical unit resistors of
poly_high in series, `top_units` from vin to out and `bottom_units` from out
to vss, so that the ratio, bottom / (top + bottom), depends on neither the
sheet resistance nor the resistors' end effects. Their bodies are on vss."""

ports([inp("vin"), out("out"), ground("vss")])

symbol(box(
    left = [port("vin")],
    right = [port("out")],
    bottom = [port("vss")],
    size = (6, 4),
    label = "DIV",
))

# The chain's nets, from vin to vss: each joins two units, or a unit and a
# port, and carries the divider's current.
chain = (
    ["vin"] +
    ["top%d" % i for i in range(1, p().top_units)] +
    ["out"] +
    ["bottom%d" % i for i in range(1, p().bottom_units)] +
    ["vss"]
)
units = ["R%d" % k for k in range(len(chain) - 1)]
for k, name in enumerate(units):
    resistor(name, "poly_high", a = net(chain[k]), b = net(chain[k + 1]), body = net("vss"), l = p().unit_length)

intents([
    # Moderate: the units set the ratio, which the spec holds within 0.1 %.
    moderate_match([part(name) for name in units]),
])
