<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-FileCopyrightText: 2022 Efabless Corporation
SPDX-License-Identifier: Apache-2.0

Quotes the MiM bottom-plate predicates from sky130.lvs in
fossi-foundation/sky130_klayout_pdk@4ea0975391feacbdac697bf07029d8908d292613.
-->

# Magic DRC and antenna retirement inventory

`magic_retirement.txtpb` is the exhaustive, line-keyed inventory of the pinned
`sky130A.tech` `drc(full)` and antenna declarations. Its test compares all
active `*`, `(fast),(full)` and `(full)` rules with the tech file, then resolves
each named holder in the running configuration. It has 284 declarations: 275
full-style checks and nine antenna entries. Of the full-style checks, 173 have
an own-deck holder and 102 use KLayout alone. No declaration relies on an
unmapped reason.

The difftap.1 width declaration has a KLayout holder for rectangular shapes. Its
record also names KLayout's missed L-shaped crossing DIFF, nonrectangular
crossing TAP core segment and wholly core TAP; these remain ledger gaps for
general GDS. Difftap.11's own holder covers both separation and the interacting
arm of Magic's `touching_illegal` rule.

The tech-file reading added LU.2, LU.2.1, LU.3, cap2m.7, both arms of cap2m.8,
and N/P tap minimum area. It also found Magic-only core licon spacing from 0.165
to 0.170 um, an LV active/HV well test, 0.360 um LV/MV diffusion spacing and a
1.070 um derived diode gap. Each is a drawn-layer output; the corresponding
ledger rows cite the new fixtures. The periphery/core licon overlap belongs to
KLayout's licon.17, so the own deck emits no second overlap marker.

The strict library checks pin 36 latch-up findings in standalone device tops and
852 in 427 standalone standard-cell tops. Those tops have no contacted
opposite-polarity tap within 15 um; an enclosing layout or abutted row may
supply one. The standard-cell check also pins seven `licon.5a` and two `licon.8`
findings against drawn diffusion and poly enclosure. Each record gives its exact
markers and the reason it is a finding; none is a waiver of the rule.

This is the per-deck reading on main at 4b792df8, before removing `drc(full)`.
An entry may describe a check that Magic declared but implemented incorrectly;
the own deck follows the manual words. At that D6 point, the antenna deck was
still configured. D10 retires it after reproducing its pAntennaShort false
positive. The nine antenna declarations map to the own deck's 13 Table Ig
outputs; the six different Magic figures belong to its extraction-stack heights
or, for Via1's 3/18, a tech-file error. They are recorded here and are not
additional antenna rules. The configured check uses Table Ig's published
figures.

Table Ig's design limitations independently agree with its ratios: Metal1's
570/4280 µm, Metal3's 245/1870 µm, and Metal5's 165/1240 µm limits follow 0.35,
0.8, and 1.2 µm thicknesses. Via1's 266/1866 cut counts follow limit 6 and K=36.
Magic's `height` entries at `sky130A.tech:5053-5069` match the PDK metal-stack
cross-section instead. Its Via1 3/18 occurs in none of Tables Ia-Ig.

Magic kept MiM top and bottom plates separate. The first own antenna section
joined them through via3 on capm and via4 on cap2m, losing antenna findings and
granting false diode credit or pAntennaShort exemption. The own section now uses
the pinned LVS deck's `m3.not(capm)` and `m4.not(cap2m)` bottom conductors and
connects top-plate vias to capm and cap2m. The decoupling-MiM regressions fail
with the former connections and pass with these.

All 28 built SKY130 block GDS files reported zero violations with the original
four-deck configuration and pass DRC with the current three-deck configuration.
The generated layout tops and original D6 command results are recorded below
after the comparison.

## Full only in Magic (36)

- nwell.4
- nwell.5
- difftap.2
- difftap.2b
- difftap.9
- difftap.10
- difftap.11
- poly.1b
- poly.3
- poly.4
- poly.5
- poly.6
- poly.7
- poly.8
- poly.10
- poly.11
- rpm.7
- rpm.8
- licon.5a
- licon.5b
- licon.5c
- licon.7
- licon.8
- licon.8a
- licon.10
- licon.11
- licon.11a
- licon.11b
- licon.14
- li.1a.-
- li.3a.-
- capm.7
- capm.8
- li.1a
- li.3a
- docs/rules/assumptions/04-physical.csv:CSV record 39

## Full in Magic, partial in KLayout (6)

- x.2 (p018-x_dotdash.csv:4)
- x.2 (p018-x_dotdash.csv:5)
- dnwell.3
- capm.4
- m1.7
- m2.7

## Full only in combination with Magic (16)

- difftap.4
- difftap.5
- difftap.6
- difftap.8
- poly.9
- rpm.6
- n/psd.8
- licon.4
- licon.6
- licon.9
- capm.3
- m1.3a
- m2.3a
- m3.3c
- m4.5a
- docs/rules/assumptions/04-physical.csv:CSV record 61

## Partial, with a Magic contribution (118)

- x.2 (p018-x_dotdash.csv:6)
- x.3
- x.3a
- dnwell.5
- nwell.6
- nwell.7
- hvtp.4
- lvtn.3a
- lvtn.3b
- lvtn.4b
- lvtn.9
- lvtn.10
- difftap.7
- tunm.6a
- poly.X.1
- rpm.1b
- rpm.9
- varac.1
- varac.2
- varac.3
- varac.4
- varac.5
- varac.6
- varac.7
- photo.2
- photo.3
- photo.4
- n/psd.9
- licon.11c
- licon.11d
- m1.3b
- m2.3b
- m3.3d
- m4.5b
- rdl.3
- rdl.6
- hvi.5
- hvnwell.8
- hvdifftap.14
- hvdifftap.14a
- hvdifftap.15a
- hvdifftap.15b
- hvdifftap.16
- hvdifftap.17
- hvdifftap.18
- hvdifftap.19
- hvdifftap.20
- hvdifftap.21
- hvdifftap.22
- hvdifftap.23
- hvdifftap.24
- hvpoly.13
- hvpoly.14
- denmos.1
- denmos.2
- denmos.4
- denmos.6
- denmos.7
- depmos.1
- depmos.2
- depmos.4
- depmos.6
- depmos.7
- pwres.9.-
- difftap.c5
- difftap.c8
- difftap.c10
- difftap.c12
- difftap.c13
- difftap.c14
- nsd.9
- psd.9
- nwell.8
- difftap.14
- difftap.14a
- difftap.15a
- difftap.15b
- difftap.16
- difftap.17
- difftap.18
- difftap.19
- difftap.20
- difftap.21
- difftap.22
- difftap.23
- difftap.24
- difftap.c11
- poly.13
- poly.14
- poly.c3
- poly.c1
- poly.x.1
- licon.1b/c
- licon.c1
- licon.c3
- licon.c4
- pwres.9
- docs/rules/assumptions/04-physical.csv:CSV record 60
- docs/rules/assumptions/04-physical.csv:CSV record 67
- docs/rules/assumptions/04-physical.csv:CSV record 68
- docs/rules/assumptions/04-physical.csv:CSV record 69
- docs/rules/assumptions/04-physical.csv:CSV record 70
- docs/rules/assumptions/07-other.csv:CSV record 4
- docs/rules/assumptions/07-other.csv:CSV record 5
- docs/rules/assumptions/08-hv.csv:CSV record 2
- docs/rules/assumptions/08-hv.csv:CSV record 3
- docs/rules/assumptions/08-hv.csv:CSV record 4
- docs/rules/assumptions/08-hv.csv:CSV record 5
- docs/rules/assumptions/08-hv.csv:CSV record 7
- docs/rules/assumptions/08-hv.csv:CSV record 16
- docs/rules/assumptions/08-hv.csv:CSV record 18
- docs/rules/device-details/res_high/index.rst:usage line 26
- docs/rules/device-details/res_xhigh/index.rst:usage line 26
- docs/rules/hv.rst:HV Source to Drain Punch-through line 41
- docs/rules/hv.rst:VHV Source to Drain Punch-through line 196
- docs/rules/hv.rst:VHV Source to Drain Punch-through line 197
- docs/rules/assumptions.rst:punchthrough line 92
- docs/rules/assumptions.rst:punchthrough line 93

## Takeover result

The configured KLayout DRC and own DRC decks hold the 275 explicit full-style
checks in the tech-file inventory. The same retirement record maps nine antenna
declarations to the 13 Table Ig outputs in the own deck. The older 176-case
count below came from the manual ledger and omitted tech-only checks. The six
model-height and Via1 differences are recorded only in this retirement record;
no antenna ledger row has a `magic_retired` or `not_coded` case for them. Four
LI cases are covered at their figures or stricter by the configured PDK deck;
`licon.c1` is held by the own deck. The PDK deck's rejection of legal LI and
xhigh resistor geometry is recorded in `upstream_bugs.txtpb`.

The last seven rows were audited against `sky130A.tech`:

- `poly.X.1` and `errors.csv:poly.x.1`: lines 4333, 4771-4778 check gate L >=
  0.150 um and W >= 0.420 um, or 0.360 um in standard cells and 0.210/0.140 um
  in SRAM. KLayout `poly.1a` and own `difftap.2/.2b` hold these minima.
- `denmos.6` and `depmos.6`: lines 4305-4309 check combined .6 + .3 spacing at
  2.510 and 2.110 um. Own `.6.magic_proxy` outputs hold the extra intervals
  above the published 1.585 and 1.190 um minima.
- HV assumption record 2 and `hvnwell.8`: lines 1670-1675, 4202-4205 infer an MV
  well from MV diffusion, then check 2.000 um MV/LV and MV/MV well spacing. Own
  `nwell.8` and `assumptions.HVNwell_Nwell_SP` cover marked wells, including
  VHV.
- Physical assumption record 67: lines 4173-4174 check raw N-well to DNWELL
  spacing at 4.500 um, regardless of net. Own `nwell.7` and
  `nwell.7.magic_proxy` split separate and joined nets at that figure.

## Still absent beyond Magic

The unpublished MRGA W/L combinations, an unstated separate DE-MOS maximum, the
6.000 um separate-net physical criterion, HV net and voltage scope, and final
processed channel length remain open. Magic did not check them. KLayout's TUNM
and RDL prohibitions reject every violation that Magic's narrower predicates
would have reported.

## Block GDS comparison

`//third_party/drc:check` read each built SKY130 GDS top before and after the
configuration change. The baseline used four decks at 4b792df8; the new D6 run
used KLayout DRC, Magic antenna and the expanded own deck. The D10 configuration
subsequently retired the separate Magic antenna check after its pAntennaShort
false positive; every SKY130 block DRC is rerun with that configuration. No
block finding count changed. Both authored and generated targets were measured,
including pairs that share one GDS.

| GDS target | Before | After |
| -- | -: | -: |
| buffer_sky130A | 0 | 0 |
| inverter_x3_sky130A | 0 | 0 |
| cdac_sky130A | 0 | 0 |
| current_dac_sky130A | 0 | 0 |
| current_mirror_length0p9_sky130A | 0 | 0 |
| current_mirror_length1p1_sky130A | 0 | 0 |
| current_mirror_ratio1_sky130A | 0 | 0 |
| current_mirror_sky130A | 0 | 0 |
| current_mirror_width3p6_sky130A | 0 | 0 |
| current_mirror_width4p4_sky130A | 0 | 0 |
| dac_comparator_sky130A | 0 | 0 |
| double_tail_authored_sky130A | 0 | 0 |
| double_tail_sky130A | 0 | 0 |
| inverter_sky130A | 0 | 0 |
| miller_ota_sky130A | 0 | 0 |
| mirror_bank_sky130A | 0 | 0 |
| ota_fast_sky130A | 0 | 0 |
| ota_low_offset_sky130A | 0 | 0 |
| ota_sky130A | 0 | 0 |
| power_switch_sky130A | 0 | 0 |
| rc_lowpass_sky130A | 0 | 0 |
| resistor_preamp_sky130A | 0 | 0 |
| strongarm_four_tracks_sky130A | 0 | 0 |
| strongarm_sky130A | 0 | 0 |
| voltage_divider_authored_sky130A | 0 | 0 |
| voltage_divider_sky130A | 0 | 0 |
| voltage_divider_units2_2_authored_sky130A | 0 | 0 |
| voltage_divider_units2_2_sky130A | 0 | 0 |
