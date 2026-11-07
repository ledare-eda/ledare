# GF180MCU rule-gap checks

`own.drc` runs after the pinned `gf180mcu.drc` on variant D. Its
guideline readings now run in [their own deck](guideline_rules.md). Each
output uses the published GF rule ID and says it is the package's
coding. The rule ledger gives the pinned manual row, source code line,
selected geometry and remaining cases. These checks do not replace the
PDK deck. The fixtures are drawn with gdstk in `fixtures.py`; a bad
fixture names each own output it reaches and a meeting fixture passes
the rule decks.

The source reading used the GF design manual at
`de3240d7529a6970437ac3344820aaae7839f215` and the KLayout
rule decks in the pinned variant D PDK. The manual checkout was read
as external data under isolated Python.

## D10: antenna diode credit

ANT.16 Case (b) says "Connection to COMP is present" and credits
"COMP area directly connection that node". We read that literally:
every directly connected COMP polygon counts, including N taps and
resistor-marked COMP. Nwell area does not. Thin gates use MF=2;
thick gates and FuseTop use MF=15. The pinned `antenna.rb:25,35`
instead adds `area(nwell)` to its two diode COMP subsets. The own
deck uses `evaluate_nets` to measure each gate or plate and its
connected COMP at each process stage. `antenna.rb:55-85,102-114`
supplies the gate, contact, tap, well and metal paths. The own deck
excludes resistor-marked N taps from its net graph, as
`generic_layers.rb:188` does. Credited COMP
still includes resistor bodies. With no connected Nwell, its COMP
credit cannot be smaller than the deck's diode subsets, so the
early-stage skip is exact. The two deck results are compared so the
package emits only an over-limit ratio that the PDK does not report.
ANT.7 on this stack shares ANT.6's Metal5 output.

The manual places option B between "Top metal" and "Top metal-1"
(`drm_10_4_2.rst`). Pinned `options.rb:35` selects option B on five
metals; the configured descriptor uses Metal4 and FuseTop. At Via4 and
Metal5, `antenna.rb:425,431,479-485` joins Via4 both to Metal4 and
FuseTop. A Via4 under FuseTop lands on the top plate. The pinned LVS
derivation, `general_derivations.lvs:115-116`, splits
`via4.not(fusetop)` from `via4.and(fusetop)`. The own deck therefore
uses one Netter for the physical top and bottom nets and another for
the PDK's merged net. It subtracts the PDK ratio's markers from the
physical ratio's gate or FuseTop markers. Two simultaneous Netters
keep each extraction's hierarchical store alive for this comparison.
Flattening their results and extracting all stage graphs costs memory
and time; this is practical for blocks but heavy at chip scale.

`antenna.rb:323,375` also joins FuseTop at Via3 and Metal4. The own
graph does not mirror that premature join. It matters only with Via3
under FuseTop, which MIMTM.10 forbids on the bottom plate. A gate on
that bottom plate at the Via4 stage also needs a forbidden Via3, so
the legal ANT.12 case has no plate-short remainder. No own
ANT.15 check remains: MIMTM.10 forbids bottom-plate Via3, and
MIMTM.4 encloses top-plate Via4 in FuseTop. On the physical top node,
Via4 area cannot reach ANT.15's 20 times FuseTop limit. The PDK can
still emit a false positive through its plate short; the package
cannot retract that output.

`test_antenna_well_credit` breaks and meets all nine gate stages with
the N tap credited. `test_antenna_thin_junction_credit`,
`test_antenna_thick_gate_credit` and `test_antenna_mim_well_credit`
exercise MF=2 and MF=15, including contacted junction COMP.
`test_antenna_plate_short` breaks and meets the bottom-diode,
pooled-plate and gate cases. `test_antenna_wrong_plate_and_duplicate`
records the PDK's false positive and the package's exclusion.
`test_antenna_well_gate_exclusion` pins PDK equality at the limit;
`test_antenna_resistor_marked_tap` pins tap selection;
`test_antenna_res_marked_comp_credit` pins marked COMP credit with and
without a connected Nwell; `test_antenna_hierarchy` reaches one child
gate from parent metal.

## D4: partly coded PDK rules

D9 adds fixtures for compound and jogged outlines to the relevant
entries below. `test_pl4_partial_endcap` also keeps ordinary rectangular
Poly2 ends out of the PL.6 bend selector. `test_mslot1_via_keepout`
checks the 30 um slotting boundary on all five metals: a via can hide
an unslotted wide line from the PDK's second width opening, which the
package now reports. This is bug `gf180-mslot-via-width`. The ledger
retains the other PDK slotting cases.

- `DF.6_LV/MV`: a gate over a COMP end can evade the PDK's edge
  enclosure. `test_df6` uses both voltage classes, a transformed child
  and an interior-gate control.
  `test_df6_compound_gate` covers a merged orthogonal COMP gate under
  straight or split Poly2 with an unrelated Poly2 square.
  `test_df6_nonrectangular_poly` covers a joined finger, a contact
  landing and interconnect merged into the gate's Poly2. Slanted
  boundaries remain outside these fixtures. A 90 degree Poly2 bend
  inside COMP already breaks PL.6. The selector picks one gate-width
  direction per merged body, so it can read the perpendicular arm's
  legal end cap as an S/D side and duplicate the finding under DF.6.
- `DF.11`: the PDK checks the width of all COMP, not the short edge of
  a jogged NCOMP/PCOMP butt. `test_df11` puts the shared edge at 295
  and 300 nm, with a rotated child.
- `DF.13_LV/MV`: the PDK's octagonal halo admits active beyond the
  exact 20 or 15 um reach. The own deck tests Euclidean edge-pair
  distance for each candidate polygon. `test_df13` uses the exact
  16-12-20 and 12-9-15 triangles, a second off-axis LV pair,
  one 5 nm step beyond each, both orientations and a transformed
  child. The block scan found and
  removed a false positive caused by using edge-pair marker polygons
  in place of the selected active polygon.
- `PL.6`: the own selector considers bends of nonrectangular Poly2
  bodies that touch COMP, then excludes bends whose 100 nm square lies
  wholly inside it. `test_pl6` places a bend 5 nm inside a stepped
  COMP edge; `test_pl4_partial_endcap` keeps rectangular end caps with
  the PDK's PL.4 check.
- `NP.3a`, `NP.3c.I/II`, `PP.3a`, `PP.3c.I/II`: the PDK
  drops a whole implant when it touches a butted active junction. The
  own deck measures that implant to a separate opposite active and
  excludes the butted junction itself. `test_butted_implant_spaces`
  uses both implant polarities, Nwell classes, 80/160 nm limits and
  a rotated child. Other DNWELL subcases remain in the ledger.
  `test_pp3c_scope` confirms that Pplus wholly outside Nwell is
  outside PP.3c.II even when close to near-edge NCOMP.
- `NP.5d.I`, `PP.5d.II`: the PDK chooses the 0.43 um well-edge case
  from the COMP edge, while the manual names the implant edge.
  `test_implant_well_cases` places COMP 480 nm back and the implant
  within 430 nm, at 155 and 160 nm extension for both polarities.
- `SB.5a`: SAB-covered unrelated field Poly2 is excluded from the
  PDK's spacing input. `test_sb5a` keeps the two SAB shapes legal and
  checks 295/300 nm to the other Poly2 head.
- `SB.9`: enclosure misses a SAB width-side underhang. Poly2 heads
  beyond a SAB end belong to SB.10 and are excluded. `test_sb9`
  tests a 300 nm two-sided underhang, a legal extension and the
  zero-extension case already reported by the PDK's SB.10.
- `CO.2b`: the PDK skips a 4 by 4 core joined to narrower rows.
  `test_co2b` checks 275/280 nm and the plain array left to the PDK.
- `V1.2b` to `V4.2b`: projected spacing misses diagonal neighbours
  of via arrays. `test_via2b` exercises every via level, 250/255 nm
  components, a 265 nm control and child transforms. A legal 4 by 4
  array spans 1.82 um at the 260 nm pitch; the own selector starts
  there, below the PDK's 1.86 um threshold. The 357.1 nm diagonal
  detects a one-grid-step spacing threshold change. The PDK skips a
  cluster with a part narrower than 1.86 um over 1.86 um or more, which
  the own check takes as the PDK's projection limits, 1.86 to 1860 um;
  of such a cluster, it checks only the 4 by 4 cores, as CO.2b's.
  `test_via2b_narrow_clusters` checks an L of two-via arms with a 4 by 4
  block at its end or mid-arm, whose markers stay in the block, at
  260 nm and at the 360 nm control, and passes the L without a block and
  a ring of vias, which hold no core. A via within 0.40 um of an array is
  held to the array's vias, not to another such via:
  `test_via2b_narrow_neighbour` passes that L beside a 4 by 4 array,
  whose grown vias merge with its, and marks only the L's cut 250/255 nm
  off the array's corner.
- `MT.2b`: a large MetalTop plate stays wide despite a short stub.
  `test_mt2b` checks 595/600 nm, rotation, two stubbed plates and the
  plain PDK case. The Mn.2b-style morphological opening excludes
  narrow L, U and ring outlines whose boxes exceed 10 um. Oblique
  wide boundaries remain open.
  `test_mt2b_narrow_l_u_ring_outlines` pins those controls, and
  `test_mt2b_jogged_plate` covers a notched wide plate.
- `PRES.4`, `PRES.6`, `PRES.9a`: the PDK omits SAB-covered other
  Poly2, a width-side SAB underhang and a wholly absent RES_MK.
  `test_precision_resistor_gaps` checks 595/600 nm, underhang,
  unmarked and meeting strips, and a slanted straight strip. Resistor
  heads are left legal; branched bodies remain open.
  `test_pres6_slanted_strip` pins the projection missed by a box.
- `HRES.5`, `HRES.9`, `HRES.12a`: the PDK omits SAB-covered other
  Poly2, other Poly2 overlapping RESISTOR, a two-sided SAB
  underhang and a wholly absent RES_MK. `test_high_resistor_gaps`
  covers those and a meeting strip. One-sided underhang stays with
  the PDK.
- `MIMTM.10a/b`: the PDK restricts its Via3 check to FuseTop. The
  own deck checks Via3 on the joined Metal4 bottom plate outside
  FuseTop. `test_mimtm10` also checks the in-top PDK case.
- `BJT.LV`: a COMP inside DRC_BJT that overlaps Dualgate is held to
  the manual's LV BJT class. `test_bjt_voltage_class` checks one COMP,
  two COMP (already reported by the PDK's DF.3c_MV), and Dualgate
  on an empty marker margin, which passes.
  `test_bjt_lv_empty_marker_margin` pins that false positive.
- `Metal1_Dummy` and `Metal2_Dummy` acute-angle and off-grid outputs,
  plus `Metal3_Slot` through `Metal5_Slot` off-grid outputs, cover five
  GDS purposes omitted by the PDK helper. The slot angle rules stay
  with the PDK. `test_omitted_geometry_purposes` breaks and meets each.

## D7: dummy rows

- `DCF.8b` and `DCF.11b` are marked "For DRC". A RES_MK or NDMY
  polygon with both dimensions above 80 um needs an intervening dummy
  COMP row or contacted substrate tie between it and channel active.
  The package reads this within DCF.1a's 20 um fill reach. DCF.2a
  permits 3 um between adjacent dummy COMP squares, so a row can have
  gaps up to that size. `test_dcf_rows` and the review fixtures check
  the strict marker boundary, farther channels, a ring, an L leg,
  spaced squares and the 20 um boundary. Drawing a missing row remains
  outside the package's geometric check.
- `DCF.13` applies the same large-marker row reading to IND_MK and
  also flags dummy COMP under IND_MK. The descriptor cannot draw
  IND_MK today, but the package check covers incoming GDS that uses it.

## MIM fill exclusion reading

No MIM-only NDMY or PMNDMY coverage requirement was found in the
pinned manual. Chapter 13 lists MIM among inputs for dummy metal
*generation*. It makes NDMY an optional dummy COMP exclusion, and
PMNDMY an optional dummy Poly2 or metal exclusion. DE.1 says these
exclusions should be drawn only when necessary. The MIM section
requires FuseTop and CAP_MK for the device, which the PDK already
checks. No G16 MIM rule was added.

## MIMTM.12: the length marker

The manual asks for MIM_L_MK "to mark MIM capacitor's length" and gives
no figure; drm_16 says that LVS catches it, and the PDK deck codes no
MIMTM.12 (`mim_b.rb:151`: "Rule MIMTM.12 is not a DRC check"). The
option-B figure (`images/MIM2.png`) draws the marker along one whole
FuseTop edge, and both PDK MIM generators draw it 0.1 um deep inside
FuseTop along its edge at y = 0 (`draw_cap_mim.py`). The PDK's LVS
takes FuseTop for a capacitor only where it interacts with CAP_MK and
MIM_L_MK, less the area that EFUSE_MK and PLFUSE cover
(`mimcap_derivations.lvs:27-28`). The own deck takes that area out
too, and reports each part of FuseTop that remains, a top plate, with
no edge wholly on MIM_L_MK's edges. A fuse mark that touches a plate
exempts none of it; one over part of it leaves the rest held, which is
stricter than the LVS: it also takes a plate whose only marker is under
the covered part. The deck holds no depth, as the manual gives none,
and accepts a marker inside, outside, past the edge's ends or over the
whole plate. Which side is the length needs the circuit.
`test_mimtm12` meets the rule with those four and with the generators'
strip turned and mirrored, and breaks it with no marker, one 5 nm short
of the edge's end, one 5 nm off the edge and one across the middle; it
puts each fuse mark over a plate, touching it and over half of it.

## Physical libraries

The pinned `gf180mcu_fd_pr` archive has 11 GDS physical tops. The
rule-gap deck reports zero on all 11. `library_findings.txtpb` pins
every file hash and top; `library_test.py` reruns the deck.

The pin lacks the `gf180mcu_fd_sc_mcu7t5v0` and
`gf180mcu_fd_sc_mcu9t5v0` GDS. Their source submodules at
`43beb45e4d323a76239de436db2df6732e9a689b` and
`3781fd2951da6e3dc4600e52d997398a9463caeb` were measured
from separate scratch checkouts: 249 physical tops each. The final
rule-gap deck reports 3 `PP.5dii` markers. The guideline deck's
standard-cell findings are recorded separately in
`stdcell_findings.txtpb`. The `PP.5dii` markers are
in the 7t endcap and both filltie variants: Pplus extends 80 nm
beyond COMP while its edge is 400 nm from Nwell, under the literal
160 nm case. No exemption was found in the rule words.
`stdcell_findings.txtpb` pins each top's GDS hash, exact marker and
reason. `stdcell_test` passed on those scratch revisions and stays
tagged `manual` until their GDS enters the PDK pin.

[Block findings](block_findings.md) records all built GF layouts and
their own rule counts.
