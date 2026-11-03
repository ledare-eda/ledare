# GF180MCU guideline readings

`guidelines.drc` is a separate KLayout deck. Each output says that it is
advice and whether a number comes from the manual or the package's
reading. The ledger records each guideline's purpose and remaining
cases. The user decides whether any advice gates a sign-off.
When stacked cuts share a place, each relevant cut or landing output can
report it; summed category counts can exceed distinct places.

- `PL.3b_LV/MV` checks the manual's 0.260/0.400 um spacing between
  gates on one COMP. `test_pl3b` checks one grid step below and at
  both figures; PL.3a's 0.240 um mandatory case stays in the PDK deck.
- `SH.3`, `SH.4`, `SH.6` to `SH.9` read chapter 5's pictured shape
  preferences. `test_shape_figures` isolates shoulder, taper, loop,
  appendix and resistor kink. `test_sh6` checks a 0.995/1.000 um U
  mouth and excludes a short boundary jog. These selectors cover the
  stated pictured geometry, with the ledger retaining visual forms
  they cannot establish. SH.8 uses a 0.500 um appendix neck, the
  PDK's 0.360 um contact landing plus two 0.070 um enclosures. SH.9
  labels its broader concave-corner reading, including contact-free
  kinks. Gmcell excludes known memory-cell shapes.
- `DMF.5_Contact_Poly2` and `DMF.5_ViaN_MetalM` compare an end contact or
  via pad with its attached line 0.5 um beyond the cut. The manual gives
  no pad excess. The package chooses
  the PDK's cut enclosure on each side, 0.070 um for Poly2 contacts
  and 0.060 um for vias. The connected conductor must also stop within
  0.150 um beyond the cut throughout a 1.000 um lateral corridor, a
  conservative package reading of the pictured terminal.
  `test_dmf5` checks every via level, an offset
  pad, the 0.070 um contact boundary, rotations and a crossing-line control.
- `CO.6iii` and `V1.3iii` to `V4.4iii` use the manual's 0.120 um
  all-side metal enclosure for lower contact or via resistance
  variation. `guideline_test` checks 0.115 and 0.120 um on each side
  and via level. The check selects cuts already inside the metal;
  mandatory enclosure remains in the PDK deck.
- `DF.1b` checks a RES_MK-marked COMP resistor body at the published
  0.300 um width. `LPW.Note1` checks a RES_MK-marked LVPWELL resistor
  body at the recommended 2.000 um width. `guideline_test` checks one
  grid step below and at both boundaries. Other resistor identification
  remains a partial ledger case.
- `DCF.9` needs RF-circuit intent, which GDS does not hold, so it has no
  deck output. The ESD finger widths, counts per pick-up ring, and total
  widths likewise have no stated direction for their recommended values;
  the ledger retains them without inventing bounds.
- The three ESD channel-length outputs select ESD_MK gates by Dualgate
  and implant, then read a rectangular gate's short side as channel
  length. Their stated minima are 0.300, 0.800 and 0.700 um for LV,
  HV NMOS and HV PMOS. `test_esd_gate_dimensions` checks each boundary.
- `DMF.3_Contact_COMP`, `DMF.3_Contact_Poly2`, and `DMF.3_Via1` through
  `DMF.3_Via4` read the two DFM figures and the chapter 7 redundancy
  advice as a single cut in one connected overlap of a lower and an upper
  conductor. It checks COMP or Poly2 contacts and all four via levels.
  `test_redundant_cuts` checks one and two cuts and a no-room control
  at each level. The GDS cannot establish the current path.
- `SH.1_COMP`, `SH.1_Poly2`, and `SH.1_Metal1` through `SH.1_Metal5`
  flag polygons with at least three non-orthogonal, non-45-degree edges
  as the package's reading of a circular or arch shape. The corresponding
  `SH.2_*` outputs flag corners below 90 degrees. Both exclude marked
  pre-tested inductors. The fixture checks a circle, an acute COMP
  triangle, a rectangular control and an IND_MK exemption. Lettering
  intent and other polygonal arcs remain review cases.
- `DFM.2_Metal1` through `DFM.2_Metal5` report two distinct straight
  parallel routed metal lines
  when both width and gap are at their mandatory minima over at least
  1 um and when both outside edges have enough same-layer clearance
  to increase pitch by 0.005 um. Metal1 is 0.230/0.230 um, Metal2 to Metal4 0.280/0.280 um,
  and variant D's MetalTop is 0.440/0.460 um. The fixture checks every
  level, blocked routing, an isolated stub and a same-polygon notch.
  Whether the design can actually relax pitch remains for the block designer.

The standard-cell findings file records exact markers from 498 pinned
GDS tops. [Block findings](block_findings.md) records measured guideline
outputs for block GDS files. These are findings, not mandatory rule failures.
