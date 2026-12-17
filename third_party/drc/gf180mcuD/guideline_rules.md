<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# GF180MCU guideline readings

`guidelines.drc` is a separate KLayout deck. Each output says that it is advice
and whether a number comes from the manual or the package's reading. The ledger
records each guideline's purpose and remaining cases. The user decides whether
any advice gates a sign-off. When stacked cuts share a place, each relevant cut
or landing output can report it; summed category counts can exceed distinct
places.

- `PL.3b_LV/MV` checks the manual's 0.260/0.400 um spacing between gates on one
  connected COMP where the gate gap crosses COMP. The compound notch is checked;
  a field slot in a U is excluded. `test_pl3b` checks one grid step below and at
  both figures. PL.3a's 0.240 um mandatory case stays in the PDK deck.

- `SH.3`, `SH.4`, `SH.6` to `SH.9` read chapter 5's pictured shape preferences.
  `test_shape_figures` isolates shoulder, taper, loop, appendix and resistor
  kink. SH.3 reports a concave COMP corner under Poly2 or on its edge, as its
  figure's step lies under Poly2; the manual states no distance beyond the gate.
  `test_sh3_step_place` checks steps under the gate, on its edge, one grid step
  and 0.3 um past it, and between two gates of unequal width, and the edge and
  grid-step cases with the gate turned; a COMP end is outside the pictured case.
  `test_sh6` checks a 0.995/1.000 um U mouth and excludes a short boundary jog.
  SH.7 checks the pictured closed ring and its open U with a gate on each arm
  and the floor. SH.8 checks orthogonal contacted appendices with a 0.36 to 0.50
  um neck. The 0.36 um basis is the PDK's contact landing; 0.50 um is the
  package's upper cap. SH.9 checks width steps and incomplete contact columns on
  rectangular heads. Separate resistor heads need circuit context absent from
  GDS. All shape selectors exclude the seven published memory marks in the layer
  map; `test_sh3_sh4_sh6_memory_mark_exceptions` pins controls. The ledger
  retains visual forms outside the pictured selectors.

- `SH.5` reports the pictured Poly2 bend inside COMP. The manual also applies
  this advice to analog blocks, so every block is in scope. Its stated
  consequence is degraded speed and timing accuracy, recorded as electrical
  performance. `test_sh5_gate_bend` checks bends inside and outside COMP;
  `test_sh5_memory_mark_exceptions` checks every mark against the same unmarked
  bend.

- `DMF.1_Metal1` through `DMF.1_Metal5` report two or more same-handed square
  turns with facing parallel runs in both arms and no intervening same-layer
  metal. The parallel overlap must exceed the width of the corridor between the
  arms; a corner-only box overlap is insufficient. Two turning lines are the
  package's least bus; the manual pictures three equal-pitch lines. The new
  forms are two lines and individual corners of multi-turn wires. Touching
  rectangles already merged and unequal-pitch three-line buses already reported.
  The check does not prove endpoint alignment or net identity.
  `test_dmf1_bus_turns` checks the size edge,
  `test_dmf1_neighbours_and_unblocked_arms` checks clear opposite-handed lines,
  unrelated corner overlaps and a foreign line between the arms, and
  `test_dmf1_each_multi_turn_corner` checks U and Z buses.

  For K candidate turns and B same-layer bodies, the DMF.1 pair search costs
  O(K²·B), with a bounding-box prefilter on intervening bodies.

- `DFM.11` compares each adjacent pair of two or more jogged gates on
  rectangular COMP, including constant-width 45-degree jogs. Layouts b and c
  picture this form on one rectangular COMP. The package also reads the W1/W2
  sentence as comparing straight gate pairs across one stepped COMP, including
  Poly2 heads and both-edge steps, or one jogged pair across two separate COMPs.
  Both gate orientations are checked. A closer pair at the wider active region
  reports; equal spacing passes. No absolute figure is inferred.
  `test_dfm11_dense_gate_pair` and
  `test_dfm11_three_jogged_gates_and_orientation` check the pictured form.
  `test_dfm11_constant_width_jogs`, `test_dfm11_stepped_active_straight_gates`,
  `test_dfm11_stepped_heads_and_both_edges` and
  `test_dfm11_separate_comp_gate_pair` check the other forms.
  `test_dfm11_cmos_separate_comp_gate_pair` checks N and P regions with unequal
  widths and equal-gap controls. Branched gates and more than one width step
  lack a pictured W1/W2 pairing.

  The separate-COMP search costs O(C²·P) for C COMP bodies and P Poly2 shapes.
  Both searches are fine for blocks but heavy at chip scale.

- `DMF.5_Contact_Poly2` and `DMF.5_ViaN_MetalM` compare an end contact or via
  pad with its attached line 0.5 um beyond the cut. The manual gives no pad
  excess. The package chooses the PDK's cut enclosure on each side, 0.070 um for
  Poly2 contacts and 0.060 um for vias. The connected conductor must also stop
  within 0.150 um beyond the cut throughout a 1.000 um lateral corridor, a
  conservative package reading of the pictured terminal. The figure shows a
  narrow line; the pad check applies when the line is at most twice the cut
  width. Above that width, a centred cut already has more than 0.130 um metal
  beyond each edge of a 0.260 um Via1 cut, against the pictured pad's 0.060 um
  beyond the same cut edge. `test_dmf5` checks every via level, an offset pad,
  the 0.070 um contact boundary, rotations, a crossing-line control and both
  sides of the twice-cut-width boundary.

- `CO.6iii` and `V1.3iii` to `V4.4iii` use the manual's 0.120 um all-side metal
  enclosure for lower contact or via resistance variation. `guideline_test`
  checks 0.115 and 0.120 um on each side and via level. The check selects cuts
  already inside the metal; mandatory enclosure remains in the PDK deck.

- `DF.1b` checks a RES_MK-marked COMP resistor body at the published 0.300 um
  width. `LPW.Note1` checks a RES_MK-marked LVPWELL resistor body at the
  recommended 2.000 um width. `guideline_test` checks one grid step below and at
  both boundaries. Other resistor identification remains a partial ledger case.

- `DCF.9` needs RF-circuit intent, which GDS does not hold, so it has no deck
  output. The ESD finger widths, counts per pick-up ring, and total widths
  likewise have no stated direction for their recommended values; the ledger
  retains them without inventing bounds.

- The three ESD channel-length outputs select ESD_MK gates by Dualgate and
  implant, then read a rectangular gate's short side as channel length. Their
  stated minima are 0.300, 0.800 and 0.700 um for LV, HV NMOS and HV PMOS.
  `test_esd_gate_dimensions` checks each boundary.

- `DMF.3_Contact_COMP`, `DMF.3_Contact_Poly2`, and `DMF.3_Via1` through
  `DMF.3_Via4` read the two DFM figures and the chapter 7 redundancy advice as a
  single cut in one connected overlap of a lower and an upper conductor. It
  checks COMP or Poly2 contacts and all four via levels. `test_redundant_cuts`
  checks one and two cuts and a no-room control at each level. The GDS cannot
  establish the current path.

- `SH.1_COMP`, `SH.1_Poly2`, and `SH.1_Metal1` through `SH.1_Metal5` flag
  polygons with at least three non-orthogonal, non-45-degree edges as the
  package's reading of a circular or arch shape. The corresponding `SH.2_*`
  outputs flag corners below 90 degrees. Both exclude marked pre-tested
  inductors. The fixture checks a circle, an acute COMP triangle, a rectangular
  control and an IND_MK exemption. Lettering intent and other polygonal arcs
  remain review cases.

- `DFM.2_Metal1` through `DFM.2_Metal5` report two distinct straight parallel
  routed metal lines when both width and gap are at their mandatory minima over
  at least 1 um and when both outside edges have enough same-layer clearance to
  increase pitch by 0.005 um. Metal1 is 0.230/0.230 um; Metal2 to Metal4 are
  0.280/0.280 um, and variant D's MetalTop is 0.440/0.460 um. The fixture checks
  every level, blocked routing, an isolated stub, a same-polygon notch, and
  touching rectangles merged into lines or a notch. Whether the design can relax
  pitch remains for the block designer.

The standard-cell findings file records exact markers from 498 pinned GDS tops.
[Block findings](block_findings.md) records measured guideline outputs for block
GDS files. These are findings, not mandatory rule failures.
