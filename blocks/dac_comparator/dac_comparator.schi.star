# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The capacitor DAC of a SAR ADC and the comparator that stands on it.

The DAC is fully differential: two capacitor arrays (blocks/cdac), XP and
XN, whose top plates, `topp` and `topn`, are the StrongARM comparator's
inputs (blocks/strongarm), XC. A SAR's switches drive the arrays' bottom
plates, `b0p` ... `bdp` and `b0n` ... `bdn`, from below, and its logic
takes the comparator's outputs and drives its clocks, clk and its
complement clkb, from above (blocks/cdac/requirements/sar_adc.bzl). The
two halves are mirror images, the comparator on their axis, so the
schematic declares the arrays a symmetric pair, and the comparator maps its
own inputs and outputs by its own symmetry. The arrays' bottom plates are
the array's ports, so its ports follow from them.

The layout, which composes the blocks, is dac_comparator.stk, its stick
diagram."""

array = child("dac")

# The bottom plates, in the array's declared `bottom_plates` port group order
# (blocks/cdac/cdac.schi.star).
plates = [member.name for member in array.port_group("bottom_plates")]

ports([
    inp("topp"),
    inp("topn"),
    port_group("positive", [inp(b + "p") for b in plates]),
    port_group("negative", [inp(b + "n") for b in plates]),
    clock("clk", complement = port("clkb")),
    clock("clkb", complement = port("clk")),
    out("outp"),
    out("outn"),
    supply("vdd"),
    ground("vss"),
])

left_pins = (
    [port("topp"), port("topn"), None] +
    [port(b + "p") for b in plates] +
    [None] +
    [port(b + "n") for b in plates] +
    [None, port("clk"), port("clkb")]
)
symbol(trapezoid(
    left = left_pins,
    right = [port("outp"), port("outn")],
    top = [port("vdd")],
    bottom = [port("vss")],
    size = (max(12, 2 * (len(left_pins) // 2 + 3)), 2 * len(left_pins) + 2),
    label = "DAC+CMP",
))

for name, side in [("XP", "p"), ("XN", "n")]:
    instance(
        name,
        array,
        top = net("top" + side),
        vss = net("vss"),
        **{b: net(b + side) for b in plates}
    )
instance(
    "XC",
    child("comparator"),
    inp = net("topp"),
    inn = net("topn"),
    clk = net("clk"),
    clkb = net("clkb"),
    outp = net("outp"),
    outn = net("outn"),
    vdd = net("vdd"),
    vss = net("vss"),
)

intents([
    # The arrays are mirror images, the comparator on the axis.
    symmetric(part("XP"), part("XN")),
    # The arrays' parasitics are to match, but for the outputs' to the
    # supplies, which the comparator's own schematic lets differ (its
    # README, "Electrical contract and crossing choice").
    parasitic_symmetry(exclude_capacitances = [(net("outp"), net("vdd")), (net("outp"), net("vss"))]),
])
