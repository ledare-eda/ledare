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
| 6. Double-tail adoption | Complete block-owned plain-pair default on both PDKs, with full-spec qualification and retained automatic/feedback comparisons |
| OTA construction and adoption | [Three complete generators](../../../blocks/ota/README.md#routing-alternatives) own the checkpoint routing on public native rows; compact M3 trunk is the default after full unchanged specs on both PDKs; all six nominal alternatives pass DRC/LVS, symmetry and area with geometry goldens |
| Voltage divider | Default authored M1 joints between placed resistor terminals, the first block without transistor rows, with native M1 pins; [qualification](../../../blocks/voltage_divider/qualification/README.md) |
| StrongARM adoption | The [routing picture](../../../blocks/strongarm/README.md#the-pictures-layout) is the default on both PDKs after the unchanged spec, DRC, LVS, symmetry and matching; the rows-engine layout is retained, with its own DRC, LVS, symmetry and golden tests, for the quad, the pair kept clear and the parameters' pins and crossings |

The [double-tail comparator](../../../blocks/double_tail/qualification/README.md)
now owns complete authored routing and uses it by default for its plain input
pair on both PDKs. Public native placement replaces private reconstruction.
Paired supplies, direct/reversed/balanced comparisons, physical tests, geometry
goldens and inspection are integrated. Full pre/post-layout qualification passes,
including Monte Carlo, gradients and delayed clocks; SKY130's 7/28 um PMOS sizing
resolves the old timing failure without changing the spec. The explicit input
quad still uses the retained automatic path and needs its own migration and
qualification at the new sizes before deleting that path.

The archived comparator's selected measurements were not full
qualification; the block's current qualification documents the new evidence.

Baseline generation and a persistent routing schema can follow a concrete
consumer. Python source remains the author-facing artifact; inspection reports
and retained objects are useful without recovering arbitrary source structure.
