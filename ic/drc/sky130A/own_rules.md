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

The fixtures cover boundaries and topology according to each rule;
there is no fixed number per rule. In the NPC short-end merge fixture,
NPC is legal while the separate strips still break poly.9. Widening
that gap isolates the forbidden merge as npc.5 alone.

## Physical libraries

The test `sky130_fd_pr_test` runs the own deck separately on all 266
physical top cells of the pinned device library (290 cells including
children). Five top cells have findings, with every marker pinned in
`sky130_fd_pr_findings.txtpb`. These are findings under the manual's
huge-metal reading; they are not exemptions or suppressed outputs:

| Cell suffix after sky130_fd_pr__ | Rule | Markers |
|---|---|---:|
| cap_vpp_11p5x11p7_l1m1m2m3m4_shieldpom5_x8 | m4.5a | 32 |
| cap_vpp_11p5x11p7_l1m1m2m3m4_shieldpom5_x9 | m4.5a | 32 |
| rf_aura_blocking | m1.3a | 8 |
| rf_nfet_01v8_hcM04W5p00L0p15 | m2.3a | 8 |
| rf_pfet_01v8_hcM04W5p00L0p15 | m2.3a | 8 |

The VPP cells have 0.300 um corner gaps where the first part of an
attached feature needs 0.400 um. For example the x8 marker joins
(0.730, 1.230) to (0.730, 0.930) um. The aura cell has a diagonal gap
from (102.270, 99.845) to (102.455, 99.965) um, about 0.221 um against
0.280 um. An RF NMOS example is (1.750, 4.650) to (1.930, 4.650) um,
0.180 um against 0.280 um. These meet ordinary spacing. The rule gives
no RF or VPP exemption. All other own rules report zero on the library.

The same ciel revision's `sky130_fd_sc_hd` archive was measured in an
empty scratch directory, outside the build's pinned inputs. Its archive
SHA-256 is
`47ad968db10c1bd776ce1bff72f2f3103668b0a606e62f6f1d531d58d9646c79`.
The own deck reported zero on all 442 physical top cells (446 cells
including children), for all 13 rules. No exemption was added.

`sky130_fd_sc_hd_test` is ready but tagged `manual`: integration must
add the `sky130_fd_sc_hd` archive at ciel/open_pdks revision
`f6eeac7dad085ffcc829ccfd721f7b4ce39edcf7` to the PDK pin, then remove
that tag. Its expected GDS hash is in `sky130_fd_sc_hd_findings.txtpb`.
Both library tests read the data in isolated Python (`python3 -I`).
