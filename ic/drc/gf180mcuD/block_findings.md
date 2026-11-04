# GF180MCU block-layout findings

The separate guideline deck was run on 29 supplied GF block GDS files. These markers are advice; they do not decide a user's sign-off. The package's rule-gap deck still reports zero on every layout. The pinned PDK rule deck was run unchanged. A blank guideline cell means zero.

| Guideline output | Markers across blocks |
|---|---:|
| CO.6iii | 1989 |
| DF.1b | 0 |
| DFM.11 | 0 |
| DFM.2_Metal1 | 0 |
| DFM.2_Metal2 | 26 |
| DFM.2_Metal3 | 38 |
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
| DMF.5_Contact_Poly2 | 68 |
| DMF.5_Via1_Metal1 | 781 |
| DMF.5_Via1_Metal2 | 485 |
| DMF.5_Via2_Metal2 | 465 |
| DMF.5_Via2_Metal3 | 468 |
| DMF.5_Via3_Metal3 | 9 |
| DMF.5_Via3_Metal4 | 63 |
| DMF.5_Via4_Metal4 | 227 |
| DMF.5_Via4_Metal5 | 172 |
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
| V1.3iii | 320 |
| V1.4iii | 296 |
| V2.3iii | 821 |
| V2.4iii | 896 |
| V3.3iii | 155 |
| V3.4iii | 155 |
| V4.3iii | 313 |
| V4.4iii | 2491 |

| Layout | Guideline markers by output | PDK rule markers | Own rule markers |
|---|---|---:|---:|
| buffer | CO.6iii: 74, DFM.2_Metal3: 4, DMF.5_Contact_Poly2: 4, DMF.5_Via1_Metal1: 9, DMF.5_Via1_Metal2: 7, DMF.5_Via2_Metal2: 8, DMF.5_Via2_Metal3: 9, DMF.5_Via3_Metal4: 16, V1.3iii: 18, V1.4iii: 18, V2.3iii: 18, V2.4iii: 18, V3.3iii: 16, V3.4iii: 16 | 0 | 0 |
| inverter_x3 | CO.6iii: 52, DFM.2_Metal3: 2, DMF.5_Contact_Poly2: 2, DMF.5_Via1_Metal1: 5, DMF.5_Via1_Metal2: 3, DMF.5_Via2_Metal2: 4, DMF.5_Via2_Metal3: 5, V1.3iii: 9, V1.4iii: 9, V2.3iii: 9, V2.4iii: 9 | 0 | 0 |
| cdac | CO.6iii: 2, DMF.5_Via1_Metal1: 2, DMF.5_Via1_Metal2: 2, DMF.5_Via2_Metal2: 2, DMF.5_Via2_Metal3: 1, DMF.5_Via3_Metal3: 1, DMF.5_Via3_Metal4: 10, DMF.5_Via4_Metal4: 74, DMF.5_Via4_Metal5: 55, V1.3iii: 2, V1.4iii: 2, V2.3iii: 2, V2.4iii: 2, V3.3iii: 38, V3.4iii: 38, V4.3iii: 102, V4.4iii: 742 | 0 | 0 |
| current_dac | CO.6iii: 266, DFM.2_Metal2: 12, DMF.5_Via1_Metal1: 119, DMF.5_Via1_Metal2: 64, DMF.5_Via2_Metal2: 80, DMF.5_Via2_Metal3: 57, V1.3iii: 19, V1.4iii: 11, V2.3iii: 97, V2.4iii: 71 | 0 | 0 |
| current_mirror | DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 2 | 0 | 0 |
| current_mirror_length0p9 | CO.6iii: 2, DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 2 | 0 | 0 |
| current_mirror_length1p1 | DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 2 | 0 | 0 |
| current_mirror_ratio1 | DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 2 | 0 | 0 |
| current_mirror_width3p6 | DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 2 | 0 | 0 |
| current_mirror_width4p4 | DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 2 | 0 | 0 |
| dac_comparator | CO.6iii: 72, DFM.2_Metal3: 4, DMF.5_Contact_Poly2: 8, DMF.5_Via1_Metal1: 31, DMF.5_Via1_Metal2: 30, DMF.5_Via2_Metal2: 38, DMF.5_Via2_Metal3: 27, DMF.5_Via3_Metal4: 20, DMF.5_Via4_Metal4: 148, DMF.5_Via4_Metal5: 110, V1.3iii: 21, V1.4iii: 21, V2.3iii: 40, V2.4iii: 46, V3.3iii: 76, V3.4iii: 76, V4.3iii: 204, V4.4iii: 1484 | 0 | 0 |
| double_tail_authored | CO.6iii: 34, DMF.5_Contact_Poly2: 2, DMF.5_Via1_Metal1: 24, DMF.5_Via1_Metal2: 16, DMF.5_Via2_Metal2: 24, DMF.5_Via2_Metal3: 20, DMF.5_Via3_Metal3: 2, DMF.5_Via3_Metal4: 6, V1.3iii: 12, V1.4iii: 14, V2.3iii: 26, V2.4iii: 26, V3.3iii: 6, V3.4iii: 6 | 0 | 0 |
| double_tail | CO.6iii: 34, DFM.2_Metal3: 4, DMF.5_Contact_Poly2: 2, DMF.5_Via1_Metal1: 28, DMF.5_Via1_Metal2: 26, DMF.5_Via2_Metal2: 26, DMF.5_Via2_Metal3: 26, DMF.5_Via3_Metal3: 2, DMF.5_Via3_Metal4: 2, V1.3iii: 12, V1.4iii: 14, V2.3iii: 32, V2.4iii: 32, V3.3iii: 6, V3.4iii: 6 | 0 | 0 |
| folded_cascode | CO.6iii: 106, DMF.5_Contact_Poly2: 2, DMF.5_Via1_Metal1: 222, DMF.5_Via1_Metal2: 177, DMF.5_Via2_Metal2: 78, DMF.5_Via2_Metal3: 110, V1.3iii: 44, V1.4iii: 50, V2.3iii: 232, V2.4iii: 238 | 0 | 0 |
| inverter | CO.6iii: 22, DFM.2_Metal3: 2, DMF.5_Contact_Poly2: 2, DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 4, DMF.5_Via2_Metal2: 4, DMF.5_Via2_Metal3: 4, V1.3iii: 9, V1.4iii: 9, V2.3iii: 9, V2.4iii: 9 | 0 | 0 |
| miller_ota | CO.6iii: 172, DFM.2_Metal2: 10, DFM.2_Metal3: 8, DMF.5_Contact_Poly2: 14, DMF.5_Via1_Metal1: 55, DMF.5_Via1_Metal2: 14, DMF.5_Via2_Metal2: 15, DMF.5_Via2_Metal3: 25, DMF.5_Via3_Metal4: 1, DMF.5_Via4_Metal4: 1, DMF.5_Via4_Metal5: 5, V1.3iii: 39, V1.4iii: 50, V2.3iii: 75, V2.4iii: 113, V3.3iii: 3, V3.4iii: 3, V4.3iii: 3, V4.4iii: 126 | 0 | 0 |
| mirror_bank | CO.6iii: 260, DMF.5_Via1_Metal1: 64, DMF.5_Via1_Metal2: 20, DMF.5_Via2_Metal2: 46, DMF.5_Via2_Metal3: 54, V1.3iii: 4, V1.4iii: 8, V2.3iii: 76, V2.4iii: 76 | 0 | 0 |
| ota_fast | DMF.5_Via1_Metal1: 4, DMF.5_Via1_Metal2: 4, DMF.5_Via2_Metal3: 6, V2.3iii: 1, V2.4iii: 6 | 0 | 0 |
| ota | DMF.5_Via1_Metal1: 24, DMF.5_Via1_Metal2: 8, DMF.5_Via2_Metal3: 8, V2.3iii: 2, V2.4iii: 8 | 0 | 0 |
| ota_low_offset | CO.6iii: 12, DFM.2_Metal2: 4, DFM.2_Metal3: 2, DMF.5_Via1_Metal1: 14, DMF.5_Via1_Metal2: 10, DMF.5_Via2_Metal2: 26, DMF.5_Via2_Metal3: 40, V1.3iii: 34, V1.4iii: 38, V2.3iii: 49, V2.4iii: 64 | 0 | 0 |
| power_switch | CO.6iii: 691, DFM.2_Metal3: 2, DMF.5_Via1_Metal1: 26, DMF.5_Via1_Metal2: 6, DMF.5_Via2_Metal2: 6, DMF.5_Via2_Metal3: 5, DMF.5_Via3_Metal3: 4, DMF.5_Via3_Metal4: 4, V1.3iii: 63, V1.4iii: 18, V2.3iii: 32, V2.4iii: 30, V3.3iii: 6, V3.4iii: 6 | 0 | 0 |
| preamp | DMF.3_Via1: 2, DMF.5_Contact_Poly2: 16, DMF.5_Via1_Metal1: 16, DMF.5_Via2_Metal2: 28, DMF.5_Via2_Metal3: 16, V2.3iii: 43, V2.4iii: 48 | 0 | 0 |
| rc_lowpass | CO.6iii: 8, DFM.2_Metal3: 2, DMF.5_Via1_Metal1: 6, DMF.5_Via1_Metal2: 6, DMF.5_Via2_Metal2: 6, DMF.5_Via2_Metal3: 1, DMF.5_Via3_Metal4: 4, DMF.5_Via4_Metal4: 4, DMF.5_Via4_Metal5: 2, V1.3iii: 6, V1.4iii: 6, V2.3iii: 6, V2.4iii: 6, V3.3iii: 4, V3.4iii: 4, V4.3iii: 4, V4.4iii: 139 | 0 | 0 |
| strongarm_four_tracks | CO.6iii: 68, DFM.2_Metal3: 4, DMF.5_Contact_Poly2: 8, DMF.5_Via1_Metal1: 27, DMF.5_Via1_Metal2: 22, DMF.5_Via2_Metal2: 36, DMF.5_Via2_Metal3: 23, V1.3iii: 13, V1.4iii: 13, V2.3iii: 36, V2.4iii: 42 | 0 | 0 |
| strongarm | CO.6iii: 68, DFM.2_Metal3: 4, DMF.5_Contact_Poly2: 8, DMF.5_Via1_Metal1: 27, DMF.5_Via1_Metal2: 22, DMF.5_Via2_Metal2: 30, DMF.5_Via2_Metal3: 23, V1.3iii: 13, V1.4iii: 13, V2.3iii: 32, V2.4iii: 38 | 0 | 0 |
| voltage_divider_authored | CO.6iii: 10, DMF.5_Via1_Metal1: 8, DMF.5_Via1_Metal2: 6 | 0 | 0 |
| voltage_divider | CO.6iii: 10, DMF.5_Via1_Metal1: 13, DMF.5_Via1_Metal2: 8, DMF.5_Via2_Metal2: 4, DMF.5_Via2_Metal3: 4, V1.3iii: 1, V1.4iii: 1, V2.3iii: 2, V2.4iii: 7 | 0 | 0 |
| voltage_divider_units2_2_authored | CO.6iii: 13, DMF.5_Via1_Metal1: 12, DMF.5_Via1_Metal2: 8 | 0 | 0 |
| voltage_divider_units2_2 | CO.6iii: 13, DMF.5_Via1_Metal1: 17, DMF.5_Via1_Metal2: 10, DMF.5_Via2_Metal2: 4, DMF.5_Via2_Metal3: 4, V1.3iii: 1, V1.4iii: 1, V2.3iii: 2, V2.4iii: 7 | 0 | 0 |
