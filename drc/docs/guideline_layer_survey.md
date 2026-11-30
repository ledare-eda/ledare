<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Guideline output layer survey

The report preserves a finding's marker geometry but has no layer field. Each
split category names the layer checked for that finding. For a cut landing, the
name identifies both the cut and the conductor. A place may have findings in
several categories when checked layers coincide; summing category counts can
exceed the number of distinct places. All outputs in one row map to their former
ledger entry or entries.

| PDK | Former category | Split categories |
| -- | -- | -- |
| GF | `DMF.5` | `DMF.5_Contact_Poly2`; `DMF.5_Via1_Metal1`, `DMF.5_Via1_Metal2`, `DMF.5_Via2_Metal2`, `DMF.5_Via2_Metal3`, `DMF.5_Via3_Metal3`, `DMF.5_Via3_Metal4`, `DMF.5_Via4_Metal4`, `DMF.5_Via4_Metal5` |
| GF | `DMF.3` | `DMF.3_Contact_COMP`, `DMF.3_Contact_Poly2`, `DMF.3_Via1` through `DMF.3_Via4` |
| GF | `DFM.2` | `DFM.2_Metal1` through `DFM.2_Metal5` |
| GF | `SH.1`, `SH.2` | Each has `_COMP`, `_Poly2`, and `_Metal1` through `_Metal5` |
| SKY130 | `x.18` | `_mcon`, `_via`, `_via2`, `_via3`, `_via4` |
| SKY130 | `PRECISION_ROUTING` | `_diff`, `_tap`, `_m2`, `_m3`, `_m4`, `_m5` |

All other guideline categories remain whole because each already selects one
mask, one fixed relationship, or a named device class. GF's `CO.6iii` and
`V1.3iii` through `V4.4iii` each select a fixed cut/conductor pair;
`PL.3b_LV/MV`, `SH.3/4/6/7/8/9`, `DF.1b`, `LPW.Note1`, `LVESD.3(a)`,
`G_HVNESD.3`, and `G_HVPESD.3` each have one fixed geometry or class. SKY130's
`m2.3c` and `x.23f` likewise each have one fixed geometry.

The mandatory own decks were surveyed without changing their outputs. GF has no
category that pools different checked layers; `MT.2b` and `HRES.5` combine
predicates on the same fixed layers. SKY130 pools layers or purposes in `x.5`,
`x.1b`, `x.2`, `x.3a`, `n/psd.5a`, `n/psd.5b`, `n/psd.6`, `n/psd.7`, `n/psd.9`,
`n/psd.11`, `hvdifftap.21`, `hvdifftap.22`, `hvdifftap.23`,
`difftap.21.magic_proxy`, `difftap.22_23.magic_proxy`, and `pwres.9`.
