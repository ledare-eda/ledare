<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# SKY130 guideline readings

`guidelines.drc` runs independently of the mandatory PDK and package rule decks.
Its findings are advice; the user decides if any one gates sign-off. The ledger
lists each guideline's purpose and unchecked cases. When intruding layers
overlap, each layer's output reports its own intrusion; summed category counts
can exceed distinct places.

- `m2.3c` moved from the package rule deck. A floating met2 net has no path to
  diffusion or tap through the conductive stack. Table C3 leaves
  `met2NotConnVia` undefined; the package reads it as a drawn met2 polygon
  without lower via. Ratios are summed per net. The check finds spacing at or
  below 0.145 um outside areaid.sc. Existing `test_m23c` and
  `guideline_test.test_m23c` check 0.140/0.145/0.150 um, current paths, the core
  mark and the two area ratios.
- `x.18_mcon`, `x.18_via`, and `x.18_via2` through `x.18_via4` read an overlap
  between two conductor layers with one cut and actual polygon room for another
  as a candidate for redundancy. Core and standard-cell areas are exempt. The
  fixture checks one/two cuts, no room and the area exemption. Current-path
  intent still needs a user's review.
- `x.23f` reports a P+ tap crossing the substrate-cut boundary. The fixture
  checks crossing and contained tap geometry.
- The mandatory `poly.3` and `poly.9` outputs already hold the `POLYRCD` and
  `POLYRSPC` criteria, 0.330 um body width and 0.480 um spacing. No duplicate
  guideline markers are emitted. The mandatory width fixture includes a legal
  0.150 um wire attached to the resistor.
- `PRECISION_ROUTING_diff`, `PRECISION_ROUTING_tap`, and `PRECISION_ROUTING_m2`
  through `PRECISION_ROUTING_m5` report diffusion or upper metal over a marked
  precision resistor body. LI and Metal1 can be resistor terminals, which need
  connection intent; the fixture tests an upper-metal overlap and a separated
  control.

The [device-library findings](sky130_fd_pr_findings.txtpb),
[HD standard-cell findings](sky130_fd_sc_hd_findings.txtpb) and
[block findings](block_findings.md) record guideline markers separately from
mandatory rule findings.
