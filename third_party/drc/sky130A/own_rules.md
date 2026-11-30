<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-FileCopyrightText: 2020 SkyWater PDK Authors
SPDX-License-Identifier: Apache-2.0

Includes excerpts from the SKY130 periphery tables and errors.csv in
google/skywater-pdk@7198cf647113f56041e02abf3eb623692820c5e1.
-->

# SKY130 gap checks

`own.drc` reads drawing masks, with a section per rule family. The PDK's KLayout
DRC deck also runs. No PDK deck is copied, loaded by this deck, or changed.
`sky130A.lydrc` was read as a reference; it is not an input of a check.

The sources below are SkyWater's periphery tables and errors.csv, and the pinned
`sky130A.tech` and `sky130A_mr.drc`. Rule fixtures in `own_test.py` draw their
own GDS. Each breaking fixture has only its expected own-rule outputs; each
meeting fixture passes the rule decks. Additional covered-case fixtures require
PDK errors and no own errors.

## Table Ig antennas

`sections/antenna.drc` reads the original GDS masks and joins each etch stage
only to layers available by then. It reports one marker per gate at risk when
EGAR exceeds Table Ig's maximum, after K times connected diode area and the
conditional metal diode bonus. A connected pAntennaShort suppresses the ratio.
The 13 outputs use Table Ig IDs: poly 0.180 um/50; licon 3; LI 0.100 um/75,
K=450; mcon 3, K=18; Metal1 and Metal2 0.350 um/400; Metal3 and Metal4 0.800
um/400; Metal5 1.200 um/400; each metal K=400 and bonus=2200; Via1 through Via4
6, K=36. `antenna_test.py` gives each output a breaking and a meeting fixture,
including a count edge for every raw cut, diode credit and bonus, and
pAntennaShort. The retirement test reproduces Magic's missing poly and raw-licon
results and its substrate-short false positive. Magic's different figures are
extraction-stack heights or a Via1 tech-file error; the own deck uses Table Ig's
figures.

- `x.2a`: the joined DIFF OR TAP shape touching areaid.analog must be
  rectangular. errors.csv r123 calls that union `difftap`, as does difftap.3. L
  shapes on either mask and a butt-built L break it; outside-marker and
  rectangular controls pass.
- `x.11`: this flow identifies fuses with met4.fuse (71/17). The identifier must
  lie inside met4. A 5 nm protrusion and a marker without metal break it; the
  enclosed control passes. The met2 and met3 rows name other flows.
- `licon.19`: POLY belonging to an HVT varactor, identified by the pinned
  cap_var_hvt model, Magic's varhvt class and drawn HVTP, cannot intersect
  licon. A contact on its poly tail breaks it; an independent poly contact
  passes.
- `licon.9`: drawn PSDM, 0.110 um and no overlap, against poly licons outside
  RPM, including contacts beside P+ active. The retired Magic check used 0.235
  um to P+ active. Tests cover 105/110 nm, Euclidean corners, touching, overlap,
  RPM, rotations, reflection and child cells. Two-sided cases check each PSDM
  pair independently.
- `licon.2c`: slotted contacts, 0.510 um, except parallel short edges
  (`licon.2b`). KLayout does not check it. Slots are the fixed 0.190 by 2.000 um
  rectangles. Tests cover 505/510 nm in both orientations and the 350 nm
  short-edge exception.
- `npc.5`: maximum 0.095 um NPC enclosure of slotted-contact poly. KLayout does
  not check it. Adjacent short-end NPC is allowed to merge where the gap between
  the maximum enclosures is below npc.2's 0.270 um. Tests cover 95/100 nm, both
  orientations and end merging, including 455/460 nm poly-end gaps at the strict
  merge cut-off.
- `poly.9`: 0.480 um from drawn poly resistor to another strip, unrelated poly,
  diff or tap; overlap with active is forbidden. The retired Magic deck held
  precision strips at 0.210 um. Tests cover 475/480 nm, generic, precision,
  mixed and ordinary poly pairs.
- `capm.10`: the PDK reference's `capm.and(X).edges.not(capm.edges)` for nwell,
  diff, tap, poly, li1, met1 and met2. No running deck checks it. This is the
  decks' reading one metal up, published N/A. Tests on every layer cover
  crossing, a shape inside the plate, full coverage, and touching, in a rotated
  and mirrored child.
- `capm.6`: rectangular plate length/width above 20. The figure is the criteria
  page's MiM_AR, not a periphery figure (published N/A). KLayout does not check
  it. Tests cover 20 and one grid step longer, both orientations and a mirrored
  child.
- `m1.3a` and `m2.3a`: 0.280 um, and `m3.3c` and `m4.5a`: 0.400 um, from an
  attached huge-metal feature's first stated distance to metal beyond the huge
  halo. KLayout checks the huge boundary; the own deck checks attached pairs
  inside and beyond that halo, excluding ordinary spacing errors. The
  assumptions' HugeM minimum W and L is read as inclusive: 3.000 um is huge,
  2.995 um is not. The PDK DRC uses a strict opening that loses exactly 3.000
  um. A 1 nm working grid keeps that boundary independent of the source DBU.
  Every layer tests those thresholds in 1 nm and 5 nm source units, the spacing
  boundary, rotated/reflected children, Euclidean corners, a same-polygon notch,
  a longer stub, the case the former Magic deck checked, and 45-degree metal.
- `n/psd.7`: 0.130 um from drawn implant to opposite-implant active. KLayout
  does not check it. Shared diff/tap edges disappear from the merged active
  boundary. Tests cover 125/130 nm, both implant types on diff and tap, N-well
  context, rotation and reflection.
- `n/psd.8`: NSDM and PSDM both over a tap in either well context. KLayout
  checks overlap over diff. Tests cover both tap dopings, the diffusion case,
  and meeting cases with and without N-well.
- `rpm.6`: drawn NSDM to RPM, 0.200 um and no overlap, including NSDM on N+
  active. The retired Magic deck used a 0.325 um active proxy. Tests cover
  195/200 nm, touching, overlap, child transforms, a 45-degree implant and
  independent pairs on opposite sides of RPM.
- `x.5`: each pin purpose must fit within its drawing purpose. Magic imports
  pins as drawing, so it cannot check this relationship. Fixtures put pins one
  grid step outside and inside drawn li, poly, met1 and met3, including a
  transformed child.
- `x.10`: no licon overlaps poly or diffusion resistor identification. A second
  slot inside an otherwise valid resistor body tests the gap; the original head
  remains valid in both cases.
- `capm.3`: a top plate without any met3 is missed by the PDK's
  interacting-plate checks. A complete plate and an unsupported plate test this
  missing case; partial overlaps stay with the PDK decks.
- `n/psd.10a` and `n/psd.10b`: minimum drawn implant areas are 0.265 and 0.255
  um2. A rectangle at the threshold and one 5 nm step below tests each mask
  without relying on Magic's derived implant proxies. The `nsd.10a` and
  `psd.10b` errors.csv entries use these same outputs, without duplicate
  markers.
- `n/psd.11`: a drawn implant hole must have area at least 0.265 um2. Both
  implant masks have a hole at the threshold and one step below. The `nsd.11`
  and `psd.11` entries use the same tested output.
- `licon.1b` and `licon.1c`: a precision-resistor slot has an exact 0.190 um
  width and 2.000 um length. Resistor-head context selects even a 0.500 um cut,
  excluding exact 0.170 um square contacts. Smaller and larger cuts exercise
  both exact dimensions; a narrow short cut exercises both outputs together.
- `licon.4`: a cut wholly without li or without poly, diff and tap is dropped by
  Magic. A poly contact with either conductor removed and a complete contact
  test those cases.
- `li.4`: a cut with some LI but not fully enclosed by it has its own output.
  The wholly absent-LI case stays under `licon.4`. A cut 5 nm beyond LI and a
  contained control distinguish the two cases.
- `licon.18`: outside areaid.ce, NPC must cover every poly licon. Inside the
  core, KLayout's licon.6 owns the missing-NPC case.
- `licon.15`: NPC must enclose a poly licon by 0.100 um. The own deck checks
  95/100 nm outside the core and the 45-to-100 nm core gap; a 40 nm core margin
  is left to KLayout's licon.6.
- `npc.4`: drawn NPC cannot overlap a gate and must be 0.090 um away. The gate
  is the poly/diff intersection; fixtures check 85/90 nm, overlap and a rotated
  child.
- `poly.12`: poly outside nwell, including HVI inside nwell, cannot overlap tap
  outside UHVI. The two named exempt device cells are filtered from the source
  even when nested below another top cell. A poly/tap overlap, a separate pair,
  both named child cells and an overlapping UHVI case are tested.
- `difftap.8`: Magic loses P+ diffusion wholly outside nwell by reading it as a
  tap. The own deck checks that missed case on drawn diff and PSDM, outside
  UHVI. Enclosed and UHVI controls pass all decks.
- `licon.16`: every tap and source diffusion abutting a tap in its well holds a
  licon, outside UHVI. Magic's check cannot fire. Tests remove each contact in
  turn and keep a fully contacted control. Uncontacted UHVI tap and source
  controls exercise both exemption branches.
- `licon.2b` and `licon.2d`: short ends of two slots need 0.350 um; a slot and
  square licon need 0.510 um. Tests use one 5 nm step below and the figure, both
  slot orientations, in a valid resistor head.
- `x.1b`: each input purpose absent from KLayout's grid declarations is checked
  at 5 nm outside areaid.sl. Tests include marker and pin purposes and an
  off-grid pin inside areaid.sl; a drawing-purpose error stays with KLayout.
- `x.3` and `x.3a`: nwell uses the general rule name; NSDM, PSDM, NPC, RPM and
  poly resistor ID use the 45-degree rule name. The check measures edge
  direction and leaves sharp corners to KLayout. Fixtures use slopes between
  legal corners and 45-degree controls.
- `x.2` and the remaining `x.3a` edges: drawn diff, tap, poly and periphery LI
  need Manhattan edges outside their stated areas. Module via cuts get the same
  test where the PDK skips rectangles. All other drawn non-WLCSP purposes get
  the 45-degree edge test; text and net annotations are not mask geometry.
  Fixtures cover chamfers, rectangles, 45-degree boundaries, named area markers,
  metal and an unlisted marker purpose. Fourteen RF device tops draw a chamfered
  tap outside areaid.en; these real x.2 findings are pinned. No standard-cell
  finding is added.
- `rpm.1b`: the own deck checks the 0.350 um minimum and widths above it on
  bodies below 0.520 um, the midpoint to the next 0.690 um variant. The drawn
  geometry cannot identify a wider strip as the 0.350 um variant. Tests include
  345, 350 and 355 nm widths.
- `rpm.1g`: each joined LI head on a 0.350 um high resistor holds one licon. A
  second cut beyond slot spacing checks terminal counting.
- `rpm.3`, `rpm.4` and `rpm.5`: the drawn resistor body must be enclosed by RPM,
  PSDM and NPC by 200, 110 and 95 nm respectively. Each has a fixture at the
  figure and one grid step below it.
- `n/psd.5a` and `n/psd.5b`: measure 120/125 nm drawn-implant margins around
  diffusion and tap, except at a shared edge. The diffusion cases include P+
  diffusion inside UHVI. Both well contexts and transformed child cells are
  tested.
- `n/psd.9`: checks N+ diffusion, P+ diffusion inside nwell, and both tap
  dopings for a missing drawn implant outside areaid.zr. Active in seal cells
  with the manual's name prefixes and the gated NPN cell is excluded; a
  near-miss name and a gated-NPN tap fixture confirm the filter. The source of
  an extendedDrain FET is recorded as an uncoded exemption. A 0.300 um diffusion
  ring longer than 1000 um around a die is a whole-chip exemption; a block has
  no die boundary or ring generator, and the ledger keeps that scope explicit. A
  missing-implant case for each type reproduces the former Magic check; an
  unimplanted areaid.zr control is exempt. Partial coverage remains for the
  die-ring exception.
- `n/psd.6`: a drawn implant must reach each diff/tap butt. Breaking and meeting
  fixtures cover both well polarities, a half-covered butt edge and a same-doped
  UHVI butt. The touching opposite implant does not remove N+ diffusion from the
  implant-coverage check.
- `nsd.5a`, `psd.5a`, `nsd.5b` and `psd.5b` are the errors.csv splits of the
  tested `n/psd.5a`, `n/psd.5b` and missing-implant outputs. They add no
  duplicate markers.
- `nsd.9` is the N+ diffusion/tap split of `n/psd.9` in errors.csv. Separate N+
  diffusion and tap fixtures show the existing drawn implant output catches both
  missing-NSDM cases. No second marker is emitted. The named extendedDrain
  source exemption remains open. The physical libraries need no additional pin
  for this alias.
- `psd.9` is the P+ diffusion/tap split of the same output. Missing and complete
  PSDM cases for both masks prove that the existing check owns the former Magic
  geometry without a second marker. The extendedDrain source exemption remains
  open. The physical libraries need no additional pin.
- `nsd.8` and `psd.8` also exempt an extendedDrain FET source. Their geometric
  overlap outputs do not identify the source device, so the ledger leaves this
  exemption open on both entries.
- `difftap.2` and `.2b` measure the gate width along drawn DIFF, at 420 nm
  outside areaid.sc and 360 nm inside it. The tests vary width without changing
  gate length.
- `difftap.4` and `.5`: one- and two-sided drawn diff/tap butts have 290 and 400
  nm minimum tap widths. The existing UHVI same-doped check and new
  ordinary-butt check share each output.
- `difftap.6`: neither ordinary nor same-doped diff/tap can extend past its
  shared edge. Flush, 5 nm and 125 nm offsets are tested. The zero-overhang
  predicate also catches the `difftap.7` 130 nm offset case, so it emits one
  marker. `n/psd.6` checks a drawn implant short at a butt in both doping
  contexts.
- `difftap.8` checks 180 nm drawn N-well enclosure of P+ diffusion outside UHVI,
  including partial and wholly absent N-well. The RF pFET library has two real
  P+ DIFF strips flush with an N-well notch. The c5, c8, c10, c12, c13 and c14
  core error splits inherit the stronger periphery checks. For c11, KLayout owns
  core Hdiff below 140 nm and the own deck owns 140 to under 150 nm.
- `poly.X.1`: Seven pinned TT transistor models each have a full Cartesian grid
  of contiguous L and W bins ending at 100 um in both dimensions. The own deck
  excludes that top edge on rectangular gates, using poly edges for W and
  diffusion edges for L. The exclusive edge is ngspice's binning of the PDK's
  cards. The PDK sets `ngbehavior=hsa` in `libs.tech/ngspice/spinit:2`; FET
  subcircuits hold their own model cards. Pinned ngspice 47
  `src/frontend/subckt.c:702-706` retains each card only when float32 L and
  per-finger W (`w/nf`) satisfy `min <= value < max`. The deck measures each
  drawn gate rectangle's W. This equals `w/nf` when the netlist keeps one
  instance per finger at its drawn W, or sets `nf` with the total W of grouped
  fingers. Later, `src/spicelib/parser/inpgmod.c:239-249` accepts values within
  1 nm of either edge but cannot restore a pruned card. Without HSA or SPE, no
  cards are pruned; `INPgetModBin` accepts 100 um, so this deck reading is
  conservative in those modes. A value on a shared edge keeps one of the two
  adjacent cards, whose float32 edges are identical. The own deck also checks
  the 350 nm low-Vt pFET L (`poly.1b`) and 500 nm 5 V FET L (`poly.13`). Tests
  cover 99.995/100.000 um in both dimensions, 20 um L and 7 um W shared edges,
  rotated and reflected cells, pruned and core exemptions, and a named decap
  cell. This is a reading of model applicability, not the unpublished MRGA list.
  Other device classes and nonrectangular gates remain.
- `difftap.9`, `difftap.10` and `difftap.11`: drawn N+ diffusion to N-well at
  340 nm, N-well enclosure of drawn N+ tap at 180 nm, and drawn P+ tap to N-well
  at 130 nm, outside UHVI. Difftap.11 also rejects P+ tap touching or
  overlapping N-well, matching Magic's `touching_illegal` declaration at
  sky130A.tech:4246. `criteria_test.py` checks the 0.125/0.130 um spacing
  boundary and requires difftap.11 for P+ tap/N-well overlap at 0.055, 0.060 and
  0.065 um; overlap has no meeting case. Drawn NSDM and PSDM select the active
  doping; missing implants remain under `n/psd.9`.
- `MINFWR`: Table 3c gives a 0.120 um process criterion. The published
  `difftap.1` layout figure is 0.150 um for periphery DIFF and TAP; `difftap.c1`
  gives 0.140 um for core DIFF and TAP. KLayout checks rectangular periphery
  masks and core DIFF. Its `.rectangles` selection misses an L-shaped DIFF
  straddling areaid.ce and the core part of a nonrectangular crossing TAP. A
  wholly core TAP remains a gap for a general GDS; 0.135 um fixtures reproduce
  it, and `sky-klayout-core-tap-width` records the defect.
- `NPNWLU`: Table 3e gives a 0.230 um latch-up process criterion. Four published
  layout rules govern the doped active/N-well pairs: `difftap.8` encloses P+
  DIFF by 0.180 um, `difftap.9` spaces N+ DIFF by 0.340 um, `difftap.10`
  encloses N+ TAP by 0.180 um, and `difftap.11` spaces P+ TAP by 0.130 um.
  errors.csv gives core splits `difftap.c8/c10/c13` of 0.150/0.150/0.320 um. The
  periphery rules exempt UHVI. The own deck retains those rules and adds no
  0.230 um output.
- `XNWESD`: Table 3e gives a 0.040 um process criterion for N-well enclosure of
  TAP. `difftap.10` gives the N+ TAP pair 0.180 um outside UHVI; errors.csv r442
  names the nonESD scope. No 0.040 um UHVI output is added. `XNWPTS` gives a
  0.060 um maximum P+ TAP overlap; `difftap.11` instead spaces that pair by
  0.130 um outside UHVI and rejects overlap, while `n/psd.9` also catches
  crossing taps where implant typing applies. The ledger records areaid.zr and
  named-cell implant exemptions separately from difftap.11.
- `MINPWWID` and `SDM3`: the PDK's `nwell.2a` holds implicit P-well pockets and
  channels to 1.270 um, above 0.330 um. The own deck's `difftap.5` holds a TAP
  strip bounded by two DIFF shapes to 0.400 um, above 0.340 um. The core
  `difftap.c5` limit and `n/psd.1` PSDM width are 0.380 um. Fixtures exercise
  each edge.
- `capm.12`: the pinned periphery table says N/A for maximum capm area. Magic's
  MiM generator limits W and L to 30 um in `sky130A.tcl:1980-1991`, with both
  clamped by `cap_check` at `:2795-2804`. The package reads their product as a
  900 um2 maximum plate area. A 30 by 30 um plate meets the figure; a 30 by
  30.005 um plate breaks it.
- `poly.3`: the drawn resistor body, poly intersected with its resistor purpose,
  has 330 nm minimum width. A 325 nm body reproduces Magic's case; 330 nm in a
  rotated child passes.
- `poly.4`: field poly is 0.075 um from drawn diff by parallel edges, and only
  those: projection is a metric, which also measures edges at an angle, so the
  deck keeps the parallel pairs. A gate's poly polygon is measured whole: its
  overlap with its own diff faces no diff edge, so its end cap holds the figure
  to another diff and to a step of its own. Gate poly inside areaid.ce has
  poly.c1's core figure instead. Fixtures put another diff 70/75 nm from the
  cap's tip or side, or step the gate's own, in four orientations; a corner 50
  nm off in each axis passes, and a cap's 45-degree edge 50 nm from diff reports
  PFDSE alone. The device and HD libraries add no finding.
- `poly.5`: field poly is 0.055 um from drawn tap by Euclidean distance. As for
  poly.4, a periphery poly polygon on active, a gate's or one touching or over a
  tap, is measured whole, so a gate's end cap and poly touching a tap are held;
  poly over tap is poly.12's, which the separation doesn't measure. Fixtures put
  a tap 50/55 nm past a cap's tip in four orientations, 35 nm off its corner
  each way, or touching it or field poly; a core gate's 50 nm passes. The device
  and HD libraries add no finding.
- `capm.7`: a joined L-shaped MiM plate is nonrectangular, while a rectangular
  plate with the same legal met3 support passes. The L reproduces Magic's shape
  case in a mirrored child.
- `nwell.4`: each drawn N-well outside UHVI needs a tap with a licon. An
  uncontacted well reproduces the former Magic case; a contacted tap and an
  uncontacted well inside UHVI pass.
- `nwell.5` through `nwell.8`: the drawn DNWELL outer band needs 0.400 um N-well
  enclosure, N-well holes need 1.030 um DNWELL enclosure, separate well nets
  need 4.500 um clearance, and an HVI-tagged N-well needs 2.000 um from ordinary
  N-well. Boundary fixtures check one 5 nm step, equality, each stated
  exemption, a detached hole, and a pair joined through contacted metal. The
  device library has 15 genuine `nwell.5` findings on RF cells: their DNWELL
  outer band lacks N-well and carries no exemption. The device library result is
  pinned; the standard-cell archive is absent from the current PDK cache.
- `photo.2` through `photo.4`: the drawn PHOTO mask has exactly 3.000 um width,
  5.000 um spacing to another PHOTO shape, and 5.300 um spacing to a foreign
  DNWELL. Fixtures test both sides of the width, each spacing boundary, and a
  local overlapping deep well. The device library adds no photo finding.
- `PDDnwSpc`, `PDDnwSpc1` and `PDNwmCD`: the deep well carrying PHOTO has 5.000
  um clearance to another marked deep well and 5.300 um to an unmarked deep
  well. Its enclosed N-well stripe is exactly 0.840 um wide. Tests move the
  deep-well edge one 5 nm step across each spacing figure and the stripe width
  one step on either side.
- `PFDSE` and `PFTSE`: standalone field POLY and the field overhang of a
  gate-shaped POLY polygon need 0.065 um to DIFF and 0.005 um to TAP. The
  periphery rules govern the pairs that they measure, so each pair reports once.
  Of the POLY that poly.4 measures, standalone field POLY and a periphery
  gate's, poly.4 holds the parallel DIFF edges that project onto each other at
  its stricter 0.075 um, and PFDSE reports the rest, corners and edges at an
  angle; a core gate's POLY keeps the whole PFDSE check. poly.5 holds POLY other
  than a resistor's to TAP at 0.055 um, but in the core POLY on active, which
  PFTSE keeps. Resistor POLY is poly.9's, held to active at 0.480 um by
  Euclidean distance, and neither criterion measures it. PFTSE's words space
  POLY on field from TAP; POLY over TAP is poly.12's, reported outside N-well
  that isn't HVI and permitted inside, in UHVI and in its named cells, and no
  spacing output measures it. Fixtures check one 5 nm step under each figure,
  equality, and the gate's own DIFF overlap, with rotation and reflection: a
  corner 55 or 60 nm and 25 nm off, 60.4 or 65 nm, breaks or meets PFDSE, for
  field POLY and a gate; a core gate's POLY keeps both criteria; a resistor's
  parallel DIFF gap, DIFF corner and touching TAP report poly.9 alone; and in
  the whole deck a parallel 60 nm gap of field or gate POLY reports poly.4
  alone, the breaking corner PFDSE alone, POLY touching TAP poly.5 alone, or
  poly.9 for a resistor's and PFTSE for a core gate's, and a gate's tip 5 nm
  over a P+ tap outside N-well poly.12 alone. POLY 5 nm over an N+ tap in N-well
  reports none of these; the whole deck reads it as a varactor, whose rules hold
  it.
- `licon.14`: a poly licon must be at least 0.190 um from drawn diff and tap.
  Both active masks have 185/190 nm boundary fixtures. Overlap also reports this
  rule; the same fixture separately fails the published NPC gate and PDK contact
  checks.
- `licon.c1`: inside COREID, the corresponding clearance is 0.130 um. A fixture
  checks 125/130 nm on the core side and 185/190 nm outside it, so the periphery
  limit cannot reject a legal core cut.

The fixtures cover boundaries and topology according to each rule; there is no
fixed number per rule. In the NPC short-end merge fixture, NPC is legal while
the separate strips still break poly.9. Widening that gap isolates the forbidden
merge as npc.5 alone.

## Physical libraries

The test `sky130_fd_pr_test` runs the own and guideline decks separately on all
266 physical top cells of the pinned device library (290 cells including
children). Sixty-nine top cells have own or guideline findings, with every
marker pinned in `sky130_fd_pr_findings.txtpb`. These are findings under the
stated rule readings; they are not exemptions or suppressed outputs:

Selected cell/rule pairs are shown below; the findings file gives every cell,
place and explanation.

| Cell suffix after sky130_fd_pr\_\_ | Rule | Markers |
| -- | -- | -: |
| cap_vpp_11p5x11p7_l1m1m2m3m4_shieldpom5_x8 | m4.5a | 32 |
| cap_vpp_11p5x11p7_l1m1m2m3m4_shieldpom5_x9 | m4.5a | 32 |
| rf_aura_blocking | m1.3a | 8 |
| rf_nfet_01v8_hcM04W5p00L0p15 | m2.3a | 8 |
| rf_pfet_01v8_hcM04W5p00L0p15 | m2.3a | 8 |
| rf_npn_11v0_W1p00L1p00 | poly.12 | 1 |
| rf_pfet_20v0_withptap | poly.12 | 2 |
| rf_pfet_20v0_withptap | licon.16 | 2 |
| rf_pfet_20v0_withptap | difftap.8 | 2 |
| rf_nfet_01v8_hcM04W3p00L0p15 | x.1b | 4 |
| rf_nfet_01v8_mcM04W3p00L0p15 | x.1b | 4 |
| rf_pnp_05v5_W0p68L0p68 | x.1b | 13 |
| rf_test_coil1 | x.1b | 8 |
| rf_test_coil2 | x.1b | 8 |
| rf_test_coil3 | x.1b | 8 |
| rf_nfet_20v0_aup | difftap.10 | 1 |
| rf_nfet_20v0_noptap_iso | difftap.10 | 1 |
| rf_nfet_20v0_nvt_aup | difftap.10 | 1 |
| rf_nfet_20v0_nvt_noptap_iso | difftap.10 | 1 |
| rf_nfet_20v0_nvt_withptap | difftap.10 | 1 |
| rf_nfet_20v0_nvt_withptap_iso | difftap.10 | 1 |
| rf_nfet_20v0_withptap | difftap.10 | 1 |
| rf_nfet_20v0_withptap_iso | difftap.10 | 1 |
| rf_nfet_20v0_zvt_withptap | difftap.10 | 1 |
| rf_pfet_20v0_withptap | difftap.11 | 2 |
| cap_vpp_02p7x06p1_m1m2m3m4_shieldl1_fingercap | n/psd.9 | 2 |
| cap_vpp_02p7x11p1_m1m2m3m4_shieldl1_fingercap | n/psd.9 | 2 |
| cap_vpp_02p7x21p1_m1m2m3m4_shieldl1_fingercap | n/psd.9 | 2 |
| cap_vpp_02p7x41p1_m1m2m3m4_shieldl1_fingercap | n/psd.9 | 2 |
| cap_vpp_02p9x06p1_m1m2m3m4_shieldl1_fingercap2 | n/psd.9 | 2 |
| cap_vpp_05p9x05p9_m1m2m3m4_shieldl1_wafflecap | n/psd.9 | 4 |
| cap_vpp_11p3x11p3_m1m2m3m4_shieldl1_wafflecap | n/psd.9 | 4 |
| rf_npn_11v0_W1p00L1p00 | n/psd.6 | 4 |
| rf_npn_11v0_W1p00L1p00 | n/psd.9 | 1 |

The VPP cells have 0.300 um corner gaps where the first part of an attached
feature needs 0.400 um. For example the x8 marker joins (0.730, 1.230) to
(0.730, 0.930) um. The aura cell has a diagonal gap from (102.270, 99.845) to
(102.455, 99.965) um, about 0.221 um against 0.280 um. An RF NMOS example is
(1.750, 4.650) to (1.930, 4.650) um, 0.180 um against 0.280 um. These meet
ordinary spacing. The rule gives no RF or VPP exemption. The RF NPN's poly ring
overlaps tap outside nwell; its name is not the rule's exempt gated-NPN name.
The RF pFET's poly overlaps tap in HVI, which the rule's expression includes.
Neither is inside UHVI. All other own rules report zero on the library. The same
RF pFET has two uncontacted tap strips in HVI; they also break licon.16, whose
exemption is for UHVI. The RF NFET cells have off-grid met2 pin vertices; the RF
PNP and coil cells have off-grid text-purpose polygons. These purposes have no
PDK grid check, and the seal-ring exemption does not apply. The exact positions
are pinned in the library findings file. Nine RF NMOS cells have drawn N+ taps
only about 0.05 um inside N-well, below the 0.180 um enclosure. An RF PMOS cell
has P+ tap edges at the N-well boundary, below 0.130 um spacing. They have HVI,
not UHVI, so neither published exemption applies. These findings are recorded
without waivers. Twelve isolated RF pFET tops and one RF nFET top contain
N-wells without a licon on tap. `nwell.4` gives no RF-cell exemption; their
exact polygons and the standalone-cell context are recorded. Seven VPP cap
variants contain an unimplanted drawn P+ tap; the missing-implant rule has no
capacitor exemption. The RF NPN has one diff/tap butt where its drawn implant
stops before the shared edge. Its NPN name grants no exemption to the butt rule.
Its central active rectangle also lacks an implant. The published gated-NPN
exemption names a different cell, so n/psd.9 reports it.

The same ciel revision's `sky130_fd_sc_hd` archive was measured in an empty
scratch directory, outside the build's pinned inputs. Its archive SHA-256 is
`47ad968db10c1bd776ce1bff72f2f3103668b0a606e62f6f1d531d58d9646c79`. The expanded
deck was measured on all 442 physical top cells (446 cells including children).
It reported 472 markers in 453 cell/rule pairs across 435 tops. Of these, 435
markers in 431 pairs are `nwell.4` findings on standalone cells whose N-well
stripe has no contacted tap. An abutted row may merge those wells with a tapped
neighbour, so these isolated-cell findings do not prove a placed-row violation.
The rule has no per-cell exemption. Four off-grid vertices occur in `a2111oi_1`.
Thirteen sequential cells have drawn NPC margins below 0.100 um at poly licon
contacts; the 13 cell/rule pairs have 25 markers. Four tap-cell variants each
have a 0.1748 um2 NSDM and PSDM rectangle, below their 0.265 and 0.255 um2
minima. The exact cells and places are pinned in the standard-cell findings
file. These are findings in the PDK library: the drawn layers meet each rule's
context, and no rule exemption applies. No exemption was added.

`sky130_fd_sc_hd_test` reads the pinned `sky130_fd_sc_hd` archive; its expected
GDS hash is in `sky130_fd_sc_hd_findings.txtpb`. Both library tests run in the
normal suite, each with eight shards of sorted top cells dealt round-robin. They
pin the own and guideline decks' exact markers, including the absence of
findings on other cells, rather than require the PDK libraries to be clean. Each
shard verifies the complete GDS hash, top-cell count and findings inventory
before scanning its cells in isolated Python (`python3 -I`).

### Block GDS measurement

The pinned `//third_party/drc:check` binary checked every SKY130 block GDS
present in `bazel-bin` after the repository tests (28 distinct files). Every
configured deck reported zero violations on each layout. Thus each new own-deck
output has count zero in every row below. `n/psd.6` and `difftap.7` adds no
separate output because difftap.6 catches its butt offsets. The two authored
voltage-divider target pairs produce the same GDS but were each checked. Reports
are binary protos in the measurement's temporary output directory.

| Block GDS target | Count for each new rule |
| -- | -: |
| buffer | 0 |
| buffer/inverter_x3 | 0 |
| cdac | 0 |
| current_dac | 0 |
| current_mirror | 0 |
| current_mirror/length0p9 | 0 |
| current_mirror/length1p1 | 0 |
| current_mirror/ratio1 | 0 |
| current_mirror/width3p6 | 0 |
| current_mirror/width4p4 | 0 |
| dac_comparator | 0 |
| double_tail | 0 |
| double_tail/authored | 0 |
| inverter | 0 |
| miller_ota | 0 |
| mirror_bank | 0 |
| ota | 0 |
| ota/fast | 0 |
| ota/low_offset | 0 |
| power_switch | 0 |
| rc_lowpass | 0 |
| resistor_preamp | 0 |
| strongarm | 0 |
| strongarm/four_tracks | 0 |
| voltage_divider | 0 |
| voltage_divider/authored | 0 |
| voltage_divider/units2_2 | 0 |
| voltage_divider/units2_2_authored | 0 |

The three added rows have GDS artifacts in `bazel-bin`, although their direct
layout targets are not buildable: `dac_comparator` has no spec, while
`double_tail_authored` and `strongarm_four_tracks` leave Monte Carlo and
gradients unsimulated. Their existing artifacts were checked.
