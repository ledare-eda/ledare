# Routing integration status

The supported direction is Python that records a chosen physical construction:
named native terminals, straight wires, vias, paths, collectors, transformed
groups and local spatial orders. Expansion and metric lowering implement those
choices; expensive topology exploration belongs above them. Body structures,
including guard rings, remain device/placement work.

The original experiments and integration plan are preserved at
`b5873ab` (`t3/routing-research-checkpoint`), under
`ic/ledare/docs/proposals/layout_structure/integration.md`. Resume supported work
from this page and [routing.md](../routing.md), not the archived private adapters.

| Slice | Status and supported boundary |
|---|---|
| 1. Routing core (!105) | Typed constructions, graph expansion, explicit orders/transforms and metric lowering on placed terminals; physical regression fixtures on both PDKs |
| 2. Native placement (!106) | `Layout.place_rows` shares rows-owned device/body primitives and supplies named bindings with explicit orientation and minimum gaps |
| 3. First block (!107) | Current mirror uses authored routing by default, with a retained automatic comparison and [discrete qualification points](../../../blocks/current_mirror/qualification/README.md) |
| 4. Optional assistance and inspection (!108) | Validated net queries, actual row declarations, pure union-based geometric reports and a complete native-row example; no block default changes |
| 5. Mirror bank | Complete block-owned authored routing and public native placement; balanced crossing and surrounding collectors, with [full-spec qualification](../../../blocks/mirror_bank/qualification/README.md) |

Comparator adoption remains a follow-up using the same qualification discipline:
move construction into the block, replace private native reconstruction with
public placement, cover parameter variants, inspect geometry/area/parasitics, and run the unchanged spec. Do not
relax the comparator's restricted-library visibility to obtain a framework test.
The archived comparator experiment still failed selected SKY130 timing conditions
and did not cover Monte Carlo, gradients or delayed-clock qualification; it is
not evidence for making that candidate a default.

Baseline generation and a persistent routing schema can follow a concrete
consumer. Python source remains the author-facing artifact; inspection reports
and retained objects are useful without recovering arbitrary source structure.
