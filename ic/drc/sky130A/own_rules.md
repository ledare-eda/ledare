# SKY130 gap checks

`own.drc` reads drawing masks, with a section per rule family. Both PDK
DRC decks and Magic's antenna check still run. No PDK deck is copied,
loaded by this deck, or changed. `sky130A.lydrc` was read as a reference;
it is not an input of a check.

The sources below are SkyWater's periphery tables and errors.csv,
and the pinned `sky130A.tech` and `sky130A_mr.drc`. Rule fixtures in
`own_test.py` draw their own GDS. Each breaking fixture has just its
intended own-rule output; each meeting fixture passes all four decks.
Additional covered-case fixtures require PDK errors and no own errors.

- `licon.9`: drawn PSDM, 0.110 um and no overlap, against poly licons
  outside RPM. Magic checks 0.235 um to P+ active instead. Only error
  places covered by that check stay with Magic. Tests cover 105/110 nm,
  Euclidean corners, touching, overlap, RPM, PDK coverage, rotations,
  reflection and child cells. Two-sided cases retain an independent
  PSDM pair on a contact whose other side already fails Magic's check.
- `licon.2c`: slotted contacts, 0.510 um, except parallel short edges
  (`licon.2b`). Neither running deck checks it. Slots are the fixed
  0.190 by 2.000 um rectangles. Tests cover 505/510 nm in both
  orientations and the 350 nm short-edge exception.
- `npc.5`: maximum 0.095 um NPC enclosure of slotted-contact poly.
  Neither running deck checks it. Adjacent short-end NPC is allowed to
  merge where the gap between the maximum enclosures is below npc.2's
  0.270 um. Tests cover 95/100 nm, both orientations and end merging,
  including 455/460 nm poly-end gaps at the strict merge cut-off.
- `poly.9`: 0.480 um between poly resistor strips, neighbouring
  strips included, by the manual's words. Magic holds these strips at
  0.210 um and already checks other poly and active at 0.480 um. The
  own deck fills the missing strip-to-strip intervals for generic,
  precision and mixed pairs. Magic holds mixed pairs at 0.400 um.
  Tests cover 475/480 nm, orientations and PDK-covered cases.
- `capm.10`: the PDK reference's `capm.and(X).edges.not(capm.edges)`
  for nwell, diff, tap, poly, li1, met1 and met2. No running deck checks
  it. This is the decks' reading one metal up, published N/A. Tests on
  every layer cover crossing, a shape inside the plate, full coverage,
  and touching, in a rotated and mirrored child.
- `capm.6`: rectangular plate length/width above 20. The figure is the
  criteria page's MiM_AR, not a periphery figure (published N/A).
  Neither running deck checks it. Tests cover 20 and one grid step
  longer, both orientations and a mirrored child.
- `m1.3a` and `m2.3a`: 0.280 um, and `m3.3c` and `m4.5a`: 0.400 um,
  from an attached huge-metal feature's first stated distance to metal
  beyond the huge halo. KLayout checks the huge boundary; Magic checks
  pairs inside its halo. The own deck fills the corner case between
  an attached feature and metal outside that halo, excluding ordinary
  spacing errors. The assumptions' HugeM minimum W and L is read as
  inclusive: 3.000 um is huge, 2.995 um is not. Both PDK decks use a
  strict opening that loses exactly 3.000 um. A 1 nm working grid keeps
  that boundary independent of the source DBU. Every layer tests those
  thresholds in 1 nm and 5 nm source units, the spacing boundary,
  rotated/reflected children, Euclidean corners, a same-polygon notch,
  a longer stub, the case Magic checks, and 45-degree metal.
- `n/psd.7`: 0.130 um from drawn implant to opposite-implant active.
  Neither running deck checks it. Shared diff/tap edges disappear from
  the merged active boundary. Tests cover 125/130 nm, both implant
  types on diff and tap, N-well context, rotation and reflection.
- `n/psd.8`: NSDM and PSDM both over a P+ tap outside N-well. KLayout
  checks overlap over diff only. Magic misses this tap case but catches
  the opposite implant on an N-well tap as `diff/tap.11`; the own deck
  leaves that case to Magic. Tests cover the missed case, the caught
  case, and meeting cases with and without N-well.
- `rpm.6`: drawn NSDM to RPM, 0.200 um and no overlap. Magic checks
  N+ active at 0.325 um instead; the own deck excludes those error places.
  Tests cover 195/200 nm, touching, overlap, child transforms, a
  45-degree implant and the case Magic checks. Two-sided cases retain
  a separate NSDM pair on an RPM whose other side fails Magic's check.
- `x.5`: each pin purpose must fit within its drawing purpose. Magic
  imports pins as drawing, so it cannot check this relationship.
  Fixtures put pins one grid step outside and inside drawn li, poly,
  met1 and met3, including a transformed child.
- `x.10`: no licon overlaps poly or diffusion resistor identification.
  A second slot inside an otherwise valid resistor body tests the gap;
  the original head remains valid in both cases.
- `capm.3`: a top plate without any met3 is missed by the PDK's
  interacting-plate checks. A complete plate and an unsupported plate
  test this missing case; partial overlaps stay with the PDK decks.
- `n/psd.10a` and `n/psd.10b`: minimum drawn implant areas are 0.265
  and 0.255 um2. A rectangle at the threshold and one 5 nm step below
  tests each mask without relying on Magic's derived implant proxies.
- `n/psd.11`: a drawn implant hole must have area at least 0.265 um2.
  Both implant masks have a hole at the threshold and one step below.
- `licon.1b` and `licon.1c`: a precision-resistor slot has an exact
  0.190 um width and 2.000 um length. Resistor-head context selects
  even a 0.500 um cut, excluding exact 0.170 um square contacts.
  Smaller and larger cuts exercise both exact dimensions; a narrow
  short cut exercises both outputs together.
- `licon.4`: a cut wholly without li or without poly, diff and tap is
  dropped by Magic. A poly contact with either conductor removed and
  a complete contact test those cases.
- `licon.18`: outside areaid.ce, NPC must cover every poly licon.
  Inside the core, KLayout's licon.6 owns the missing-NPC case.
- `licon.15`: NPC must enclose a poly licon by 0.100 um. The own deck
  checks 95/100 nm outside the core and the 45-to-100 nm core gap;
  a 40 nm core margin is left to KLayout's licon.6.
- `npc.4`: drawn NPC cannot overlap a gate and must be 0.090 um away.
  The gate is the poly/diff intersection; fixtures check 85/90 nm,
  overlap and a rotated child.
- `poly.12`: poly outside nwell, including HVI inside nwell, cannot
  overlap tap outside UHVI. The two named exempt device cells are
  filtered from the source even when nested below another top cell.
  A poly/tap overlap, a separate pair, both named child cells and an
  overlapping UHVI case are tested.
- `difftap.8`: Magic loses P+ diffusion wholly outside nwell by
  reading it as a tap. The own deck checks that missed case on drawn
  diff and PSDM, outside UHVI. Enclosed and UHVI controls pass all decks.
- `licon.16`: every tap and source diffusion abutting a tap in its well
  holds a licon, outside UHVI. Magic's check cannot fire. Tests remove
  each contact in turn and keep a fully contacted control. Uncontacted
  UHVI tap and source controls exercise both exemption branches.
- `licon.2b` and `licon.2d`: short ends of two slots need 0.350 um;
  a slot and square licon need 0.510 um. Tests use one 5 nm step below
  and the figure, both slot orientations, in a valid resistor head.
- `x.1b`: each input purpose absent from KLayout's grid declarations
  is checked at 5 nm outside areaid.sl. Tests include marker and pin
  purposes and an off-grid pin inside areaid.sl; a drawing-purpose
  error stays with KLayout.
- `x.3` and `x.3a`: nwell uses the general rule name; NSDM, PSDM,
  NPC, RPM and poly resistor ID use the 45-degree rule name. The check
  measures edge direction and leaves sharp corners to KLayout.
  Fixtures use slopes between legal corners and 45-degree controls.
- `rpm.1b`: Magic checks the 0.350 um minimum. The own deck checks
  widths above it on bodies below 0.520 um, the midpoint to the next
  0.690 um variant. The drawn geometry cannot identify a wider strip
  as the 0.350 um variant. Tests include 345, 350 and 355 nm widths.
- `rpm.1g`: each joined LI head on a 0.350 um high resistor holds one
  licon. A second cut beyond slot spacing checks terminal counting.
- `rpm.3`, `rpm.4` and `rpm.5`: the drawn resistor body must be
  enclosed by RPM, PSDM and NPC by 200, 110 and 95 nm respectively.
  Each has a fixture at the figure and one grid step below it.
- `n/psd.5a` and `n/psd.5b`: measure 120/125 nm drawn-implant
  margins around diffusion and tap, except at a shared edge. The
  diffusion cases include P+ diffusion inside UHVI. Both well
  contexts and transformed child cells are tested.
- `n/psd.9`: checks diffusion inside nwell and N+ tap there for a
  missing drawn implant, outside areaid.zr. Magic reports the tested
  missing-implant cases outside nwell; an unimplanted areaid.zr
  control is exempt. Partial coverage remains for
  named diffusion exemptions and other active-typing contexts.
- `difftap.4` and `difftap.5`: same-doped P+ tap in UHVI, abutting
  one or two P+ diffusions, has a 290 or 400 nm minimum length.
  Fixtures test each figure and one 5 nm step below it; Magic handles
  opposite-doped butts.
- `difftap.6`: a same-doped diff/tap boundary cannot continue past
  the shared edge. Flush, 5 nm and 125 nm offset cases are tested.
  The 125 nm case also meets `difftap.7`, but emits one marker.
  Opposite-doped `difftap.7` offsets from 125 to under 130 nm remain
  unverified. An implant short at a butt already fails Magic in both
  tested contexts, so `n/psd.6` emits no duplicate marker.
- `m2.3c`: a floating met2 net has no path to diffusion or tap
  through the conductive stack. Table C3 leaves `met2NotConnVia`
  undefined; the package reads it as a drawn met2 polygon with no
  lower via (68/44), regardless of upper via2. On a floating net,
  the B denominator uses met2 polygons touching more than two via2
  shapes. The check sums both ratios per net, then checks spacing
  at 140, 145 and 150 nm outside areaid.sc. A tap or diffusion path,
  the core marker, and a failed A or B ratio each suppress it. The
  145 nm recommendation is enforced as a rule.
- `poly.X.1`: seven pinned TT transistor models each have a full
  Cartesian grid of contiguous L and W bins, ending at 100 um in
  both dimensions. The own deck reads that upper bound on
  rectangular drawn gates, using poly edges for W and diffusion
  edges for L. Magic already checks the lower bounds, including
  the 350 nm low-Vt pFET L and 500 nm 5 V FET L. Tests cover
  100/100.005 um in both dimensions, rotated and reflected cells,
  pruned and core exemptions, and a named decap cell. This is the
  package's reading of model applicability, not the unpublished
  MRGA list. Other device classes and nonrectangular gates remain.

The fixtures cover boundaries and topology according to each rule;
there is no fixed number per rule. In the NPC short-end merge fixture,
NPC is legal while the separate strips still break poly.9. Widening
that gap isolates the forbidden merge as npc.5 alone.

## Physical libraries

The test `sky130_fd_pr_test` runs the own deck separately on all 266
physical top cells of the pinned device library (290 cells including
children). Thirteen top cells have findings, with every marker pinned in
`sky130_fd_pr_findings.txtpb`. These are findings under the manual's
huge-metal reading; they are not exemptions or suppressed outputs:

| Cell suffix after sky130_fd_pr__ | Rule | Markers |
|---|---|---:|
| cap_vpp_11p5x11p7_l1m1m2m3m4_shieldpom5_x8 | m4.5a | 32 |
| cap_vpp_11p5x11p7_l1m1m2m3m4_shieldpom5_x9 | m4.5a | 32 |
| rf_aura_blocking | m1.3a | 8 |
| rf_nfet_01v8_hcM04W5p00L0p15 | m2.3a | 8 |
| rf_pfet_01v8_hcM04W5p00L0p15 | m2.3a | 8 |
| rf_npn_11v0_W1p00L1p00 | poly.12 | 1 |
| rf_pfet_20v0_withptap | poly.12 | 2 |
| rf_pfet_20v0_withptap | licon.16 | 2 |
| rf_nfet_01v8_hcM04W3p00L0p15 | x.1b | 4 |
| rf_nfet_01v8_mcM04W3p00L0p15 | x.1b | 4 |
| rf_pnp_05v5_W0p68L0p68 | x.1b | 13 |
| rf_test_coil1 | x.1b | 8 |
| rf_test_coil2 | x.1b | 8 |
| rf_test_coil3 | x.1b | 8 |

The VPP cells have 0.300 um corner gaps where the first part of an
attached feature needs 0.400 um. For example the x8 marker joins
(0.730, 1.230) to (0.730, 0.930) um. The aura cell has a diagonal gap
from (102.270, 99.845) to (102.455, 99.965) um, about 0.221 um against
0.280 um. An RF NMOS example is (1.750, 4.650) to (1.930, 4.650) um,
0.180 um against 0.280 um. These meet ordinary spacing. The rule gives
no RF or VPP exemption. The RF NPN's poly ring overlaps tap outside
nwell; its name is not the rule's exempt gated-NPN name. The RF pFET's
poly overlaps tap in HVI, which the rule's expression includes. Neither
is inside UHVI. All other own rules report zero on the library.
The same RF pFET has two uncontacted tap strips in HVI; they also
break licon.16, whose exemption is for UHVI.
The RF NFET cells have off-grid met2 pin vertices; the RF PNP and coil
cells have off-grid text-purpose polygons. These purposes have no PDK
grid check, and the seal-ring exemption does not apply. The exact
positions are pinned in the library findings file.

The same ciel revision's `sky130_fd_sc_hd` archive was measured in an
empty scratch directory, outside the build's pinned inputs. Its archive
SHA-256 is
`47ad968db10c1bd776ce1bff72f2f3103668b0a606e62f6f1d531d58d9646c79`.
The expanded deck was measured on all 442 physical top cells (446
cells including children). It reported 37 markers in 22 cell/rule
pairs. Four off-grid vertices occur in `a2111oi_1`. Thirteen sequential
cells have drawn NPC margins below 0.100 um at poly licon contacts;
the 13 cell/rule pairs have 25 markers. Four tap-cell variants each
have a 0.1748 um2 NSDM and PSDM rectangle, below their 0.265 and
0.255 um2 minima. The exact cells and places are pinned in the
standard-cell findings file. These are findings in the PDK library:
the drawn layers meet each rule's context, and no rule exemption
applies. No exemption was added.

`sky130_fd_sc_hd_test` is tagged `manual`: integration must add the
`sky130_fd_sc_hd` archive at ciel/open_pdks revision
`f6eeac7dad085ffcc829ccfd721f7b4ce39edcf7` to the PDK pin, then remove
that tag. Its expected GDS hash is in `sky130_fd_sc_hd_findings.txtpb`.
Both library tests read the data in isolated Python (`python3 -I`).

### Block GDS measurement

The pinned `//ic/drc:check` binary checked every SKY130 block GDS
present in `bazel-bin` after the repository tests (28 distinct files).
Every configured deck reported zero violations on each layout. Thus each
new own-deck output has count zero in every row below. `n/psd.6` and
`difftap.7` add no separate output; the ledger records what remains
uncovered. The two authored voltage-divider target pairs produce the
same GDS but were each checked. Reports are binary protos in the
measurement's temporary output directory.

| Block GDS target | Count for each new rule |
|---|---:|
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

The three added rows have GDS artifacts in `bazel-bin`, although their
direct layout targets are not buildable: `dac_comparator` has no spec,
while `double_tail_authored` and `strongarm_four_tracks` leave Monte
Carlo and gradients unsimulated. Their existing artifacts were checked.
