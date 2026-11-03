# GF180MCU gap checks

`own.drc` runs after the pinned `gf180mcu.drc` on variant D. Each
output uses the published GF rule ID and says it is the package's
coding. The rule ledger gives the pinned manual row, source code line,
selected geometry and remaining cases. These checks do not replace the
PDK deck. The fixtures are drawn with gdstk in `fixtures.py`; a bad
fixture reaches only its named own output and a meeting fixture passes
both decks.

The source reading used the GF design manual at
`de3240d7529a6970437ac3344820aaae7839f215` and the KLayout
rule decks in the pinned variant D PDK. The manual checkout was read
as external data under isolated Python.

## D4: partly coded PDK rules

- `DF.6_LV/MV`: a rectangular ordinary gate over a COMP end can evade
  the PDK's edge enclosure. `test_df6` uses both voltage classes, a
  transformed child and an interior-gate control. Compound gates
  remain outside this selector.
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
- `PL.6`: the PDK requires a 100 nm square around a Poly2 bend to lie
  wholly inside COMP. `test_pl6` places a bend 5 nm inside a stepped
  COMP edge while other gate widths and end caps remain legal.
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
  components, a 265 nm control and child transforms. The
  357.1 nm diagonal detects a one-grid-step threshold change.
- `MT.2b`: a large MetalTop plate stays wide despite a short stub.
  `test_mt2b` checks 595/600 nm, rotation, two stubbed plates and the
  plain PDK case.
- `PRES.4`, `PRES.6`, `PRES.9a`: the PDK omits SAB-covered other
  Poly2, a width-side SAB underhang and a wholly absent RES_MK.
  `test_precision_resistor_gaps` checks 595/600 nm, underhang,
  unmarked and meeting strips. Resistor heads are left legal.
- `HRES.5`, `HRES.9`, `HRES.12a`: the PDK omits SAB-covered other
  Poly2, other Poly2 overlapping RESISTOR, a two-sided SAB
  underhang and a wholly absent RES_MK. `test_high_resistor_gaps`
  covers those and a meeting strip. One-sided underhang stays with
  the PDK.
- `MIMTM.10a/b`: the PDK restricts its Via3 check to FuseTop. The
  own deck checks Via3 on the joined Metal4 bottom plate outside
  FuseTop. `test_mimtm10` also checks the in-top PDK case.

## D7: selected guidelines and dummy rows

- `PL.3b_LV/MV` is a guideline for low active sheet resistance.
  `test_pl3b` checks two gates on one COMP at 255/260 nm and
  395/400 nm; PL.3a's 240 nm case stays with the PDK.
- `SH.3`, `SH.4`, `SH.6` to `SH.9` are chapter 5 shape
  guidelines. `test_shape_figures` isolates the shoulder, taper,
  loop, contact appendix and resistor kink; `test_sh6` checks a
  995/1000 nm U mouth. The own descriptions state that each figure
  is from the GF manual. These geometric readings do not claim to
  cover every visual form of the guideline. The SH.8 appendix neck
  threshold, 500 nm, is the PDK's 360 nm contact landing plus twice
  its 70 nm enclosure. A cut must lie wholly on the appendix, so a
  main-strip cut or one crossing the step is excluded. Gmcell covers
  each forbidden shape in the test. SH.9 uses a broader concave-corner
  proxy because its resistor-section figure gives no section boundary;
  the output and ledger say that contact-free kinks are included.
- The SH.6 selector requires both U walls to be at least as long as
  the mouth is wide. An earlier notch selector also marked 40 to
  70 nm boundary jogs in standard cells; `test_sh6` now rules those
  out with an independent step fixture.
- `DCF.8b` and `DCF.11b` are marked "For DRC". A RES_MK or NDMY
  polygon with both dimensions above 80 um needs an intervening
  dummy COMP row or contacted substrate tie before the nearest
  channel in each compass direction. `test_dcf_rows` checks both
  markers at 80.000/80.005 um, a tie and a transformed child.
  Distant channels and row continuity remain open cases.

## MIM fill exclusion reading

No MIM-only NDMY or PMNDMY coverage requirement was found in the
pinned manual. Chapter 13 lists MIM among inputs for dummy metal
*generation*. It makes NDMY an optional dummy COMP exclusion, and
PMNDMY an optional dummy Poly2 or metal exclusion. DE.1 says these
exclusions should be drawn only when necessary. The MIM section
requires FuseTop and CAP_MK for the device, which the PDK already
checks. No G16 MIM rule was added.

## Physical libraries

The pinned `gf180mcu_fd_pr` archive has 11 GDS physical tops. The
own deck reports zero on all 11. `library_findings.txtpb` pins every
file hash and top; `library_test.py` reruns the deck. A preliminary
SH.8 scan marked contacts beside holes in BJT COMP rings. SH.8 now
selects only exterior appendices, excluding hole borders and
main-strip cuts.

The pin lacks the `gf180mcu_fd_sc_mcu7t5v0` and
`gf180mcu_fd_sc_mcu9t5v0` GDS. Their source submodules at
`43beb45e4d323a76239de436db2df6732e9a689b` and
`3781fd2951da6e3dc4600e52d997398a9463caeb` were measured
from separate scratch checkouts: 249 physical tops each. The final
own deck reported 980 `PL.3b_MV`, 137 `SH.8`, 54 `SH.6`, and
3 `PP.5dii` markers. The first three are layout guidelines in the
cells. For SH.8, `dffnq_1` has cuts
at x 3.34-3.56, y 0.85-1.07 on a 0.36 um COMP branch. The
removed SH.8 markers included `and3_1`'s main-strip cut and an
`addf_1` cut crossing a small COMP step. The `PP.5dii` markers are
in the 7t endcap and both filltie variants: Pplus extends 80 nm
beyond COMP while its edge is 400 nm from Nwell, under the literal
160 nm case. No exemption was found in the rule words.
`stdcell_findings.txtpb` pins each top's GDS hash, exact marker and
reason. `stdcell_test` passed on those scratch revisions and stays
tagged `manual` until their GDS enters the PDK pin.

[Block findings](block_findings.md) records all built GF layouts and
their own rule counts.
