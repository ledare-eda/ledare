# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The binary-weighted capacitor array of a SAR ADC's charge-redistribution
DAC: bit k is 2^k unit MIM capacitors, one capacitor of multiplier 2^k, and
a dummy LSB of one unit ends the array, so that it is 2^bits units and bit
k's weight is 2^k / 2^bits. The top plates (`a`) are all on `top`, the
comparator's side; the bottom plates (`b`) are the ports b0, b1, ... and
bd, which a SAR's switches drive. The number of bits sets the ports, so the
schematic is a script."""

bits = ["%d" % k for k in range(p().bits)]
unit = dict(w = p().unit_width, l = p().unit_length)

# The bottom plates' ports, LSB first, then the dummy's, grouped as
# `bottom_plates`: the DAC comparator forwards them from that group in this
# order, the array's bench checks its plate sources against it with
# `sources_for`, and the array's layout checks its collected bottom-plate nets
# against it. No pin is on vss, the substrate under the array, which the
# plates' and wires' parasitic capacitance is to: MIM capacitors have no
# substrate terminal, and the layout ties the substrate to vss with a tap.
ports([
    out("top"),
    port_group(
        "bottom_plates",
        [inp("b" + bit) for bit in bits] + [inp("bd")],
    ),
    ground("vss", no_connect = True),
])

left_pins = [port("b" + bit) for bit in bits] + [port("bd")]
symbol(trapezoid(
    left = left_pins,
    right = [port("top")],
    bottom = [port("vss")],
    size = (max(10, 2 * ((len(left_pins) + 1) // 2) + 4), 2 * len(left_pins) + 2),
    label = "CDAC",
))

for k, bit in enumerate(bits):
    capacitor("C" + bit, "mim", a = net("top"), b = net("b" + bit), multiplier = 1 << k, **unit)
capacitor("CD", "mim", a = net("top"), b = net("bd"), **unit)

intents([
    # Precise: the units' ratios set the DAC's linearity, and the layout
    # places them as a common centroid.
    precise_match([part("C" + bit) for bit in bits] + [part("CD")]),
])
