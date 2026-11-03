# GF180MCU block-layout findings

All 29 present GF180MCU block GDS files were checked with
`//ic/drc:check` after building the layout targets. Every own rule
reported zero on every layout. Three GDS files were already present
in `bazel-bin` while their targets remain gated by a missing spec or
simulation result. The other 26 GDS targets built in this run.

| Layout | Own findings |
|---|---:|
| buffer | 0 |
| cdac | 0 |
| current_dac | 0 |
| current_mirror | 0 |
| current_mirror_length0p9 | 0 |
| current_mirror_length1p1 | 0 |
| current_mirror_ratio1 | 0 |
| current_mirror_width3p6 | 0 |
| current_mirror_width4p4 | 0 |
| dac_comparator | 0 |
| double_tail_authored | 0 |
| double_tail | 0 |
| folded_cascode | 0 |
| inverter | 0 |
| inverter_x3 | 0 |
| miller_ota | 0 |
| mirror_bank | 0 |
| ota_fast | 0 |
| ota | 0 |
| ota_low_offset | 0 |
| power_switch | 0 |
| preamp | 0 |
| rc_lowpass | 0 |
| strongarm_four_tracks | 0 |
| strongarm | 0 |
| voltage_divider_authored | 0 |
| voltage_divider | 0 |
| voltage_divider_units2_2_authored | 0 |
| voltage_divider_units2_2 | 0 |
