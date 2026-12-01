<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Bug report draft: hierarchical extraction counts a child-internal net's substrate capacitance twice

Status: draft, not filed. Found on 2026-11-21 while checking Ledare's extraction
of hierarchical layouts. Everything above "The report" is our own context; the
report itself names no file of ours and can be filed as it stands, once someone
has made the minimal layout that it offers to attach.

## Our context

- **Ledare isn't affected.** Production extraction flattens the GDS before Magic
  reads it (`ledare/layout/extraction.py`, `_flat`), as
  [decisions/verification.md](../../docs/internal/decisions/verification.md)
  decides. On the flattened layout, the extraction with resistor networks and
  the lumped one agree to five digits for every pair of nets on both PDKs.
- **What found it:** `ledare/layout/check_test.py`'s
  `test_hierarchical_layout_is_extracted_flat` took its reference from Magic's
  *hierarchical* lumped extraction. With the chain fixture of
  `ledare/tests/chain_fixture`, whose leaf has a net inside it (`x`, between two
  NMOS), the reference came out 4–11 % above production on `x`→`vss`. Commit
  3fc1a5aa4 makes the reference the flattened GDS's lumped extraction, restores
  the 0.1 % bound, and rewrites the decision's sentence that named the
  hierarchical extraction as the reference.
- **The probes** are in the Stick hierarchy thread's scratch directory,
  `scratch/stick_hierarchy/xcap/` (`probe.py`, `probe2.py`, `probe3.py`), run as
  `bazel run` targets on the fixture's built cells. Their outputs were in
  `/tmp/xcap/`, which won't survive a reboot; rerun `probe.py` to regenerate
  them.
- **Before filing:**
  - make the minimal layout below, two copies of a small cell with an internal
    diffusion net, standing close, and check that it reproduces on Magic's
    current master;
  - attach the GDS, the Tcl script and both `.ext` files;
  - drop this section.

## The report

### Summary

With hierarchical extraction, a net that lies wholly inside one child cell, and
so has no `merge` line in the parent's `.ext`, gets its capacitance to the
substrate counted again in the parent. The parent's `.ext` carries a positive
`cap` between the child's internal node and the substrate node for the area
where the children interact. The child's own `.ext` has already counted that
capacitance, and nothing subtracts it again. Ports aren't affected, since their
`merge` lines carry the area and perimeter adjustments that correct the
interaction area.

Magic 8.3.703, `extract all` then `ext2spice`, on sky130A and gf180mcuD, from
Ciel's `e7a6777d` releases of both PDKs.

### The layout

A parent places two instances of a two-NMOS stage side by side and close
together, the second mirrored, so that their extraction halos overlap. In each
stage, M1's drain drives M2's gate through a net `x`, an n-diffusion region and
a short metal column, which has no port and isn't connected to anything in the
parent. The stages share `vss`, a tap rail, which is also the substrate node.
The parent adds only metal tracks on m3 and m4 over the stages, and continues
the rails on m1.

### What we ran

```tcl
gds read chain.gds
load chain
extract do capacitance
extract do coupling
extract do resistance
extract all
ext2spice extresist off
ext2spice format ngspice
ext2spice scale off
ext2spice subcircuit top on
ext2spice cthresh 0
ext2spice -o chain.spice
```

For the reference, the same script was run on the same GDS flattened to one
cell, with every net labelled.

### What we see

`x`→`vss` on sky130A, in fF:

| Extraction | X1/x | X2/x |
| -- | -- | -- |
| Hierarchical | 1.12126 | 0.86899 |
| The stage cell extracted alone | 1.07663 | 0.81341 |
| The flattened GDS, lumped | 1.06572 | 0.77745 |
| The flattened GDS, with resistor networks | 1.06572 | 0.77745 |

On gf180mcuD, the hierarchical figures are 0.923 and 0.856 fF, and the flat ones
are 0.886 and 0.788 fF.

The hierarchical figure is exactly the child's own plus a `cap` record in the
parent's `.ext`:

```text
# stage (X1's cell), its own .ext
node "x" 1040 1076.63 -122 302 ndif ...
# stage (X2's cell), its own .ext
node "x" 644 813.414 -122 302 ndif ...
# chain, the parent's .ext
use stage_4ce75a921cdc X1 1 0 -294 0 1 25
use stage_0ba7ae7dead4 X2 -1 0 294 0 1 25
cap "X2/vss" "X1/x" 44.63
cap "X2/vss" "X2/x" 55.5757
merge "X1/vss" "X2/vss" -261.572 -799172 -5348 ...
```

That is 1076.63 + 44.63 = 1121.26 aF and 813.414 + 55.5757 = 868.99 aF. The flat
extraction says the interaction should *lower* `x`'s capacitance to the
substrate, by 11 aF and 36 aF, as the neighbouring cell shadows its edge.
Instead, the parent adds 45 aF and 56 aF.

### Why we think it's double counting, not real coupling

- **The parent's shapes don't cause it.** Removing the parent's own shapes, one
  layer at a time, leaves the two `cap` records unchanged. Only the children's
  interaction remains.
- **It grows with the interaction area.** With `extract halo 50`, `X1/x`→`vss`
  rises from 1.121 fF to 1.313 fF, while the flat value stays the same.
- **Ports are corrected.** `vss` itself, which the parent merges, gets negative
  adjustments on its `merge` line (`-261.572 -799172 -5348 …`), and its figures
  match the flat extraction. Only nets internal to a child, which have no
  `merge` line, are off.
- **It goes both ways on larger layouts.** On a comparator that places a
  StrongARM latch with three internal nets, the hierarchical extraction is +12.9
  % on one internal net's capacitance to the substrate and +7 % on another's. A
  net of the parent's own, `vdd`→`vss`, comes out 17 % low on sky130A and 48 %
  low on gf180mcuD. The flat extraction of the same layout is consistent with
  itself across lumped and resistor-network extraction.

### Expected

The parent's adjustment for a child-internal node's capacitance to the substrate
in the interaction area should be the difference between the interaction area's
extraction and the children's own contribution there, as it is for merged nodes.
Here that difference is −11 aF and −36 aF, not +45 aF and +56 aF. Equivalently,
the hierarchical result should match the flat one, as it does for ports.

### Where we'd look

The hierarchical adjustment of substrate area and perimeter capacitance for
nodes that the parent doesn't merge: the interaction-area subtree extraction
(`extract/ExtSubtree.c`) and the adjustments it writes (`extract/ExtHier.c`). It
seems to subtract the children's contributions only through `merge` records, so
a node that appears in no `merge` keeps the interaction area's full re-extracted
substrate capacitance as a `cap` to the substrate node. This is a reading of the
output, not of the code.

### Workaround

Flatten the layout before extracting. On a GDS flattened to one cell, the
figures agree across lumped and resistor-network extraction.

### Attachments to add

- `chain.gds`: the two-stage layout
- `extract.tcl`: the script above
- `chain.ext`, `stage_4ce75a921cdc.ext`, `stage_0ba7ae7dead4.ext`
- the flattened GDS, and its `.ext`, as the reference
