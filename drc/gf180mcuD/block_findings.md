<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# GF180MCU block-layout findings

The separate guideline deck was run on 30 supplied GF block GDS files. These
markers are advice; they do not decide a user's sign-off. The package's rule-gap
deck still reports zero on every layout. The pinned PDK rule deck was run
unchanged. A blank guideline cell means zero.

| Guideline output | Markers across blocks |
| -- | -: |
| CO.6iii | 6386 |
| DF.1b | 0 |
| DFM.11 | 0 |
| DFM.2_Metal1 | 0 |
| DFM.2_Metal2 | 0 |
| DFM.2_Metal3 | 0 |
| DFM.2_Metal4 | 0 |
| DFM.2_Metal5 | 0 |
| DMF.1_Metal1 | 0 |
| DMF.1_Metal2 | 0 |
| DMF.1_Metal3 | 0 |
| DMF.1_Metal4 | 0 |
| DMF.1_Metal5 | 0 |
| DMF.3_Contact_COMP | 0 |
| DMF.3_Contact_Poly2 | 0 |
| DMF.3_Via1 | 2 |
| DMF.3_Via2 | 0 |
| DMF.3_Via3 | 0 |
| DMF.3_Via4 | 0 |
| DMF.5_Contact_Poly2 | 18 |
| DMF.5_Via1_Metal1 | 178 |
| DMF.5_Via1_Metal2 | 79 |
| DMF.5_Via2_Metal2 | 233 |
| DMF.5_Via2_Metal3 | 169 |
| DMF.5_Via3_Metal3 | 2 |
| DMF.5_Via3_Metal4 | 24 |
| DMF.5_Via4_Metal4 | 15 |
| DMF.5_Via4_Metal5 | 120 |
| G_HVNESD.3 | 0 |
| G_HVPESD.3 | 0 |
| LPW.Note1 | 0 |
| LVESD.3(a) | 0 |
| PL.3b_LV | 0 |
| PL.3b_MV | 0 |
| SH.1_COMP | 0 |
| SH.1_Metal1 | 0 |
| SH.1_Metal2 | 0 |
| SH.1_Metal3 | 0 |
| SH.1_Metal4 | 0 |
| SH.1_Metal5 | 0 |
| SH.1_Poly2 | 0 |
| SH.2_COMP | 0 |
| SH.2_Metal1 | 0 |
| SH.2_Metal2 | 0 |
| SH.2_Metal3 | 0 |
| SH.2_Metal4 | 0 |
| SH.2_Metal5 | 0 |
| SH.2_Poly2 | 0 |
| SH.3 | 0 |
| SH.4 | 0 |
| SH.5 | 0 |
| SH.6 | 0 |
| SH.7 | 0 |
| SH.8 | 0 |
| SH.9 | 0 |
| V1.3iii | 645 |
| V1.4iii | 360 |
| V2.3iii | 1001 |
| V2.4iii | 1038 |
| V3.3iii | 247 |
| V3.4iii | 167 |
| V4.3iii | 313 |
| V4.4iii | 2491 |

| Layout | Guideline markers by output | PDK rule markers | Own rule markers |
| -- | -- | -: | -: |
| buck_stage | CO.6iii: 4346, V1.3iii: 301, V1.4iii: 40, V2.3iii: 126, V2.4iii: 86, V3.3iii: 80 | 0 | 0 |
| buffer | CO.6iii: 74, DMF.5_Via1_Metal1: 5, DMF.5_Via2_Metal3: 3, DMF.5_Via3_Metal4: 6, V1.3iii: 18, V1.4iii: 18, V2.3iii: 18, V2.4iii: 18, V3.3iii: 16, V3.4iii: 16 | 0 | 0 |
| inverter_x3 | CO.6iii: 52, DMF.5_Via1_Metal1: 3, DMF.5_Via2_Metal3: 2, V1.3iii: 9, V1.4iii: 9, V2.3iii: 9, V2.4iii: 9 | 0 | 0 |
| cdac | CO.6iii: 2, DMF.5_Via2_Metal3: 1, DMF.5_Via3_Metal3: 1, DMF.5_Via3_Metal4: 10, DMF.5_Via4_Metal4: 10, DMF.5_Via4_Metal5: 40, V1.3iii: 2, V1.4iii: 2, V2.3iii: 2, V2.4iii: 2, V3.3iii: 38, V3.4iii: 38, V4.3iii: 102, V4.4iii: 742 | 0 | 0 |
| current_dac | CO.6iii: 255, DMF.5_Via1_Metal1: 56, DMF.5_Via1_Metal2: 12, DMF.5_Via2_Metal2: 18, DMF.5_Via2_Metal3: 18, V1.3iii: 19, V1.4iii: 11, V2.3iii: 97, V2.4iii: 71 | 0 | 0 |
| current_mirror | DMF.5_Via1_Metal1: 4 | 0 | 0 |
| current_mirror_length0p9 | CO.6iii: 2, DMF.5_Via1_Metal1: 4 | 0 | 0 |
| current_mirror_length1p1 | DMF.5_Via1_Metal1: 4 | 0 | 0 |
| current_mirror_ratio1 | DMF.5_Via1_Metal1: 4 | 0 | 0 |
| current_mirror_width3p6 | DMF.5_Via1_Metal1: 4 | 0 | 0 |
| current_mirror_width4p4 | DMF.5_Via1_Metal1: 4 | 0 | 0 |
| dac_comparator | CO.6iii: 72, DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 4, DMF.5_Via2_Metal2: 20, DMF.5_Via2_Metal3: 16, DMF.5_Via4_Metal5: 80, V1.3iii: 21, V1.4iii: 21, V2.3iii: 48, V2.4iii: 54, V3.3iii: 76, V3.4iii: 76, V4.3iii: 204, V4.4iii: 1484 | 0 | 0 |
| double_tail_authored | CO.6iii: 50, DMF.5_Via1_Metal1: 8, DMF.5_Via1_Metal2: 2, DMF.5_Via2_Metal2: 12, DMF.5_Via2_Metal3: 8, DMF.5_Via3_Metal4: 2, V1.3iii: 24, V1.4iii: 26, V2.3iii: 44, V2.4iii: 44, V3.3iii: 12, V3.4iii: 12 | 0 | 0 |
| double_tail | CO.6iii: 52, DMF.5_Via1_Metal1: 6, DMF.5_Via1_Metal2: 8, DMF.5_Via2_Metal2: 20, DMF.5_Via2_Metal3: 12, DMF.5_Via3_Metal4: 2, V1.3iii: 24, V1.4iii: 26, V2.3iii: 42, V2.4iii: 44, V3.3iii: 12, V3.4iii: 12 | 0 | 0 |
| folded_cascode | CO.6iii: 102, DMF.5_Via1_Metal1: 14, DMF.5_Via1_Metal2: 24, DMF.5_Via2_Metal2: 42, DMF.5_Via2_Metal3: 22, V1.3iii: 44, V1.4iii: 50, V2.3iii: 232, V2.4iii: 238 | 0 | 0 |
| inverter | CO.6iii: 22, DMF.5_Via1_Metal1: 2, DMF.5_Via2_Metal3: 1, V1.3iii: 9, V1.4iii: 9, V2.3iii: 9, V2.4iii: 9 | 0 | 0 |
| miller_ota | CO.6iii: 208, DMF.5_Contact_Poly2: 2, DMF.5_Via2_Metal2: 6, DMF.5_Via2_Metal3: 11, DMF.5_Via4_Metal4: 1, V1.3iii: 39, V1.4iii: 50, V2.3iii: 75, V2.4iii: 113, V3.3iii: 3, V3.4iii: 3, V4.3iii: 3, V4.4iii: 126 | 0 | 0 |
| mirror_bank | CO.6iii: 256, DMF.5_Via1_Metal1: 28, DMF.5_Via1_Metal2: 4, DMF.5_Via2_Metal2: 18, DMF.5_Via2_Metal3: 26, V1.3iii: 4, V1.4iii: 8, V2.3iii: 76, V2.4iii: 76 | 0 | 0 |
| ota_fast | V2.3iii: 1, V2.4iii: 6 | 0 | 0 |
| ota | DMF.5_Via1_Metal1: 14, V2.3iii: 2, V2.4iii: 8 | 0 | 0 |
| ota_low_offset | CO.6iii: 12, DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 10, DMF.5_Via2_Metal2: 20, DMF.5_Via2_Metal3: 8, V1.3iii: 34, V1.4iii: 38, V2.3iii: 49, V2.4iii: 64 | 0 | 0 |
| power_switch | CO.6iii: 691, DMF.5_Via1_Metal2: 1, DMF.5_Via2_Metal2: 1, DMF.5_Via2_Metal3: 1, DMF.5_Via3_Metal3: 1, V1.3iii: 63, V1.4iii: 18, V2.3iii: 32, V2.4iii: 30, V3.3iii: 6, V3.4iii: 6 | 0 | 0 |
| preamp | DMF.3_Via1: 2, DMF.5_Contact_Poly2: 16, DMF.5_Via2_Metal2: 24, DMF.5_Via2_Metal3: 10, V2.3iii: 43, V2.4iii: 48 | 0 | 0 |
| rc_lowpass | CO.6iii: 8, DMF.5_Via1_Metal1: 2, DMF.5_Via1_Metal2: 2, DMF.5_Via2_Metal2: 2, DMF.5_Via3_Metal4: 4, DMF.5_Via4_Metal4: 4, V1.3iii: 6, V1.4iii: 6, V2.3iii: 6, V2.4iii: 6, V3.3iii: 4, V3.4iii: 4, V4.3iii: 4, V4.4iii: 139 | 0 | 0 |
| strongarm_four_tracks | CO.6iii: 68, DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 4, DMF.5_Via2_Metal2: 26, DMF.5_Via2_Metal3: 14, V1.3iii: 13, V1.4iii: 13, V2.3iii: 44, V2.4iii: 50 | 0 | 0 |
| strongarm | CO.6iii: 68, DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 4, DMF.5_Via2_Metal2: 20, DMF.5_Via2_Metal3: 14, V1.3iii: 13, V1.4iii: 13, V2.3iii: 40, V2.4iii: 46 | 0 | 0 |
| voltage_divider_authored | CO.6iii: 10, DMF.5_Via1_Metal2: 2 | 0 | 0 |
| voltage_divider | CO.6iii: 10, DMF.5_Via2_Metal2: 2, DMF.5_Via2_Metal3: 1, V1.3iii: 1, V1.4iii: 1, V2.3iii: 3, V2.4iii: 8 | 0 | 0 |
| voltage_divider_units2_2_authored | CO.6iii: 13, DMF.5_Via1_Metal2: 2 | 0 | 0 |
| voltage_divider_units2_2 | CO.6iii: 13, DMF.5_Via2_Metal2: 2, DMF.5_Via2_Metal3: 1, V1.3iii: 1, V1.4iii: 1, V2.3iii: 3, V2.4iii: 8 | 0 | 0 |
