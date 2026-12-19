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
plates = [port.name for port in array.port_group("bottom_plates")]

ports([
    inp("topp", edge = "bottom"),
    inp("topn", edge = "bottom"),
    port_group("positive", [inp(b + "p", edge = "bottom") for b in plates]),
    port_group("negative", [inp(b + "n", edge = "bottom") for b in plates]),
    clock("clk", edge = "top", complement = "clkb"),
    clock("clkb", edge = "top", complement = "clk"),
    out("outp", edge = "top"),
    out("outn", edge = "top"),
    supply("vdd"),
    ground("vss"),
])

left_pins = (
    ["topp", "topn", None] +
    [b + "p" for b in plates] +
    [None] +
    [b + "n" for b in plates] +
    [None, "clk", "clkb"]
)
symbol(trapezoid(
    left = left_pins,
    right = ["outp", "outn"],
    top = ["vdd"],
    bottom = ["vss"],
    size = (max(12, 2 * (len(left_pins) // 2 + 3)), 2 * len(left_pins) + 2),
    label = "DAC+CMP",
))

for name, side in [("XP", "p"), ("XN", "n")]:
    instance(
        name,
        array,
        top = "top" + side,
        vss = "vss",
        **{b: b + side for b in plates}
    )
instance(
    "XC",
    child("comparator"),
    inp = "topp",
    inn = "topn",
    clk = "clk",
    clkb = "clkb",
    outp = "outp",
    outn = "outn",
    vdd = "vdd",
    vss = "vss",
)

intents([
    # The arrays are mirror images, the comparator on the axis.
    symmetric("XP", "XN"),
    # The arrays' parasitics are to match, but for the outputs' to the
    # supplies, which the comparator's own schematic lets differ (its
    # README, "Electrical contract and crossing choice").
    parasitic_symmetry(exclude_capacitances = [("outp", "vdd"), ("outp", "vss")]),
])
