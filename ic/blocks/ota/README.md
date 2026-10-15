# Five-transistor OTA

A single-stage operational transconductance amplifier: an NMOS
differential pair (M1, M2) with a PMOS current-mirror load (M3, M4), which
turns the pair's differential current into a single-ended output, and an
NMOS tail (M5) that mirrors the bias current fed into `ibias` through the
diode-connected M6, `tail_ratio` times. `out` rises when `inp` rises above
`inn`.

* `ota.py`: the schematic. The load's diode is on one side, so the OTA
  isn't symmetric, but the input pair and the load are matched pairs,
  which the layout mirrors to match them.
* `ota_bench.py`: the OTA as a unity-gain follower, closed at DC through a
  large inductor and open for AC through a large capacitor: its offset and
  supply current (operating point) and its open-loop gain, unity-gain
  frequency and phase margin (AC) in one simulation; and the open-loop DC
  transfer curve, for the output range over which it still amplifies.
* `ota_layout.py`: the layout (see below).
* `ota_spec.py`: with the bias current of the parameters (10 µA), a
  1 pF load and the inputs at half the supply, over corners and
  temperatures (-40, 27 and 125 °C): DC gain, unity-gain frequency, phase
  margin, supply current, the offset without mismatch, and the output
  range where the gain is at least half its peak; and the 3-sigma offset
  from mismatch over 50 Monte Carlo samples at the nominal condition.

Both PDKs use the same sizes; the parameter files say why. The offset
without mismatch is the follower's error from the OTA's finite gain and
the difference between the mirror's diode voltage and the output: up to
3.3 mV on sky130A and 1.7 mV on gf180mcuD.

## Layout

```text
tap vdd
M3 | M4
M1 | M2
M5 M6 | M6 M5
tap vss
```

The input pair and the load are drawn in mirror image about the axis, so
that their two sides have the same wiring, and the tail and the bias
transistor are centred on the axis below them, the bias transistor's
halves sharing their drain on it. The load's gates are `x` on both sides,
but its drains are `x` and `out`, so `x` and `out` have no single mirror
image: the load's transistors are still mirror images, but the rows route
`x` and `out` as they come, and list them as "not mirrored" in their plan
(`Layout.describe()`). The picture maps them only to each other (and `x`
to itself), so they are twins, whose columns and tracks the rows place as
mirror images: `x`'s column runs over the whole height of the cell, as
`out`'s pin does, so that the inputs' columns have the same beside them on
both sides. On gf180mcuD, they are at -8.12 and 8.12 µm, beside the
inputs' at -7.56 and 7.56 µm. The layout is 28.0 × 11.9 µm on sky130A and
31.5 × 13.7 µm on gf180mcuD, and passes DRC and LVS on both.

The schematic's matched pairs give the nets mirror images where they can:
`inp` and `inn` are each other's, and the tail, the bias and the supplies
their own; but `x`, which they map to both `x` and `out`, has none, and
neither has `out`. The symmetry test (`:ota_<pdk>_symmetry`) compares 70
of their parasitics: the inputs' capacitances to the tail, the bias and the
supplies, and the resistances from the gates to the pins, from the pair's
sources to the tail transistor's drain, and between the sources of the
pair's and the load's fingers. They all match, within 0.004 of the
tolerance (`inn`'s and `inp`'s capacitances to vdd on gf180mcuD, 0.1308 fF
each, are the closest to it). When the rows placed `out`'s column where its
terminals are, beside `inn`'s, and `x`'s at -3.08 µm (on gf180mcuD), `inn`
had less capacitance than `inp` to vss (3.23 against 3.47 fF on gf180mcuD,
3.54 against 3.81 fF on sky130A) and to vdd (0.13 against 0.19 fF, 0.21
against 0.27 fF), five times the tolerance.

The layout adds little offset: without mismatch, the follower's offset of
the extracted netlist differs from the schematic's by 3.0 to 6.1 µV over
the corners on sky130A and by -9.9 to 0.1 µV on gf180mcuD, at 27 °C.
Post-layout, at tt and 27 °C, the unity-gain frequency falls by 1.59 %
(sky130A) and 0.98 % (gf180mcuD), and the phase margin by 0.75° and
0.64°.

Before and after layout, the worst case over each test's conditions:

| | sky130A | post-layout | gf180mcuD | post-layout | Limit |
|---|---|---|---|---|---|
| DC gain | 43.35 dB | 43.35 dB | 51.16 dB | 51.16 dB | 40 dB, 45 dB |
| Unity-gain frequency (1 pF) | 16.70 MHz | 16.46 MHz | 12.83 MHz | 12.71 MHz | 10 MHz |
| Phase margin | 76.9° | 76.2° | 80.3° | 79.7° | 60° |
| Supply current (target 30 µA) | 27.05 µA | 27.02 µA | 29.59 µA | 29.59 µA | ±20 % |
| Offset without mismatch | 3.31 mV | 3.32 mV | -1.70 mV | -1.70 mV | ±5 mV |
| Output range | 0.553 to 1.390 V | 0.553 to 1.389 V | 1.140 to 2.687 V | 1.140 to 2.686 V | 0.4 to 0.7 of the supply |
| 3-sigma offset (50 samples) | 6.84 mV | 4.66 mV | 5.40 mV | 4.21 mV | 10 mV |

The 3-sigma offsets differ after layout because extraction gives every
finger a device of its own, which draw other random values than the
schematic's devices; layout doesn't change the spread. With more
samples, they agree better: 6.33 and 5.65 mV over 200 samples on sky130A,
4.84 and 4.95 mV over 400 on gf180mcuD.

Extraction gives `x` its wiring resistance too, though Magic's resistance
extraction (`extresist`) doesn't count the fingers on it as driving it: it
reads a transistor's W/L as its width over twice its length and adds them
up in an integer, so fingers 2 µm wide and long count as 0. Ledare's Magic
starts the network of a net without a driver from the net itself (see
"Every net between devices gets a resistor network" in
[decisions.md](../../ledare/docs/decisions.md)).
