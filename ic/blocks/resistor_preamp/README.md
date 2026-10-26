# SKY130 resistor-load preamplifier

A differential NMOS input pair with physical high-resistance poly loads,
for the SKY130 StrongARM's inputs. Its ports match [preamp](../preamp):
`inp`, `inn`, `outp`, `outn`, `ibias`, `vdd`, and `vss`. Raising `inp`
above `inn` raises `outp` above `outn`. The resistor bodies join `vss`.

M1 and M2 steer M0's tail current into R1 and R2. Unlike diode-connected
PMOS loads, the resistors do not impose a PMOS threshold on the output
common mode. An external current source feeds `ibias` from `vdd`.

With `replica_bias`, M6 and M7 are copies of the input pair with
`1 / tail_ratio` as many fingers, preserving finger width and length.
Their drains join `ibias`, their gates join the inputs, and their sources
join the reference tail transistor M5's drain, `ref`. M5's gate joins
`ibias`; M0 has `tail_ratio` times M5's fingers. At equal inputs, the
replica brings M5's drain voltage towards M0's, reducing the error of a
plain mirror whose diode-connected reference has much more drain voltage
than the main tail. Channel-length modulation and different input-drain
voltages still cause error: the current-ratio check remains necessary.
The replica adds input gate area and a common-mode bias feedback loop.

Without `replica_bias`, M5 is diode-connected and M6/M7 are absent.
The parameter remains available to compare the two circuits in a sweep.
Replica sizing requires an integer number of fingers and a whole-nanometer
total width after division by `tail_ratio`.

The selected input devices are 64/0.15 µm with 16 fingers each. The
reference device is 4.8/0.3 µm with two fingers, the tail ratio is eight,
and the reference current is 50 µA. Each load has two parallel 0.35 µm-wide,
3.4 µm-long strips. Longer parallel strips reduce both body and contact
mismatch at similar effective resistance: the SKY130 model scales mismatch
with `mult`, while the netlister's `m` scales conductance. This improves
random offset; it does not reduce thermal noise at unchanged resistance.

A single 1.4 µm strip met the deterministic checks but failed the original
15 mV offset limit at 125 °C (15.81 mV worst three sigma before layout).
Widening the input devices improved mismatch while costing bandwidth.
Parallel load strips give matching margin without that extra input gate area.

## Specification

The behavioral limits are the existing preamp's SKY130 limits:

* 50 fF on each output, inputs at half the supply;
* at least 10 dB differential gain and 732.1 MHz bandwidth, for a 2 ns
  StrongARM clock;
* output common mode between 0.5 and 0.8 of the supply;
* supply current within 10% of `bias_current * (1 + tail_ratio)`;
* at most 1 mV systematic input offset;
* after a half-supply differential input changes to a 5 mV input of the
  opposite sign, at least 5 mV of output in the new direction after 1 ns,
  in both directions;
* random input offset at most 15 mV at three sigma and mean magnitude at
  most 3 mV, using 50 mismatch samples per corner and temperature;
* each modeled MOS gradient contributes at most 10% of the 15 mV offset
  budget, using [process.py](../process.py)'s gradient assumptions.

The deterministic electrical checks cover five MOS corners, three
temperatures (-40, 27, 125 °C), and three supplies (0.9, 1, 1.1 times
1.8 V). Mismatch covers the five corners and three temperatures at nominal
supply. The bias-node checks require `ibias`, `tail`, and, for replica
bias, `ref` to remain between ground and the supply, both at balanced DC
and throughout the recovery waveform: an ideal current source must not
conceal an impossible bias voltage.

The 500 µA current ceiling and 1000 µm² area ceiling are provisional block
exploration budgets. They are not allocations from an ADC power or area
budget. The cell must also fit the capacitor array's 37.575 µm-wide SKY130
column (its requirements' `max_width`, from
[sar_adc.bzl](../cdac/requirements/sar_adc.bzl)).

These conditions and limits are the block's requirements
(`ResistorPreampRequirements`), which the spec reads, with where each
comes from: the behavioral limits above are what the SAR ADC states about
the preamplifier and the comparator, `SAR_ADC`'s, which the preamplifier
takes on gf180mcuD, and the supply current and the area are in
`requirements/sky130A.textproto`. The bandwidth and the offset's limit
are derived. How the tests measure stays in the spec: the conditions, the
inputs at half the supply, the settling in half a clock period, the
supply current within 10 % of the bias's, the bias nodes between ground
and the supply, the 50 samples, and the gradients' tenth of the offset
budget.

## Verification

The selected parameters pass all 45 deterministic PVT conditions and all
15 mismatch conditions, before and after extraction. Each mismatch condition
has 50 samples. Worst values over those conditions are:

| Measure | Schematic | Extracted | Limit |
|---|---:|---:|---:|
| Differential gain | 13.76 dB | 13.73 dB | ≥ 10 dB |
| Bandwidth | 996.6 MHz | 797.9 MHz | ≥ 732.1 MHz |
| Output common mode / supply | 0.704–0.778 | 0.702–0.775 | 0.5–0.8 |
| Supply current | 475.54 µA | 470.08 µA | ≤ 500 µA; within 10% of 450 µA |
| Random offset, three sigma (its 95 % bound) | 11.56 mV (13.89) | 11.54 mV (13.87) | ≤ 15 mV |
| Absolute mean offset (its 95 % bound) | 0.040 mV (0.95) | 0.067 mV (0.96) | ≤ 3 mV |
| Output after the large-input step | 22.32 mV | 14.51 mV | ≥ 5 mV |

The extracted bandwidth and recovery minima occur at sf, 125 °C, and
0.9 supply. Systematic offset, DC and transient bias compliance, and MOS
gradients also pass. The cell is 12.29 × 47.73 µm (586.60 µm²).
DRC, LVS, and electrical symmetry pass; the matching shortfall and unsupported
resistor checks are recorded below. The layout golden covers the selected
cell. A parent-layout regression checks connections to the
complete output pins for both `FULL` and `TOP` reach.

The output-reach screen used sf/-40 °C/0.9 supply, fs/125 °C/1.1 supply,
and ss/125 °C/0.9 supply. At the same 3.4 µm load length, `TOP` improved
the minimum extracted bandwidth from 796 to 817 MHz and recovery from
14.8 to 16.0 mV compared with `FULL`. Those screen values are from before
the continuous-pin correction; the full results above are for the final
layout and its 45-condition set.

## Layout

The input pair uses a common-centroid quad with dummy fingers at its row
ends. Substrate taps surround each quad row. The optional replica and the
M5/M0 mirror occupy rows below it. With `tail_rows: 1`, M5 and M0 share a
row. With more, M5 has its own row and M0 is divided between `tail_rows`
rows, with taps between them. The chosen two tail rows keep the mirror
from setting the cell's width. The clear-column input group keeps bias
wiring outside the quad.
`Layout.rows` returns `DrawnRows`; the resistor placement uses its bounds,
output column positions, and ground columns. A parallel resistor array stands
above each output column, reflected on the right. Their bottom terminals
join the outputs on metal 3, their top terminals join the supply rail,
and their bodies join the rows' ground columns. Separate outer columns
bring `vdd` through the whole cell. No device coordinates or rows-engine
internals are duplicated in the block. The selected output columns reach
upwards from the input rows. Each output has one continuous, via-width pin
extended to the complete cell's top edge above the resistors; a parent-layout
regression connects both outputs there.

## Model coverage

The standard SKY130 MOS-corner decks use typical passive resistance.
Mismatch sampling includes the PDK's independent poly-resistor body and
contact mismatch, as well as MOS mismatch. It does not replace resistor
process corners. A sweep of load length measures sensitivity to changed
resistor geometry, including resistance and capacitance; it is not a
foundry resistor-corner sweep or a pure percentage-resistance perturbation.
The framework's spatial-gradient simulation covers MOS devices, not a
resistor sheet-resistance gradient. The matching checker likewise does not
yet evaluate resistor matched groups: R1/R2's declared moderate matching
is intent, not a passing resistor-matching report. Their layout is drawn
as reflected copies, and LVS checks their extracted device geometry.

The bench drives the inputs with ideal voltage sources. It does not
establish capacitor-DAC settling with the added input capacitance, or
kickback isolation when connected to a switching StrongARM. Those need a
combined ADC-front-end bench.

## Matching

M1/M2 declare precise matching; M5/M0 and the optional M6/M7 declare
minimal matching. The input quad meets the structural checks except
"no unrelated metal": 10.625% of each member's gates are below the other
member's input/output columns. These are the quad's own crossed nets;
keeping unrelated columns outside the input group removes the bias net
from this overlap but does not remove the quad's crossings. This measured
shortfall is recorded in `known_mismatches`. The electrical symmetry and
MOS-gradient checks remain enabled. R1/R2's separate declaration has the
model-coverage limitation described above.

## Reproducing comparisons

The checked-in parameter file is the selected replica circuit. The bias
sweep compares it with a plain mirror and with longer bias devices at the
same input sizes and load geometry. The load sweep holds bias fixed while
changing each of its two parallel strips' lengths to 3.2, 3.4, or 3.6 µm. Both run the
spec's deterministic electrical and area checks before and after layout,
and DRC, LVS, matching, and electrical symmetry:

```sh
bazel run //ic/blocks/resistor_preamp:resistor_preamp_sweep -- \
  ic/blocks/resistor_preamp/sweeps/bias.textproto
bazel run //ic/blocks/resistor_preamp:resistor_preamp_sweep -- \
  ic/blocks/resistor_preamp/sweeps/load.textproto
```

All three fixed-bias load variants pass the deterministic checks at all
45 PVT conditions, before and after layout, plus DRC, LVS, and electrical
symmetry. Each retains the documented input-quad matching shortfall.
The extracted results are:

| Length of each parallel strip | Minimum gain | Minimum bandwidth | Output common mode / supply | Maximum current | Minimum recovery output |
|---|---:|---:|---:|---:|---:|
| 3.2 µm | 13.46 dB | 831.7 MHz | 0.716–0.786 | 471.8 µA | 15.89 mV |
| 3.4 µm (selected) | 13.73 dB | 797.9 MHz | 0.702–0.775 | 470.1 µA | 14.51 mV |
| 3.6 µm | 13.98 dB | 765.6 MHz | 0.687–0.765 | 468.8 µA | 12.71 mV |

The selected length balances upper common-mode margin against bandwidth
and recovery. This is geometry sensitivity with typical passive-process
models, with the coverage limits above; it does not establish a foundry
resistor process range. The load sweep does not repeat random mismatch or
MOS gradients for the neighboring lengths.

Build `//ic/blocks/resistor_preamp:resistor_preamp_sky130A_render` to view
the selected layout. The ordinary block tests additionally run mismatch and
MOS gradients.
The block unit test checks replica geometry/current ratios and connections,
rejects fractional replica fingers, and finishes layouts with both bias
circuits, different resistor lengths and transistor sizes. The layout golden
covers the selected cell.

## Bias startup characterization

A separate exploratory transient held the reference current at zero for
2 ns, ramped it to 50 µA in 100 ps, and observed the circuit until 52 ns,
with inputs held at half the supply. At sf/-40 °C/0.9 supply,
fs/125 °C/1.1 supply, and ss/125 °C/0.9 supply, supply current settled
within 1% of its final value within 7.62 ns before layout and 10.2 ns after
layout, measured from the end of the ramp. The extracted `ibias` peak was
1.29 V; no sustained settling problem appeared over the remaining trace.
This characterizes the ideal reference source and these three conditions;
it does not specify an ADC power-up interval or model an external bias
generator. The intended use is continuously biased operation. Ordinary
recovery tests start from the operating point and independently check bias
compliance throughout large differential input steps.
