<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# SKY130 block measurement

All 28 sky130A layout targets were built, then each GDS in bazel-bin was checked
with `//third_party/drc:check` and the whole four-deck configuration. The
measured base is 29c9802b. Counts below are markers, not unique electrical
defects.

Columns abbreviate licon.2c, npc.5, poly.9 and capm.10. Every layout reports
zero for each of the other nine own rules: licon.9, capm.6, m1.3a, m2.3a, m3.3c,
m4.5a, n/psd.7, n/psd.8 and rpm.6.

| Layout | L2c | N5 | P9 | C10 |
| -- | -: | -: | -: | -: |
| buffer | 0 | 0 | 0 | 0 |
| inverter_x3 | 0 | 0 | 0 | 0 |
| cdac | 0 | 0 | 0 | 0 |
| current_dac | 0 | 0 | 0 | 0 |
| current_mirror_length0p9 | 0 | 0 | 0 | 0 |
| current_mirror_length1p1 | 0 | 0 | 0 | 0 |
| current_mirror_ratio1 | 0 | 0 | 0 | 0 |
| current_mirror | 0 | 0 | 0 | 0 |
| current_mirror_width3p6 | 0 | 0 | 0 | 0 |
| current_mirror_width4p4 | 0 | 0 | 0 | 0 |
| dac_comparator | 0 | 0 | 0 | 0 |
| double_tail_authored | 0 | 0 | 0 | 0 |
| double_tail | 0 | 0 | 0 | 0 |
| inverter | 0 | 0 | 0 | 0 |
| miller_ota | 4 | 2 | 2 | 0 |
| mirror_bank | 0 | 0 | 0 | 0 |
| ota_fast | 0 | 0 | 0 | 0 |
| ota_low_offset | 0 | 0 | 0 | 0 |
| ota | 0 | 0 | 0 | 0 |
| power_switch | 0 | 0 | 0 | 0 |
| rc_lowpass | 0 | 0 | 0 | 0 |
| resistor_preamp | 10 | 5 | 5 | 0 |
| strongarm_four_tracks | 0 | 0 | 0 | 0 |
| strongarm | 0 | 0 | 0 | 0 |
| voltage_divider_authored | 4 | 2 | 2 | 0 |
| voltage_divider | 4 | 2 | 2 | 0 |
| voltage_divider_units2_2_authored | 6 | 3 | 3 | 0 |
| voltage_divider_units2_2 | 6 | 3 | 3 | 0 |

Every L2c/N5/P9 nonzero comes from parallel resistor strips 0.210 um apart:
their long contact edges are 0.370 um apart against 0.510 um; merged NPC extends
beyond 0.095 um from each strip, leaving a 0.020 um excess band; the poly strips
need 0.480 um by the manual's words. These are the pending strip-spacing fix,
with one or two contact pairs and one NPC band per gap; all are real under the
stated readings.

For miller_ota the first L2c marker is between x = 22.125 and 22.495 um, y =
0.730 to 2.730 um. The excess NPC band is x = 22.300 to 22.320 um, y = 0.555 to
9.205 um. The first poly gap is x = 22.205 to 22.415 um. For resistor_preamp a
contact pair is x = -0.185 to 0.185 um, y = 43.395 to 45.395 um; its first NPC
band is x = -1.130 to -1.110 um, y = 43.220 to 52.950 um. Its poly gap is x =
-0.105 to 0.105 um. The voltage_divider layouts have the same strip construction
and gaps, including both authored and ordinary layouts and the units2_2 variant.
For example an authored contact pair is x = 0.270 to 0.640 um, y = -2.000 to 0
um, with NPC excess x = 0.445 to 0.465 um.

On fb1238c0, rc_lowpass had one C10 marker on the met1 edge from (4.375, -2.575)
to (24.375, -2.575) um through the capacitor's plate. The routing fix in base
29c9802b removes it; C10 is now zero everywhere. No other own rule has a nonzero
count.
