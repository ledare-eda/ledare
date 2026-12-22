# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Three binary-weighted sinks steered between two current outputs: outp
sinks code times Iref, outn (8-code) times Iref.

M4, the source after the bits', is an electrical dummy LSB, permanently
steered to outn through MD, distinct from the layout's nonconducting end
dummies. Together the outputs always draw eight LSBs; M0 takes another one
as reference.

`bits` draws another count of bits, the outputs 2^bits LSBs together: the
block is three bits, and another count is for Ledare's specimen of a
script's array of subcells. The bits that a count keeps keep their names,
M1 to M3 and their switches; a further bit takes the next source's name
and letter, M4 and e for the fourth; and the dummy LSB is always the source
after the bits', M<bits+1>, on xd, with MD."""

# Each bit's letter names its controls, their complements and its source's
# drain, a, an and xa for the LSB; d is left out, as the dummy LSB's drain
# is xd.
controls = ["a", "b", "c", "e", "f", "g", "h", "i"][:p().bits]

if p().reference_units <= 0:
    fail("reference_units must be positive")
if value_in(p().reference_current, "A") <= 0:
    fail("reference_current must be positive")

ports([
    bias("ibias"),
    supply("vdd"),
    ground("vss"),
    out("outp"),
    out("outn"),
    port_group(
        "controls",
        [inp(name) for bit in controls for name in (bit, bit + "n")],
    ),
])

symbol(trapezoid(
    left = [port(name) for bit in controls for name in (bit, bit + "n")],
    right = [port("outp"), port("outn")],
    top = [port("vdd")],
    bottom = [port("ibias"), port("vss")],
    # The left side's pins two steps apart, with two steps beyond each end.
    size = (12, 4 * len(controls) + 2),
    label = "IDAC",
))

# The sources, each its weight in units, with its drain: M0 the reference's
# diode, M1 to M3 the bits' and M4 the dummy LSB's, at three bits.
sources = (
    [("M0", 1, "ibias")] +
    [("M%d" % (bit + 1), 1 << bit, "x" + letter) for bit, letter in enumerate(controls)] +
    [("M%d" % (len(controls) + 1), 1, "xd")]
)
for name, weight, drain in sources:
    nmos(
        name,
        "core",
        d = net(drain),
        g = net("ibias"),
        s = net("vss"),
        b = net("vss"),
        size = p().unit,
        copies = p().reference_units * weight,
    )

# Each bit's pair of switches steers its source's current to outp or outn.
for bit, letter in enumerate(controls):
    for side, gate in (("p", letter), ("n", letter + "n")):
        nmos(
            "M" + letter.upper() + side,
            "core",
            d = net("out" + side),
            g = net(gate),
            s = net("x" + letter),
            b = net("vss"),
            size = p().steering,
            copies = 1 << bit,
        )
nmos("MD", "core", d = net("outn"), g = net("vdd"), s = net("xd"), b = net("vss"), size = p().steering)

intents([
    # Ratios between source currents set the DAC's linearity.
    precise_match([part(name) for name, _, _ in sources]),
    # Switch mismatch affects only the small drop above their sources.
    minimal_match(
        [part("M" + letter.upper() + side) for letter in controls for side in ("p", "n")] +
        [part("MD")],
    ),
])
