<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: PDKs and tools

Which PDKs, where they come from and how they are checked, what their corners
mean, how each answers what sign-off checks, Ledare's estimates of what they
don't publish, how the EDA tools are built and run, and type checking of scratch
code.

[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## PDKs

**A removed PDK descriptor field reserves its number and its name.** Early
removed fields in `pdk.proto` (`max_tap_distance_nm`, `electromigration` and
`Verification`'s DRC/extraction/LVS fields) reserved numbers alone because raw
C++ `TextFormat` silently skipped reserved names; `binary_proto` now strips
`reserved_name` entries before text-format parsing (`ForgetReservedNames` in
`tools/proto/binary_proto.cc`) so stale reserved field names fail to compile, as
Python's `text_format.Parse` also rejects them. Newly removed fields
(`Pdk.klayout_layer_properties`, `DeckRules.deck`) reserve both number and name
so neither can be reused silently or reappear in stale textprotos. *Rejected:*
reserving numbers alone on newly removed fields (allows the old name to be
reused later for an incompatible field); omitting `reserved` (breaks wire
compatibility). Block layout-choice parameters follow their separate deletion
rule in blocks.md, "A parameter that no layout of the block draws is deleted
from its proto, with no `reserved` entry".

**`pdk.proto` names no tool: `DeckRules` names a deck by its configuration ID
(`id`), `DrcDeck.Deck` lives in `drc_report.proto`, and layout views take their
`.lyp` file from `PdkInfo.layer_properties_file`.** `ledare/pdk/pdk.proto`
defines the tool-agnostic PDK descriptor format (proposals/done/pdk_packages.md,
"Acceptance"):

- `Pdk.klayout_layer_properties` (field 10) is removed and reserved by number
  and name; `_layout_view_impl` (`ledare/layout/layout.bzl`) passes
  `PdkInfo.layer_properties_file` directly via `--layer-properties`, matching
  `render` (`ledare/ledare.bzl`), and `layout_view` / `gds_view` drop
  `--pdk-root`.
- `DeckRules` removes `enum Deck` and `Deck deck = 1` (reserving both `1` and
  `"deck"`) and adds `string id = 3`, naming the deck by its ID in the DRC tool
  configuration (`drc.Deck.id`, such as `"klayout_drc"` or `"own"`).
- `enum Deck` (`DECK_UNSPECIFIED`, `MAGIC_DRC`, `KLAYOUT_DRC`, `MAGIC_ANTENNA`,
  `OWN`) moves into `DrcDeck` in `ledare/signoff/drc/drc_report.proto`, which
  already owns Ledare's DRC report format and drops its import of `pdk.proto`
  (and `ledare/toolbox/drc:adapter_rust` drops its dependency on
  `pdk_rust_proto`). `signoff_configs` (`ledare/signoff/configs.rs`) maps
  between `DeckRules.id` and `DrcDeck.Deck`. Keeping `DrcDeck.kind = 1` as the
  same enum preserves wire compatibility and keeps all compiled `DrcReport`
  binaries byte-identical.
- Comments in `pdk.proto` refer neutrally to "the extraction tool", "the LVS
  tool", and "the simulator". `SpiceGeometry` and `DiodeSpice` stay because
  SPICE is a netlist format, not a tool. *Rejected:* moving `enum Deck` into a
  proto under `ledare/toolbox/drc` (violates `ledare/lint/pdk_names.bzl`, which
  forbids non-test targets outside `ledare/toolbox/` from transitively depending
  on `//ledare/toolbox/...`, and `pdk.proto`, `signoff.proto`,
  `drc_report.proto`, `judge_config.proto`, `signoff/configs`, `judge`, and
  `table` are all framework targets); moving `DeckRules` with its tool-naming
  enum into another framework proto imported by `pdk.proto` (pulls DRC report
  types into `pdk_proto` and leaves `DeckRules` closed to `third_party/drc`'s
  runner set); replacing `DrcDeck.kind` in `drc_report.proto` with a string
  field too (breaks wire compatibility and rewrites every `*_drc_report.binpb`
  without removing any tool name from `pdk.proto`); reusing field number `1` on
  `DeckRules` with type `string` (invalid protobuf wire-type change).

**A descriptor holds the PDK's figures as the PDK states them; Ledare's own
figures are derived from them in `Tech`, never written into it.** A
recommendation that the PDK gives as a range is a percent of Ledare's reading
with its source (`relaxed_line_width_percent`, `relaxed_space_percent`, ...),
and `Tech` derives the figure that the layout draws from the PDK's least and
that percent, rounded up to the grid (`relaxed_width`, `relaxed_space`,
`relaxed_step_end`, ...), so that the least stays what every check of legality
reads. *Rejected:* writing Ledare's figure over the PDK's least (not the PDK's
number; a pair that a block opts out, or that a second cut needs, couldn't then
be drawn at the PDK's least).

**A MIM capacitor whose decks read its bottom plate grown from the drawn one
states how far it reaches, `plate_reach_nm`, and its space then holds the plate
so grown from every shape of its metal, the plate's own net's too.** GF180MCU's
MIMTM.1 holds 1.2 µm from its "virtual bottom plate", FuseTop sized 1.06 µm
within the Metal4 that touches FuseTop (35_MIM2_88.csv, note 1; mim_b.rb),
against all other Metal4, whatever its net: a pad on a leg of the plate's own
metal stands 1.2 µm from where the leg leaves that plate, 1.66 µm from the drawn
plate's edge, as a leg 0.44 µm long with its pad 1.2 µm past its foot is dirty
and one 0.46 µm long clean. gf180mcuD states 1,060 nm, sky130A nothing: its
capm.11 holds other nets' metal from the drawn plate, and a via3 landed on its
plate is clean. One figure serves every reader, the lowering's proof and the
rows that draw a capacitor's legs, and its presence says that the space holds
the plate's own net. *Rejected:* a flag that the space holds the plate's own net
(it measures from the drawn plate, which a leg shorter than the reach passes and
the deck fails); the rule's 1.06 µm written as a larger `space_nm` (it would
hold other nets' metal further from the drawn plate than the deck asks, and
still not from a leg).

**Seam-spacing extras, MIM bottom-plate forbidden cuts and latch-up rule
citations live in the PDK descriptor, never in production Rust tables or
diagnostic strings (proposals/done/pdk_packages.md, step 1 part 4).** Beyond
`LayoutRules.rules`, layer and cut figures, a PDK states cross-seam spacing
rules in `LayoutRules.seam_spaces` (with optional `when` marker layers and rule
citations, read by `ledare/layout/rows/seams.rs`), cuts refused on metal merged
with a MIM capacitor's bottom plate in `CapacitorLayout.forbidden_bottom_cuts`
(read by `ledare/layout/rows/instances.rs`), and the rule citation for marking
and stating forward-biased junctions in `LayoutRules.latchup_mark_source`
(required whenever `latchup_mark` is set, checked by `pdk_files_test.py`).
`latchup::unringed` cites `second_ring.source` (falling back to
`latchup_mark_source`, or neutral wording where the PDK gives neither), and the
voltage check copies `latchup_mark_source` onto `VoltagesReport` so
`voltages_reading.rs` and `voltages_words.rs` quote the PDK's own source without
loading the descriptor or naming a PDK. *Rejected:* folding `seam_spaces` into
`LayoutRules.rules` (`LayoutRules.rules` governs intra-cell drawing and lowering
and has no `when` marker scope, so merging them would alter layouts); keying
tables on `pdk.name` in Rust (silently drops rules for any renamed or new PDK
and violates the rule that non-test `ledare/` code names no PDK).

**A PDK's descriptor gives the length of a region between two gates that the
rows draw without a contact, `source_drain.uncontacted_nm`, and, where the PDK
publishes one, the widest source or drain without a contact,
`source_drain.widest_uncontacted_nm`: gf180mcuD's PL.3b, 260 nm, and no width;
sky130A's poly.2, 210 nm, and licon.12's 5.7 µm (step 2 of
proposals/done/uncontacted_stacks.md).** The rows draw such a region at the
length or as their heads need more (rows.md, "A row draws the shared regions
that its plan names without a contact, ..."), and the rule of which regions they
draw so keeps a region wider than the published width contacted (the proposal's
rule 7, its step 4's), so both are figures that a program which draws reads,
which the descriptor holds ("A sign-off answer is in a file that only its
readers load, ..." below); the placement's request carries the descriptor and
never the sign-off tool's configuration. gf180mcuD's length is PL.3b's "Poly2
Space on COMP for low active sheet resistivity", 0.26 µm for the 3.3 V devices
that the rows draw, a guideline that the package's deck checks (step 1 drew 0.24
µm and its DRC test failed on `PL.3b_LV`), rather than PL.2's 0.24 µm; sky130A's
is poly's space. sky130A's width is licon.12's "Max SD width without licon",
which its sign-off tool's configuration answers the contact coverage with too
(`diffusion_without_contact_nm`), the descriptor's copy and the configuration's
held equal by `signoff_tool_agreement_test`, which holds the PDK's own file's
figure, 0 where it answers unchecked, to the descriptor's, 0 where it gives
none; so gf180mcuD's estimate of 0.305 µm, which fills its configuration's
answer afterward, isn't held, and isn't in its descriptor, which holds only the
PDK's figures ("A descriptor holds the PDK's figures as the PDK states them;
..."). A descriptor without the length draws every region contacted, as every
descriptor did before it. No netlist reads either figure: the estimate before
layout gives two transistors in series an end region each, contacted or not (the
proposal's "LVS, parasitics and estimates"). Adding them reruns every block's
layout and its checks once, though nothing drawn changes
(proposals/framework_feedback.md, "An edit to a PDK's descriptor reruns every
block's layout checks"). *Rejected:* the rows reading the width from the
sign-off tool's configuration (no program that draws loads it, by the entry
cited); PL.2's 0.24 µm on gf180mcuD (20 nm less a node, against a guideline that
the deck enforces and whose cost below it nothing models); the width in the
descriptor alone (the contact coverage would read the descriptor, which every
layout and check reruns on); gf180mcuD's estimate as its descriptor's width (not
the PDK's figure, and the rows don't hold the contact coverage's estimate, whose
subject is a contacted region's feed: signoff.md, "Where the sources' and
drains' figure is Ledare's estimate, ...").

**Pre-layout `ad`/`as`/`pd`/`ps` for flared narrow fingers reads a class-scoped
`DeviceClass.flared_source_drain` (`FlaredSourceDrain`) descriptor bridge,
populated only for classes with qualified flared-contact row geometry and held
equal to `mos::flared_dimensions` by `source_drain_test.py`
([proposals/done/narrow_finger_contacts.md](../../proposals/done/narrow_finger_contacts.md)).**
As with `SourceDrain`'s `shared_nm` and `end_nm`, `ledare/toolbox/ngspice` stays
independent of `ledare/layout` by reading canonical default unbutted
source/drain geometry from the PDK descriptor (an explicit, test-enforced
exception to the derived-figure rule above). Because different device classes on
one PDK can have different poly-to-diffusion clearance rules (`PL.5a`/`PL.5b` =
`100 nm` for gf180mcuD LV `core` vs `PL.5a_MV`/`PL.5b_MV` = `300 nm` for MV
`thick_oxide`, which the rows draw under Dualgate), `FlaredSourceDrain`
(`width_nm`, `neck_nm`, `end_nm`, `shared_nm`) lives on `DeviceClass` rather
than globally on `SourceDrain`. `gf180mcuD` populates it on `core`
(`width_nm: 360, neck_nm: 110, end_nm: 470, shared_nm: 580`) and on
`thick_oxide`, of its class's view's `330 nm` neck
(`width_nm: 360, neck_nm: 330, end_nm: 690, shared_nm: 1020`), qualified by step
4 of proposals/done/mosfet_classes.md: `300 nm` `nfet_06v0`/`pfet_06v0` fingers,
ordinary and butted, pass the three decks, both LVS and extraction
(ledare/tests/thick_oxide_test's `narrow` and `narrow_butted`, and
`foundry_lvs_test`'s `inverter_thick_oxide_narrow` and its butted twin);
`sky130A` omits it on all classes since its `420 nm` minimum finger width needs
no flaring. `spice_writer.rs` resolves `m.cell` against `pdk.device_classes`,
validates that `flared_source_drain` is either absent/all-zero or a consistent
positive set (`width_nm > 0`, `neck_nm > 0`, `end_nm > neck_nm`,
`shared_nm > 2 * neck_nm`), and applies the dog-bone area and perimeter formula
only when `width < width_nm`, keeping pre-layout estimates independent of layout
statements (`pdk_files_test.py` and `spice_writer_tests.rs` enforce the
validation, and `source_drain_test.py` holds each drawable class's
`flared_source_drain` equal to `mos.flared_dimensions` of its class's view, and
a class that rows don't draw, or whose least finger fits a contact column, to
omit it). *Rejected:* placing flared fields globally on `SourceDrain` (would
apply core's `110 nm` neck to `300 nm` `thick_oxide` devices, which take
Dualgate's `330 nm`); depending on `ledare/layout` from `ledare/toolbox/ngspice`
(couples schematic netlisting to the layout crate); re-deriving flared geometry
inside `spice_writer.rs` from `LayoutRules` (duplicates `mos.rs` rules and risks
silent drift).

**A PDK's descriptor describes each MOSFET marker layer once
(`LayoutRules.mos_markers`) and names the markers over each MOSFET class that
rows draw (`LayoutRules.mos_classes`), `core`'s entry naming none, and the rules
under a set of markers are a view of the layout rules (steps 1 and 3 of
proposals/done/mosfet_classes.md).** A marker gives how far it reaches past the
diffusion, taps and poly under it, its least space by layer to what stands
outside it, and the figures of the rows' layers and pairs that differ under it.
The figures are the marker's and not the class's, as the PDKs state them and the
decks read them. So a class of two markers, as gf180mcuD's 5 V devices would be
(Dualgate with V5_XTOR), repeats none of another class's figures, and `finish`,
which sees flat shapes and no class, reads the markers over a shape.
`Tech::under` gives the view under a set of markers, the largest figure where
two of them change one, and `Tech::of_class` the view of a class's entry. A view
is built where it is needed and never stored, so the layout's rule lookups read
the `Tech` that they are handed, unchanged. `Tech::marker_space` gives a
marker's space to a layer outside it by the layer's GDS layer. Between two
marker layers it gives what either states of the other, and otherwise the larger
of their least spaces. Where the PDK gives no space outside a marker to a layer
that a band's contributors are on, the descriptor states Ledare's own, citing no
rule, so that no neighbour's gate or well touches a band and becomes the band's
to the deck. `Tech` is built from every descriptor that a placement or a
lowering reads, and refuses:

- an entry for a class that the descriptor lacks, a class with two entries, and
  two entries of one set of markers;
- an entry naming a marker that the markers' list lacks;
- a marker layer without a GDS pair of its own, or one that anything else of the
  descriptor draws;
- a marker's least space of 0, and a missing outside space to diffusion, taps or
  poly (and to n-wells, with `own_wells`: below);
- any figure that no reader holds under a view. A marker may change the widths
  and spaces of diffusion, taps and poly (and the space between diffusion and
  taps), poly's space to diffusion and taps and its extension past diffusion,
  n-wells' space and their enclosure of and space to diffusion and taps, and the
  length of a region without a contact. It may change nothing of a metal, a cut,
  an implant or an n-well's width.

Two tests hold the figures. `//ledare/layout:mos_markers_ledger_test` holds
gf180mcuD's `dualgate` marker to the DRC package's ledger both ways: each
override figure matches the ledger's 5 V/6 V column and is no less than the
base's, the marker's own cited Dualgate rules (DV.2, DV.3, DV.5, DV.6 and DV.8)
match their single-column ledger entries, Ledare's uncited outside spaces to
poly and n-wells are checked separately against DV.3's figure, and each covered
ledger rule whose 6 V figure differs is in exactly one list (in the marker, held
elsewhere with what holds it, or met by no frame).
`//ledare/layout:marker_figures_inventory_test` lists, per PDK, the modules that
read a figure that some marker changes, each with the view it takes, and fails
on a new reader. The rows' refusal and the ledger's `drawable_classes` read one
predicate (`tech::draws_mos_class_entry`): every class with an entry.
*Rejected:* the class as an argument of each of the roughly 150 rule lookups (a
wrong or default class reads a legal but wrong figure); a second `LayoutRules`
per class (it repeats the metals, the cuts and every single-column rule, which
then drift); the column from geometry everywhere, as the decks read it (the rows
choose their pitches before any marker is drawn); `core` left implicit (it keeps
a class's name in the rows' and the ledger's code); a class's figures on its
entry with a marker per class (a 5 V class would repeat the 6 V figures, and
`finish` can't tell a class from flat shapes); a marker's outside spaces as pair
rules of `LayoutRules.rules` (a pair rule holds between a band and its own
contents); admitting a class as soon as its entry exists (it would be drawn
without its marker, as the wrong device).

**gf180mcuD draws Dualgate (55/0) as the marker of its `thick_oxide` class, at
the design manual's 5 V/6 V figures, and the rules index answers each rule that
rests on Dualgate by what it still needs (step 4 of
proposals/done/mosfet_classes.md).** The descriptor's `dualgate` layer (DV.5's
width, DV.2's space), its `mos_markers` entry (DV.6's and DV.8's enclosures,
DV.3's space to diffusion and taps outside it and Ledare's 0.24 um to poly and
n-wells, the MV figures of DF.1a, DF.3a, PL.1, NW.2b, PL.5, DF.4c/DF.16 and
DF.4d/DF.17, PL.3b's 0.40 um, and DV.9's own wells) and `thick_oxide`'s entry
land with the index's answers, which `rules_test` holds: an answer that rested
on Dualgate and another absent feature (ESD_MK, LDMOS_XTOR, MVSD, MVPSD, DNWELL,
NAT, ESD, LVS_Source, V5_XTOR, MOS_CAP_MK, WELL_DIODE_MK) names that one alone;
DV.4, a definition, asks nothing (`no_requirement`); the truth table's 6 V NMOS
and PMOS, its 5 V/6 V-area HRS and diodes, and 7.6's "all 5V/6V device area
covered" are Ledare's LVS's (`has_check: "lvs"`), which `foundry_lvs_test`
holds: both LVS match the thick-oxide inverter and refuse it without its band,
and refuse a core inverter, an HRS, as the deck reads it at each of its POLY_RES
options, and both diodes under one, Magic extracting the 6 V cells there as the
deck does, its 1K HRS for the deck's 2K and 3K, which Magic has no cell of; the
appendix's DV.4, the definition again, asks nothing either; and 14.3.4's
guidelines without a figure, which no frame placement maximises, are unchecked,
with why. *Rejected:* the layer before its drawing (the ledger's answers would
name a band that nothing draws); has_check on the passives of the 5 V/6 V area
without the fixtures that show Magic tells them apart.

**A MOSFET marker gives a space outside it to n-wells only where it keeps its
PMOS in wells of their own (`own_wells`), and a well's figures are the largest
of its rows' views' (proposals/done/mosfet_classes.md, "Step 6 design").**
`Tech` requires a marker's outside spaces to diffusion, taps and poly, and to
n-wells where it has `own_wells`, refusing one without as "{pdk}'s MOSFET marker
{m} keeps its PMOS in wells of their own (own_wells), so it must give a positive
outside space for nwell". A marker without `own_wells`, as SKY130's low- and
high-threshold markers would be, shares wells with `core`, and gives such a
space only where its deck asks one; a well shared with a run's rows crosses its
band. `Tech::under` puts a marker's figure in place of the base one, and `Tech`
admits a marker's figure below the base, so wherever the rows take the larger of
several views (two neighbouring rows, a connected well's rows, two facing shapes
of two frames) they read each figure under each distinct view and take the
largest, never the view under the union of the markers. lvtn.10, an LVTN inside
an n-well 0.38 um within its edges, is a rule between a band and the well that
holds it, which the format doesn't describe; the SKY130 step adds it with its
reader before sky130A's descriptor names `lvtn`. *Rejected:* a space to n-wells
required of every marker (SKY130's markers have none to give).

**Devices by role.** Blocks ask the PDK for a device class (`core`,
`thick_oxide`, ...; `pdk.device_class`) instead of naming its cells, so that one
generator serves every PDK. Escape hatch: a block may use a PDK-specific cell by
name, and then supports only that PDK.

**PDK selection per target, not a global flag.** A block supports the PDKs that
its parameter files are keyed by (`ledare_block`'s `parameters_files`), and each
has targets of its own, so one `bazel test //...` checks every supported PDK and
caches each one's results independently. *Rejected:* a global PDK flag (a build
would check one PDK only).

**A PDK is a `ledare_pdk` target in `pdks/<pdk>` (under Apache-2.0) returning
`PdkInfo`; blocks receive their project's PDK table via `pdks = PDKS` and keep
short names everywhere else (proposals/done/pdk_packages.md, step 1).** Each PDK
exposes its compiled descriptor, sign-off file, models, answers, estimates,
installed tree, and guideline check/matching-rule lists through `PdkInfo`
(`ledare/pdk.bzl`). `pdk_name` must match `[A-Za-z][A-Za-z0-9_-]*` — allowing
hyphens such as `ihp-sg13g2` while refusing path segments, leading digits or
hyphens, spaces, and `|` separators (`proposals/done/pdk_packages.md`, decision
28, 2026-12-04) — enforced at analysis in `ledare/pdk.bzl` and at execution in
`ledare/pdk/validate_pdk_name.rs`. A validation action (`LedareValidatePdkName`,
wired into `_validation` and forwarded through `_facts` and `_block`) holds
`pdk_name` equal to the descriptor's own `name` field. A block's `ledare_block`
takes `pdks = PDKS` (`attr.string_keyed_label_dict`), forwards only
`{pdk: pdks[pdk] for pdk in processes}` to `_facts` (so unused PDKs in a shared
table are never fetched) alongside `known_pdks` (all keys of `pdks`), and
carries the `PdkInfo` map on `_FactsInfo`/`PdkSetInfo` and `LedareBlockInfo`.
Variants (`ledare_variant`) and sweeps (`ledare_sweep`) inherit their `PdkInfo`
map from their base block's `<base>_facts` without restating `pdks` (unfinished
and no-spec blocks alias `<name>_library_facts` to `<name>_facts`; hand-written
block aliases declare `<alias>_facts`). `_block` and `_sweep_estimates` verify
at analysis that a variant's or sweep's facts map each PDK to the same
`ledare_pdk` label as the actual base block's `LedareBlockInfo.pdks`, so a
miswired `<alias>_facts` cannot silently switch a variant's or sweep's PDK while
keeping early facts dependencies acyclic. `_block` also checks at analysis that
every placed child maps each shared short PDK name to the same `ledare_pdk`
label as its parent, while shared `ledare_exceptions` files validate guideline
declines and estimates against each reader's own `PdkInfo` per `(reader, pdk)`.
A shared file's extraction reads each reader's facts as wired, so in a build
that analyses a valid block but not a variant that shares its file, a variant
whose `<alias>_facts` is miswired has its entries validated against the miswired
PDK. That can't make a wrong result pass: the extraction's outputs for each
reader hold that reader's own entries alone, and the variant's own targets
refuse the miswiring at analysis, in every build of the variant and in
`bazel test //...`. Checking it in the extraction itself would need each
variant's facts to depend on its base block, whose `LedareBlockInfo` depends on
the shared extraction: a cycle. `LedareValuesInfo` records its process so
passing another process's `ledare_values` file under a key is refused at
analysis. *Rejected:* keying dicts by Bazel labels (breaks target naming and
`ledare_values` keys); passing a Starlark struct dict to `ledare_block`
(impossible on symbolic macros, whose attributes are typed).

**Programs receive a PDK's files through a compiled `ledare.PdkManifest`
(`ledare/pdk/manifest.proto`) written from `PdkInfo`, never by looking up a PDK
by name in runfiles; standalone programs are bound to a PDK in its package, and
tests load real PDKs through the `testonly` helper `//ledare/pdk:testing`
(proposals/done/pdk_packages.md, step 1 part 2).** `ledare_pdk` compiles two
binary manifests from `PdkInfo`: `PdkInfo.manifest` (`EXEC_PATH`, holding Bazel
exec paths) for build actions (`LedareBlockUnderTest`, `LedareMatchingOrigins`,
`LedareLayoutRender`, `LedareFill`, `LedareFillMirrored`, `LedareSignoff`,
`LedareCircuitSignoff`, `LedareLvs`, `LedareExtract`), and
`PdkInfo.runfiles_manifest` (`RLOCATION_PATH`, holding Bazel rlocation paths)
for tests and runnable programs (`children_test`, `layout_golden_test`,
`answers_reading`, block characterization/inspection tools, and PDK-bound
standalone renderers). Both the Python (`ledare/pdk/pdk.py`) and Rust
(`ledare/pdk/manifest.rs`) readers resolve `EXEC_PATH` manifests strictly
relative to the current working directory (the build action's execution root or
sandbox) with no canonicalization, no execution-root search, and no fallback; an
`EXEC_PATH` manifest is for the build action that declared its inputs and
nothing else. Standalone rendering gets its PDK from runfiles through
`ledare_pdk_render` (`ledare/pdk.bzl`), declared in each PDK's package (such as
`//pdks/sky130A:render` and `//pdks/gf180mcuD:render`, or
`@ledare//pdks/<pdk>:render` from a downstream module): its wrapper, a short
POSIX shell program of Ledare's own that tries `$RUNFILES_DIR` first and falls
back to `$0.runfiles` when `$RUNFILES_DIR` is unset or stale, failing only when
neither holds both the renderer and the manifest, invokes
`//ledare/view/layout:render` with `--pdk-manifest` bound to the PDK's
`RLOCATION_PATH` manifest (which `render.py` refuses to accept more than once,
so callers cannot override the bound PDK, while keeping `--layer-properties` for
per-invocation `.lyp` overrides), and carries only the renderer's own runfiles,
the PDK's runfiles manifest, its descriptor, and its KLayout `.lyp` file—never
simulator models, model bins, sign-off catalogues, or estimates. Because
`rules_python`'s launcher requires a runfiles directory for all of Ledare's
Python programs, manifest-only launches (such as `--enable_runfiles=no`) are
unsupported and the wrapper fails with a clear error if no runfiles directory is
found. `PdkManifest` records the PDK's `layer_properties` (`.lyp`) path from
`ledare_pdk`'s `layer_properties` in both `EXEC_PATH` and `RLOCATION_PATH`
forms, and `render.py` resolves it through the manifest
(`pdk.layer_properties_path`) rather than beside `PDK_ROOT`, so the PNG
renderer, the block's `_render` and the bound one, finds no `.lyp` file relative
to the root marker. The layout views (`_layout_view_impl` in
`ledare/layout/layout.bzl`) likewise take `PdkInfo.layer_properties_file`
directly via `--layer-properties` rather than `PDK_ROOT` and a descriptor field.
`ledare_pdk`'s `DefaultInfo` carries only the compiled descriptor in its `files`
and `default_runfiles` (keeping installed trees and models out of default
runfiles), while `OutputGroupInfo` exposes `descriptor`, `manifest`, and
`runfiles_manifest` (`//pdks/<pdk>:descriptor`, `:manifest`,
`:runfiles_manifest`). Each manifest records file paths alone—never file
contents—so editing one PDK file neither rewrites the manifest nor invalidates
actions that do not declare that file as an input; every rule declares only the
`PdkInfo` files its action reads. As a step-1 departure from the proposal's
per-block-and-PDK manifest, `ledare_pdk` writes one manifest per PDK because the
check list, check configurations and tools do not move onto `PdkInfo` until
steps 2 to 4; block-specific files (such as answers compiled for a variant's
chosen estimates) stay separate explicit arguments rather than fields on
`PdkManifest` (so `PdkManifest` intentionally has no `answers` map that could
mislead a reader about variant-specific estimates), and a per-block-and-PDK
manifest arrives in step 2. `pdk.load(name)` and by-name path construction are
removed from production Python and Rust (`pdk.py`, `signoff.py`, `estimates.py`,
`stress_estimates.py`, `model_bins.py`, `compile_rust.py`, `answers_reading`,
`fill_program`, `fill_mirrored_program`, `extract_program`, `lvs_program`,
`signoff`), Python CLI parsers moved to `--pdk-manifest` set
`allow_abbrev=False` so a stale `--pdk=<name>` fails as unrecognized, and
`_spec_check_report`'s `block_under_test` no longer calls `estimates_of` at
loading time—it reads mismatch and stress estimates from `PdkInfo` at analysis.
Tests that exercise real PDKs call `ledare.pdk.testing.load(name)`
(`//ledare/pdk:testing`, `testonly = True`), which resolves the PDK's
`runfiles_manifest` through a generated `PdkCatalog` built from `PdkInfo`; each
`pdks/<pdk>:test_library` stays minimal (`:descriptor` and `:runfiles_manifest`
only) so lightweight tests do not pull in models or installed trees. *Rejected:*
using `EXEC_PATH` manifests under `bazel run` or finding the execution root from
the manifest's canonicalized location (via a `manifest_exec_path` field, a
`"bazel-out"` search, or `BUILD_WORKING_DIRECTORY`): inside a sandbox,
canonicalizing the manifest follows its input link out to the real execution
root and reads undeclared inputs (failing remotely or leaving cached outputs
stale), and outside a build action the execution root's symlinks to external
repositories do not survive subsequent `bazel run` builds that do not depend on
them; embedding file contents in the manifest (would invalidate unrelated
actions on any PDK edit); keeping `pdk.load(name)` in production code (couples
`ledare/` to `ledare/pdk/<name>.*` paths); carrying PDK-level `answers` in
`PdkManifest` (variants can decline or override estimates differently, so
answers are block-specific and passed directly); bundling every PDK file into
`test_library` (bloats lightweight unit tests and breaks minimal-sandbox tests,
as the deck compiler's extension's test that it carried no cells' devices was
until step 6); carrying every file named by `PdkManifest` in
`ledare_pdk_render`'s runfiles (copies simulator model trees and runs model-bin
extraction for a layout-only command); resolving `.lyp` relative to `PDK_ROOT`
in `render.py` (fails under `RUNFILES_MANIFEST_FILE` when a PDK's `PDK_ROOT`
marker is generated under `bazel-out` while its `.lyp` is a checked-in source
file in another directory).

**Ledare's non-test code names no PDK or PDK package, and only `testonly`
targets of `ledare` may depend on a PDK package, or, outside `ledare/toolbox`,
on the toolbox (approved by the user, 2026-11-05; extended in
proposals/done/pdk_packages.md, step 1 parts 3 and 4, and step 2's 2.13).** Each
PDK is a package of its own under `pdks/<pdk>/` (Apache-2.0) holding its
descriptor, sign-off catalogue, cell devices, estimates, model copies, model
bins, answers, rules index, and `ledare_pdk` target; `ledare/pdk/` holds only
shared protos, readers, and rules, and `ledare/pdk/pdks.bzl` is removed. Neither
`ledare/listing.bzl` nor `ledare/pdk/answers.bzl` lists PDK names or builds
labels from a PDK's name (`pdk_answers` takes `ledare_estimate` targets and
computes its inputs at analysis time). A PDK's facts are in its descriptor,
sign-off file, estimates and rules index. The index's file names the section of
pdk_rules.md's inventory that lists its guidance, the inventory's cells that
name several rows, each flagged ledger entry that a guidance row of another ID
answers, and its device library's prefix (`inventory`, `groups`, `flagged_rows`,
`library_prefix`); the sign-off file, the DRC package's guideline IDs that
Ledare's checks judge in its deck's place, and the two whose findings G13's
statements and records explain, its relaxed widths' and its end pads'
(`package_guidelines`). The DRC action, which loads no sign-off file, records
the provenance of every landing output, a cut's on a conductor, whatever its ID,
and the readers judge by it the end pads' guideline. The package's own readings,
a guideline output's title and published ID, are in its ledger, which its report
carries (signoff.md, "The sign-off table names guideline checks in words in
Check ..."). The `pdk_names` aspect (ledare/lint/pdk_names.bzl) holds both the
naming and dependency rules, applied to every build in this repository's
`.bazelrc` with its output group, as ty's aspect is, so that `bazel test //...`
fails on a name or forbidden dependency. It follows every label attribute
(`attr_aspects = ["*"]`) and output-file generating rule
(`apply_to_generating_rules = True`), carrying a depset of reachable PDK targets
(`_PdkClosureInfo`) across targets inside `ledare/`, outside `ledare/`, and in
external repositories, so a non-test target in `ledare/` fails analysis if it
reaches a `PdkInfo` target or a target in the PDK packages given by
`//ledare/lint:pdk_descriptors` through `data`, a generated output file, or any
other edge, even through an intermediate target outside `ledare/` or in an
external repository. The aspect reads its descriptors and scanner through
`//ledare/lint:pdk_names_runtime` (`cfg = sessions_reset`, matching
`judging_libraries` in `ledare/dependency_test.bzl`), which resets
`//ledare/sim/sessions:which` to `:none` before resolving
`//ledare/lint:pdk_descriptors` in target configuration (preserving `select()`
on target flags) and `//ledare/lint:pdk_names_tool` in exec configuration, so
propagating through `//ledare/sim/sessions:solve` does not re-analyse the
descriptors or the Python/protobuf exec toolchain once per simulation round.
`//ledare/lint:pdk_descriptors` defaults to the empty
`//ledare/lint:no_pdk_descriptors` (so downstream modules emit no actions and
incur no PDK dependency without setting anything in their `.bazelrc`); this
repository's `.bazelrc` sets it to `//pdks:descriptors`, which wraps each PDK's
standalone `*_descriptor_binpb` target rather than the full `ledare_pdk` rule.
Dependency exemptions apply only to targets outside `ledare/` and
`testonly = True` targets (never by rule-kind suffix or rule kind): targets
tagged as block code (`block-code`) are exempt from the source scan alone, not
from the dependency check, and `//ledare/lint`'s own `testonly` analysis-test
rule kinds tagged `pdk-names-skip` (and no other rule kinds) return empty
outputs and closure so the outer build does not execute deliberately failing
`manual` fixtures. Because Bazel resolves `alias` targets before an aspect sees
the edge, the dependency check follows what a target actually receives; an
`alias` in a PDK package that resolves to a clean target outside it is not
caught (a known limit, since no PDK data reaches the consumer through such an
alias). When descriptors are set, each non-exempt target in `ledare/` runs one
`PdkNames` action (`ledare/lint/pdk_names.py`) that compares PDK names,
families, and package prefixes case-insensitively across string literals and
identifiers (outside comments) of Python (`py_library`, `py_binary`), Rust
(`rust_library`, `rust_binary`, `rust_shared_library`, `rust_proc_macro`,
`rust_static_library`, traversing from `crate_root`, evaluating boolean
`#[cfg(...)]` predicates so test-only items and out-of-line modules such as
`#[cfg(any(test, all(test, unix)))]` are skipped while `#[cfg(any(test, unix))]`
and `#[cfg(not(test))]` stay in scope, following `#[path = "..."]` and non-test
`#[cfg_attr(..., path = "...")]`, and scanning `include!`, `include_str!`, and
`include_bytes!` files including `compile_data`), JavaScript/MJS (`js_library`,
`js_binary`, `js_run_binary`, tracking control-flow condition parens so regex
literals after `if`/`while`/`for`/`with` do not swallow following code), and
C/C++ (`cc_library`, `cc_binary`, across `srcs`, `hdrs`, and `textual_hdrs`,
scanning `#include <...>` / `#include_next <...>` paths and honoring
backslash-newline splices in comments), plus `cmd`, `cmd_bash`, `cmd_bat`, and
`cmd_ps` of `genrule` targets; any other non-exempt rule kind carrying `.py`,
`.rs`, `.js`, `.mjs`, or C/C++ source files fails closed at analysis.
`//ledare/lint:pdk_bzl_names_test` enforces the same case-insensitive naming
rule across every non-test `.bzl` file in `ledare/` (allowing
`ledare/internal.bzl` alone to grant `//pdks/...` visibility while still
forbidding it from naming any PDK or specific PDK package) and asserts that
`ledare/pdk/pdks.bzl` does not exist. A docstring, a Starlark `doc = ...`
keyword argument, a Rust `#[doc = ...]` attribute, another standalone Python
string statement, or a comment may name a PDK, as pdk.py's example does; so may
a test, a `testonly` fixture, a block's sources, and a file that the build
writes from data, as the PDKs' compiled lists (`PdkInfo.list`). Its one
trade-off: a `manual` target that nothing built depends on is read only when
something builds it. Guideline check and matching-rule sets live on each PDK's
`ledare_pdk` target (`ledare_check` `basis = "guideline"` and
`guideline_matching_rules`, compiled into `PdkInfo.list` and checked against the
PDKs' files by `guideline_basis_test.py`) rather than in `ledare/listing.bzl`.
What a reader outside `ledare/toolbox` needs of a pool that the toolbox's
planner plans, the pool publishes in a format of the framework's, so that the
reader runs no planner: the electromigration check's pool publishes which
conditions each stored entry stands for and each path's vector
(signoff/electromigration/entries.proto; signoff.md, "A sign-off pool of a check
of a layout plans, simulates and reads one stored entry ..."), which a look's
tables and its `<name>_plan` read through `SimulationsInfo.entries`, linking the
message's crate alone (ledare/spec/look/activities.rs; proposals/done/looks.md,
step 7; specs.md, "An activity's query reads the block's electromigration pool
through what its first round publishes of its entries, ..."). *Rejected:* a
finalizer macro that every BUILD file of Ledare's called, `non_test_python`,
gathering the package's files for one test (the user, 2026-11-05: a call in
every BUILD file is brittle, and its name unclear); a list of the files, or of
the fixtures, by hand (each new one needs an entry, and a stale one passes
unseen); the files that the programs reach from a few roots (rules_index.py,
which only a test loads, is out of their reach); a check of the names in code
against a central `pdks.bzl` list (a new PDK would still edit code for its
data); the DRC action given the PDK's end pads' guideline (every DRC would rerun
on an edit of the sign-off file, which only its readers load); filename
heuristics for skipping Rust test files in `rust_library` `srcs` (fragile and
misses un-gated helpers compiled into production; crate-root traversal skipping
`#[cfg(test)]` follows Rust's actual module graph); a `propagation_predicate`
skipping external repositories, `*_test` rules, or `sessions_solve` by rule kind
(Bazel forbids combining `propagation_predicate` with
`apply_to_generating_rules = True`, external repositories can reference main
repository PDK targets, and rule-kind skips hide non-`testonly` or `data`
dependencies; resetting `//ledare/sim/sessions:which` via `pdk_names_runtime`
keeps full-repo analysis bounded without skipping propagation); putting
`cfg = "exec"` on `_descriptors` (drops target-configuration `select()`s on
`//ledare/lint:pdk_descriptors`).

The toolbox, `ledare/toolbox`, holds the tools that a PDK may use
(proposals/done/pdk_packages.md, the user's decision 15), and the framework
depends on none of them: no target of `ledare` outside `ledare/toolbox` that
isn't `testonly` reaches one, so that a PDK chooses its tools and the framework
takes them from `PdkInfo`. The `pdk_names` aspect holds it in the same pass as
the PDK rule: beside the PDK targets it carries the toolbox's targets that each
target reaches (`toolbox_deps`), through every edge and every target, those
outside `ledare`, external repositories' and a PDK's among them, whatever the
descriptors' flag, and fails the analysis of a non-test target of `ledare`
outside `ledare/toolbox` that reaches one ("in the toolbox; only testonly
targets of ledare outside ledare/toolbox may depend on the toolbox"). A target
that reaches a PDK reaches its tools, and the PDK rule refuses it first. A
framework rule's private attribute is an edge of the targets that the rule
makes, which are in the blocks' packages, where the aspect exempts them, so
`//ledare/lint:toolbox_bzl_labels_test` refuses a label of the toolbox, as a
literal private default, in every non-test `.bzl` file of `ledare` outside the
toolbox, with `pdk_bzl_names_test`'s exemptions (`ledare/lint/bzl_sources.py`);
a docstring, a `doc` argument and a comment may name it. The toolbox's rule
exempts no target that `//ledare/lint:pdk_descriptors` selects, nor the flag and
its runtime, which the PDK's rule exempts as a PDK's files by their purpose. Its
limits: a label that a rule computes escapes the literal scan; the aspect sees
an alias's resolved destination, so the toolbox's aliases of programs that are
still the framework's (the remaining unmoved report programs, until each family
moves) are no toolbox edges; and it follows no toolchain, as an aspect follows a
resolved toolchain only of a type that it names (`toolchains_aspects`, whose
function is given a rule's kind and attributes, not its toolchain types) and no
framework rule resolves one, a PDK's tools reaching the framework by `PdkInfo`
(the user's decision 1): a framework rule of a toolbox toolchain type would name
its label, which the `.bzl` test refuses, and a toolchain that the toolbox
implemented of another type is the hole. So the framework runs no toolbox
program of its own choosing: the layout pools' rounds and the readings action
take the planner and the readings' program from the PDK's pool entry
(`PdkPoolInfo`, ledare/spec/simulation.bzl's `listed_pool`), which `ledare_pool`
holds to the pool's kind by what each program states (`PdkPoolProgramInfo`,
ledare/pdk_checks.bzl; the toolbox's `pool_program`), and `ledare_pdk` holds the
readings program to the pools that its listed checks' readings need
(`POOL_READINGS_POOLS`); a block's answers file of the pools' programs is filled
from the estimates that the pool entries name, and `ledare_pdk` refuses a
planned estimate that no pool names, whose decline by a block would otherwise
fail the block's answers action, which loads no such estimate. LVS's and the
extraction's Python fronts, `//ledare/layout:verified` and `:extraction_check`,
which run the toolbox's programs, are `testonly`, as only tests use them. So is
the in-process adapter of a PDK's two programs, `//ledare/sim:kernel_lib`, which
runs the compile program and the solve program that the PDK's manifest names
(proposals/done/pdk_packages.md, "In-process callers"), with its framework users
`//ledare/sim:readback`, `//ledare/spec:preparation` and
`//ledare/spec/measurements/framework:sessions` (step 4.2): only tests and other
`testonly` targets use them, so they need no exception. Step 4.3a moved the deck
compiler, the merge and the models' rules into the toolbox's ngspice package
(ledare/toolbox/ngspice/docs/decisions.md, "The deck compiler is the crate
`sim_compile`, ..."), and made `testonly` what of the framework used them and
only tests use: the wrapper that compiles a type's plans in process, with the
PDK's compile program since step 6,
`//ledare/spec/measurements/framework:compile_rust_library`; the reference
netlist that LVS compares a layout with, written in a test's process,
`//ledare/layout:reference_netlist`, split from `//ledare/layout:dummies`, whose
drawing the block under test loads, so that the block under test links no
compiler; and the manual solver-gate tool, `//ledare/spec/gate:pool_gate` with
its library, which lists a pool's stages of the format before step 6 and of its
own, and resolves members' decks with the merge's library, and which `bazel run`
still runs. The planning tool, `preparation_plan`, which copies a round whose
work is done, stays the framework's in a crate of its own
(netlists_and_simulation.md, "A planning round whose previous plan has every
invocation complete ..."). The rule has no exception since step 6 of
proposals/done/pdk_packages.md, which gave the planners the PDK's compile
program: until then the symmetry calibration, framework code whose planner and
readings compiled each stage with the ngspice simulator's deck compiler, linked
it through `//ledare/signoff/measure:prepared_rust`, which `_TOOLBOX_EXCEPTIONS`
(ledare/lint/pdk_names.bzl) allowed, with the targets that reached it, to reach
`ledare/toolbox/ngspice/compile` and nothing else of the toolbox; every planner
now writes its stage's file of simulations, which the stage's compile action
compiles, and the list and its test are gone. The spec's conditions read the
simulator's facts (`SimulatorFacts`). A reader can run the rule's query:
`attr(testonly, 0, kind(rule, //ledare/... - //ledare/toolbox/...)) intersect rdeps(//ledare/..., //ledare/toolbox/...)`,
which gives `manual` fixtures that fail to build by design and nothing else.
*Rejected:* the framework's private defaults of the pools' programs kept beside
the pool entry's (the entry's programs would be unused, and the framework would
depend on the toolbox); a test that runs the query (a second pass over the
graph, apart from the build, which the aspect already walks in every build of
this repository); an exception by target alone (it would let the symmetry
calibration reach any of the toolbox unseen), or by the toolbox's package alone
(any framework target could link the compiler), or one that exempts the targets
that depend on its own (the symmetry pool's rounds are in the blocks' packages,
which the rule exempts already, and a framework target that wraps the planner
would pass unseen); the symmetry calibration made `testonly` or moved into the
toolbox (it is the framework's sign-off of symmetry, which every block's pool
runs, and step 6 gives it the PDK's compile program instead); the pool gate
given an exception (a manual tool that only checks the build).

**SKY130 and GF180MCU from the start.** Two PDKs keep the framework honest.
GF180MCU uses the same tools but differs in voltages, metal stacks and model
library structure, which exposes hidden assumptions.

**Corners vary MOSFETs only; the resistors' and capacitors' corners are a
dimension of conditions of their own, named alike on every PDK, as SKY130 pairs
them.** The standard corners ("tt", "ff", "ss", "fs", "sf") mean the same on
every PDK: MOSFET process corners, with resistors and capacitors typical. The
passive corners ("tt", "ll", "hh", "hl", "lh") are two letters, the resistance's
and then the capacitance's, h for high, l for low and t for typical ("hl": high
resistance, low capacitance), and vary the resistors and capacitors alone. A
condition takes one of each (ledare/spec/conditions.py, `corners()` and
`passive_corners()`), and one that names no passive corner has typical resistors
and capacitors. The descriptor gives each MOSFET corner its sections, then each
of its passive corners' (`Corner.passive_corners`), which a deck includes in
that order, so that each PDK's corners come from its models' own sections:
SKY130's library has a section of each MOSFET corner with each passive corner
("ff_hl", and "ff" with typical passives, "hl" with typical MOSFETs), and none
of either alone, so each passive corner of a MOSFET corner is that section, and
the MOSFET corner has no section of its own; GF180MCU's gives its MOSFETs', its
resistors' ("res_ss", "res_ff") and its MIM capacitors' ("mimcap_ss",
"mimcap_ff") corners apart, so a MOSFET corner is its section, and each passive
corner of it a resistors' section with a capacitors', the same with every MOSFET
corner. SKY130's passive corners couple the two: each of its r+c/ files sets the
resistors and the capacitors together, with the metals' resistances and widths,
"hh" taking the metals' resistances 70 % of the way to their extreme (its met1
0.139 Ω a square, against 0.125 typical and 0.145 in "hl") and "hl" all of the
way; its high-resistance poly resistors' spread is the same in both, but generic
poly, its contacts and the diffusion and well resistances differ. A deck at a
MOSFET corner and typical passives is the deck that the MOSFET corner alone was,
and a circuit without the PDK's resistors or capacitors simulates the absent
kind at the typical passive corner whichever its condition names
(ledare/toolbox/ngspice/docs/decisions.md, "A circuit without the PDK's
resistors or capacitors ..."). pdk_test.py checks that every descriptor has the
MOSFET corners and, with each, the passive corners that conditions.py names, and
conformance_test.py that a passive corner moves the resistor and the capacitor
as its letters say, the same to the bit at every MOSFET corner, and leaves the
MOSFETs as their corner has them, to the bit. *Rejected:* tying passive corners
to MOSFET corners (GF180MCU's "ff" would then mean something different from
SKY130's); resistors' corners alone, with typical capacitors (SKY130's files
can't express them: each r+c/ file sets both, a second one would define every
parameter twice, and a file of Ledare's own would be a corner that the foundry
doesn't define); the resistors' and the capacitors' corners as two dimensions
(SKY130 defines five of their nine combinations); a list of passive corners
beside the MOSFET corners, each with the files that a deck adds to any MOSFET
corner's (SKY130's MOSFET corners would then be its files, not its sections,
with its `.param` lines in the descriptor, and every deck on SKY130 would
change, rerunning each of its simulations for the same results); a passive
corner with a MOSFET corner's sections chosen by their names (SKY130's
"<corner>\_<passive corner>", as the Miller OTA's passive sweep chose them: a
rule of one PDK's naming).

**A PDK's junction diodes are device classes of its descriptor, by role:
`ndiode`, N+ diffusion in the substrate, and `pdiode`, P+ diffusion in an
n-well; each written in the units that its models take, and simulated at its
models' typical corner where they give it corners of its own.** A `DiodeClass`
names its cell, its junction, its least sides and how a netlist writes it
(`DiodeSpice`); a circuit's `PdkDiode` is from its anode `a` to its cathode `c`,
its diffusion's width and length; the layout rules draw it (`DiodeLayout`), and
each answer of the voltages holds it (`VoltageFigures.diodes`), so that a block
asks for a diode as for a resistor, and a new PDK adds one as data. The least
sides are GF180MCU's DF.9 COMP area as sides, as the MIM keeps MIMTM.8a's area,
and SKY130's Magic generator's. SKY130's diodes' models are in its corners'
sections, which vary them with its MOSFETs; GF180MCU gives its diodes corners of
their own ("diode_ss", "diode_ff"), which pair with none of its MOSFET or
passive corners, so they are at "diode_typical" at every corner
(`Simulation.diodes`), which a deck includes only where its circuit has a diode,
so that every other deck is as it was. A diode's area and perimeter are in µm²
and µm on SKY130, at which ngspice, which takes them as they are, gives its
junction its models' capacitance; SKY130's Magic writes them 1e12 and 1e6 times
that, its tech file's "bizarre units", which LVS and the extraction divide out
(`extracted_area_factor`, signoff/lvs/lvs.rs's `in_netlist_units`): at Magic's
units a 10 µm square diode leaked 0.2 A at 1 V of reverse bias.
conformance_test.py holds each class's polarity and its junction capacitance,
within 10 %, to its models'. *Rejected:* SKY130's diodes at Magic's units
throughout, which netgen compares equal and ngspice simulates at 1e12 times the
junction; GF180MCU's diode corners tied to its MOSFET corners or to a passive
corner's capacitance letter, a pairing that GF doesn't make; its diodes' section
in every deck (a deck of every circuit without a diode would change); a diode as
a terminal of another class's device.

**Mixed corners are named NMOS first.** "fs" is a fast NMOS with a slow PMOS on
every PDK. SKY130 names its corner sections the other way around, so its
descriptor maps "fs" to its "sf" section and vice versa.

**Every PDK passes a conformance suite.** The PDK and simulator pitfalls
recorded in this file and in netlists_and_simulation.md are fixed in descriptors
and the netlister, where blocks can't hit them. `ledare/pdk/conformance_test.py`
guards against them coming back (or appearing in a new PDK) by checking physical
invariants through the whole stack: fingers match parallel devices, mismatch
scales with parallel devices, mismatch is present and reproducible, corners
order NMOS and PMOS currents as named, and resistors and capacitors are typical
at every corner and match the descriptor's estimates; each passive corner moves
the resistor and the capacitor as its letters say, alike at every MOSFET corner,
and leaves the MOSFETs as they are, to the bit, which a circuit without the
PDK's resistors and capacitors relies on; a core MOSFET exhibits 1/f noise above
a thermal floor within physical bounds of `sqrt(4kT/gm)`; and each resistor
class's thermal noise matches its descriptor's statement. Its first run found
SKY130's reversed corner names. What sign-off checks has a suite of its own, of
layouts that break each hazard ("A deck's answer is checked on every PDK by a
fixture ...").

**Every PDK resistor class states whether its models give thermal noise, with
its source, and planning a `Noise` analysis refuses circuits holding any class
whose models don't.** `ResistorClass.noise` (`ResistorNoise` in `pdk.proto`:
`thermal` and `source`, required on every resistor class by `pdk_test.py`)
records whether the PDK's models produce `sqrt(4kTR)` thermal noise. Both
`gf180mcuD` (`poly_high` and `poly_p`, about a tenth of `sqrt(4kTR)`) and
`sky130A` (`poly_high`, zero) set `thermal: false`, and `conformance_test.py`
holds each class to its statement in both directions (within 5 % of `sqrt(4kTR)`
where `true`, below half of it where `false`), so a PDK model update that fixes
resistor thermal noise fails conformance until the descriptor updates. Planning
a `Noise` analysis (`check_noise_resistors` in
ledare/toolbox/ngspice/compile/deck.rs) refuses any circuit holding a PDK
resistor whose class lacks `thermal: true`, in schematic modules and in a module
of cards' `X` cards alike (plain `R` wiring resistors in extracted netlists are
noisy and allowed), naming the device and class. *Rejected:* simulating with a
warning (a silently understated noise figure in a report that a spec or sweep
judges is worse than none).

**PDKs from ciel releases.** Pinned by open_pdks commit; the same files are used
by the simulator, DRC and LVS, the simulator's through Ledare's copies of the
model files, in which each section of a library is a file of its own
(ledare/toolbox/ngspice/docs/decisions.md, "A deck includes each library section
..."). GF180MCU's primitive and verification sources have independent pins (next
entry). *Rejected:* gdsfactory's PDK pip packages (`sky130` depends on the
proprietary `gdsfactoryplus`; they would also be a second, separately versioned
source of PDK data).

**GF180MCU primitive and verification sources have separate commit and archive
hash pins, independent of Ciel, and are installed before local patches.** Each
source repository can name a GitHub fork while a fix is proposed. The primitive
installation replaces the models, fixed GDS, KLayout files and Xschem symbols
and tests; the verification installation replaces its DRC, LVS and d25
directories. Ciel continues to supply open_pdks' generated libraries and tool
setup. The models and fixed GDS are installed without conversion, as open_pdks
installs them, with the legacy model suffixes preserved. Each selected source
directory replaces the old one, so deleted files cannot survive from Ciel. Local
patches must apply to that revision, and the DRC package's findings identify the
resulting files. *Rejected:* waiting for a new Ciel release for every upstream
fix (prevents checking individual commits and proposed fixes); changing the Ciel
pin to select a primitive revision (also moves open_pdks and other upstream
inputs).

**A PDK names its layout tools: extraction, LVS and fill are `PdkInfo` fields,
each a configured tool of a closed kind (proposals/done/pdk_packages.md, step
3.1).** `ledare_layout_tool` and `PdkLayoutToolInfo` (`ledare/pdk_tools.bzl`,
re-exported from `ledare/pdk.bzl`) declare a layout tool closed by `kind`
(`extraction`, `lvs`, or `fill`), carrying `program` (plus
`reference_netlist_program` for `lvs` and `mirrored_program` for `fill`),
`tools` (`magic`, `netgen`, `klayout`, each `cfg = "exec"`), `files` (the PDK
files the tool reads), `config` (for `extraction`, exactly one file since step
3.2, its `ExtractionConfig`; for `lvs`, exactly one file since step 3.5, its
`LvsConfig`; for `fill`, exactly one file since step 3.6, its `FillConfig`),
`simulation` (for `extraction` and `lvs`, required since step 4.3b, the PDK's
`ledare.Simulation`, whose cells and unit of length they read: "`Simulation` is
a file of its own, ..."), and action mnemonics and progress messages.
`ledare_pdk` takes optional `extraction`, `lvs`, and `fill`
attributes—validating each target's `kind` at analysis—and exposes them on
`PdkInfo` in place of the removed `physical_verification` and `fill_files`
fields; a circuit-only PDK needs none, while `block_layout`, `layout_lvs`, and
`layout_extraction` fail at analysis naming the PDK and missing kind if their
tool is unset. `ledare_layout_tool` refuses `exec_compatible_with` at analysis
(step 3.8): a layout tool's executables are exec-configured for the tool
target's execution platform while the layout actions run on the layout target's,
so setting `exec_compatible_with` on the tool target could silently split
execution platforms on a mixed fleet until exec-platform alignment (such as
matching exec groups or toolchain resolution) is supported. Thin toolbox macros
(`magic_extraction` in `ledare/toolbox/extraction/defs.bzl`, `netgen_lvs` in
`ledare/toolbox/lvs/defs.bzl`, and `pdk_fill` in `ledare/toolbox/fill/defs.bzl`)
default to public aliases of today's executables so executable paths, command
lines, inputs, outputs, and `actionKey`s remain unchanged while removing every
private tool attribute from `ledare/layout/layout.bzl`; extraction's program is
the toolbox's own binary since step 3.2 (signoff.md, "The extraction writes a
typed result, ..."), LVS's programs (`lvs_program` and `reference_netlist`) are
the toolbox's own binaries since step 3.5 (signoff.md, "LVS is Magic extraction
and netgen."), and fill's programs (`fill_program` and `fill_mirrored_program`)
are the toolbox's own binaries since step 3.6 (layout_library.md, "A block
carries its own fill, ..."). Step 4.3b stripped `Verification`'s dead tool
fields (`magicrc`, `netgen_setup`, `extraction_magicrc`, and `fill`'s
`klayout`/`magic` generator) from `pdk.proto`, reserving their numbers, with the
`descriptor_agreement_test`s that held them equal to the tools' configurations
until then; `KlayoutFill` and `MagicFill` are the fill's configuration's own
messages (`ledare/toolbox/fill/config.proto`), their fields' numbers kept, and
the extraction check's and LVS check's last readers of the descriptor's files
read the tools' configurations (`extraction_check.py`, `lvs_check.py`).
*Rejected:* keeping private fixed tool attributes on the layout rules (couples
the framework to toolbox targets and prevents a PDK from naming its own tools);
Bazel toolchain resolution (`proposals/done/pdk_packages.md`, decision 1:
`ledare_pdk` returning `PdkInfo` supports per-target multi-PDK builds without
global flags); defining an open layout-tool CLI interface in step 3.1 (today's
three programs have distinct command lines, and keeping them unchanged avoids
reruns until each tool moves onto its own configuration); documenting "leave
`exec_compatible_with` unset" without enforcing it at analysis (leaves a silent
mixed-fleet mismatch where an explicit refusal costs no reruns).

**A PDK names its simulator: a closed kind whose compile, merge and solve
programs and model sets the pool rules take from `PdkInfo`
(proposals/done/pdk_packages.md, step 4.1).** `ledare_simulator` and
`PdkSimulatorInfo` (`ledare/pdk_simulator.bzl`, re-exported from
`ledare/pdk.bzl`) declare a circuit simulator closed by `kind` (`ngspice`),
carrying `compile`, `merge`, and `solve` executables (`cfg = "exec"`), ordinary
and mismatch model sets (`models` and `mismatch_models`, keeping the two roles
distinct), compiled subcircuit cell devices (`cell_devices`, `.txtpb` or
`.binpb`), `config` (the PDK's `ledare.Simulation`, compiled, since step 4.3b:
"`Simulation` is a file of its own, ..."), `facts` (what Ledare's planning reads
of it, since step 6.2: "What Ledare's planning reads of a simulator is
`SimulatorFacts`, ..."), and the PDK's mismatch and stress `ledare_estimate`
targets (`estimates`, refusing `"signoff"` estimates and duplicates).
`ledare_pdk` takes an optional `simulator` attribute (`PdkInfo.simulator`) in
place of its removed `models`, `mismatch_models`, and `cell_devices` attributes:
it filled `PdkInfo.models`, `PdkInfo.mismatch_models`, `PdkInfo.cell_devices`,
and `PdkInfo.stress_coefficients` from the simulator so existing readers need
not change, until step 6 replaced the two models with the simulator's sets
(`PdkInfo.simulator.model_sets`; ledare/toolbox/ngspice/docs/decisions.md, "A
PDK's sets of models are the ones its simulator lists, ...") and its merge
program with its compile program's batch, gathers `simulator.estimates` with
`ledare_pdk.estimates` in sorted-name order while refusing duplicates across the
two, and keeps `PdkInfo.installed`, the compiled list file, and both manifests
byte-identical. The toolbox package `ledare/toolbox/ngspice` provides the
`ngspice_simulator` macro (`defs.bzl`) and public aliases `:compile` and
`:kernel` (and `:merge` until step 6) pointing at today's targets so executable
paths, command lines, inputs, outputs, and `actionKey`s remain unchanged (until
step 4.2 moved the kernel to the toolbox's own
`//ledare/toolbox/ngspice/solver:kernel`, rerunning every solver action once;
ledare/toolbox/ngspice/docs/decisions.md, "A solver action runs the kernel
alone, ..."; and step 4.3a the compile and merge programs to its own
`//ledare/toolbox/ngspice/compile:compile_rust` and
`//ledare/toolbox/ngspice/merge:preparation_merge`, and the models' rules,
`pdk_models` and `pdk_model_bins`, to `//ledare/toolbox/ngspice/models`,
rerunning the compile, planning, merge and models' actions once, each to the
bytes that it wrote, and no simulation) while `POOL_ATTRS` drops `_kernel` and
`_merge` (keeping the framework's `_plan`) and `_SPEC_POOL_ATTRS` drops
`_compiler`; `_planned`, `_merged_stage`, and `_compiled` read
`pdk_info.simulator`, active pools on a PDK without `simulator` fail at analysis
naming the PDK (while unlisted layout pools still declare zero actions), and
`_sharing_round` keeps its own `kernel` attribute. Each PDK exposes a public
`:ngspice` target so downstream custom PDKs can reuse it. *Rejected:* keeping
private fixed simulator attributes on the pool rules (couples the framework to
toolbox targets and prevents a PDK from naming its own simulator); Bazel
toolchain resolution (`proposals/done/pdk_packages.md`, decision 1: `ledare_pdk`
returning `PdkInfo` supports per-target multi-PDK builds without global flags);
defining an open simulator interface in step 4.1 (keeping today's closed
`ngspice` interface and command lines avoids simulation reruns while the
framework switches onto `PdkInfo.simulator` ahead of moving the programs in
steps 4.2 and 4.3a).

**`Simulation` is the ngspice simulator's own format, which only its compile
program and its tools read (proposals/done/pdk_packages.md, steps 4.3b and
6.6).** The message left the descriptor in step 4.3b, its fields' numbers kept,
as a file of its own, and step 6.6 moved it into the toolbox,
`ledare.toolbox.ngspice.Simulation` (ledare/toolbox/ngspice/simulation.proto),
as the ngspice simulator's own configuration: the files and sections of the
PDK's models that a deck includes at each corner, its startup lines, the samples
that it simulates a session, the parameters that turn on Monte Carlo variation,
and how Ledare's copies of the models deal their mismatch and write its estimate
of the stress. Each PDK's package states it in
`pdks/<pdk>/<pdk>_simulation.txtpb`, which `binary_proto` compiles. It holds
none of the facts of how the PDK's devices are written as cards, whose fields it
reserves: those are the PDK's cards' facts ("The cards' facts that extraction,
LVS and a SPICE simulator share are a toolbox configuration of their own"),
which the compile program reads itself, beside it.
`ngspice_simulator(config = ..., spice_card_format = ...)` gives both to its
compile program as its own files (`ledare_simulator.compile_files`,
`--simulation` and `--spice-card-format`), which the framework passes on, by
their flags, and names nothing of; the PDK's manifest lists them among the
compile program's files for an in-process caller (`PdkManifest.compile_files`),
its former `simulation` field reserved. Its readers are the compile program, the
action that writes what Ledare's planning reads of it, `SimulatorFacts` ("What
Ledare's planning reads of a simulator is `SimulatorFacts`, ..."), which the
framework keeps alone, and the model copies' tools (`LedareModels`,
`LedareModelBins`), which take the cards' facts beside it. In a test's own
process it is read by ledare/toolbox/ngspice/simulation.py (`simulation_of`,
`cards_of`, `with_simulation`), a test-only library of the toolbox's. So no
framework module links it, and the test that the framework doesn't depend on the
toolbox holds with no exception. It holds no model text, which stays in the
PDK's tree and Ledare's copies of it; the facts about the models that any
simulator's reader may need, `nominal_temperature`, `diffusion_stress` and
`diffusion_sheet_resistance`, are the PDK's, in its descriptor. The drawing, DRC
and fill don't read it, and neither do the extraction and LVS, which read the
cards' facts, so that an edit of it reruns none of them. *Rejected:* leaving it
in `ledare/pdk` until a later step (moving it changes the solve program's
closure, which reruns every simulation, as step 6.6 did anyway); the simulator's
macro filling the cards' facts into the compiled configuration, as step 6.3 had
it (two statements of each fact, and a proto3 field without presence read an
explicit `fingers_as_devices: false` as absent and filled it); the framework's
rule compiling it, as `ledare_simulator(config = ...)` did (a framework rule
would name a toolbox format); keeping it in the descriptor (every edit of a
simulator's setting would rerun every layout and sign-off of the PDK); the
extraction and LVS reading it (a PDK of layouts alone would need a simulator to
extract and check them).

**The cards' facts that extraction, LVS and a SPICE simulator share are a
toolbox configuration of their own (proposals/done/pdk_packages.md, step 6.3).**
`ledare.toolbox.spice.CardFormat` (ledare/toolbox/spice/card_format.proto) holds
how a PDK's devices are written as SPICE cards: its MOSFETs' form, the netlists'
unit of length, fingers written as devices, the parameter that counts devices in
parallel and the parameters that an extracted MOSFET's card may give. Each PDK's
package states it once, `pdks/<pdk>/<pdk>_spice_card_format.txtpb`, compiled to
`<pdk>_spice_card_format.binpb`, which its extraction and LVS tools take
(`ledare_layout_tool`'s `spice_card_format`,
`magic_extraction(spice_card_format = ...)` and
`netgen_lvs(spice_card_format = ...)`, required of those kinds and refused of
`fill`), their programs as `--spice-card-format`, so that a PDK that runs no
simulation still extracts and checks its layouts; and which its ngspice
simulator takes (`ngspice_simulator(spice_card_format = ...)`, required) and
gives its compile program beside its configuration (`--spice-card-format`),
whose deck compiler reads them there, and its model copies' tools likewise,
since step 6.6 ("`Simulation` is the ngspice simulator's own format"); until
then its macro filled them into the compiled configuration. `ledare_pdk` keeps
step 4.3b's refusal, by the file's identity: a PDK whose simulator and tools
take different cards' facts is refused, as the extraction reads the netlists
that the simulator writes by them, and so is a simulator that takes no file of
them beside tools that take one, rather than taken for a PDK without a
simulator. A PDK without a simulator names its tools' file in its manifest
(`PdkManifest.spice_card_format`). *Rejected:* the extraction and LVS reading
the ngspice simulator's configuration, as they did (two layout tools would read
a simulator's format, and a PDK with another SPICE simulator would have to write
ngspice's configuration for its extraction); the PDK loader, or any framework
module, linking the message (the framework reads none of its fields since 6.2's
typed sizes and 6.3's typed cards, and would depend on the toolbox); each tool a
copy of its own (statements of one unit that could disagree); the facts in the
extraction's and LVS's configurations (`ExtractionConfig`, `LvsConfig`; two
statements again, and the simulator's would be a third).

**What Ledare's planning reads of a simulator is `SimulatorFacts`, which the
simulator's package writes from its configuration
(proposals/done/pdk_packages.md, step 6.2).** `ledare.SimulatorFacts`
(ledare/pdk/simulator_facts.proto, a framework format) holds how many Monte
Carlo samples the simulator simulates in a session (`samples`, 1 where it
batches none), its corners with their passive corners and per-kind passive
equivalence groups (`resistor_only_groups` and `capacitor_only_groups`, computed
from `LibSection.only_for` where passive corners tag sections by kind), the
cells whose mismatch its models add with the coefficient that they deal
(`added`), and the cells whose mismatch its models draw, add or restore
(`mismatch_cells`); its messages are nested, as `ledare.AddedMismatch` is the
ngspice configuration's. `ledare_simulator` takes it as `facts` (`.txtpb`
compiled, or `.binpb`; required of `kind = "ngspice"`), `PdkSimulatorInfo.facts`
carries it and both of the PDK's manifests name it
(`PdkManifest.simulator_facts`), so that `pdk.simulator_facts_of` loads it as
`simulation_of` loads the configuration. The ngspice simulator's macro,
`ngspice_simulator`, declares `<name>_facts` beside the simulator: an action
(`LedareSimulatorFacts`) of a program in Rust,
`//ledare/toolbox/ngspice/facts:simulator_facts`, that writes the facts of the
configuration, `monte_carlo_session` or 1, the corners' names, passive corners
and per-kind passive equivalence groups, the added cells' coefficients and every
mismatch cell, each in the configuration's order. Its readers that don't compile
read it: the spec's conditions (`conditions.py`'s session size), the block under
test's places (`ledare/spec/dut/places/places.rs`), the runner's report of the
added mismatch (`record_chosen`, of `BlockUnderTest.facts`, which
`//ledare/spec/dut:block_under_test` writes), the sign-off table's spec-held
line of drawn mismatch (`spec_held.rs`'s `drawn`, `--simulator-facts`), the
layout pools' passive-corner grouping (`layout_pool.rs`'s `pooled`, reading the
corners' passive corners and per-kind groups), and, since step 6.3, the words in
which a passive unit rests on the PDK's documented matching (`estimates.rs`'s
`resting_of_cell`, of `added`, which estimates.py passes it). The readers that
compile in their process keep `ledare.Simulation` until the planners write
simulations (step 6.6): the symmetry calibration, which gives `resting_of_cell`
the added cells of its configuration as the facts' program writes them
(symmetry_plan.rs's `added_mismatch`), and the layout pools' planner.
*Rejected:* the facts as `ledare_simulator` attributes, which the proposal
sketched (each would be stated twice, in the BUILD file and in the
configuration, and could disagree with what the simulator reads); the framework
reading the ngspice configuration for them, as it did (the framework would read
a format that step 6 moves into the toolbox, and a simulator of another kind
would have to write ngspice's configuration); the facts derived in
`ledare_simulator`'s own rule (the framework would run a program of the ngspice
simulator's of its own choosing, which "Ledare's non-test code names no PDK or
PDK package, ..." forbids).

**DRC, LVS and extraction depend on the PDK's files that their tools read, not
on the PDK's whole tree, nor on Ledare's copies of its models.** DRC reads the
PDK's configured `drc_config`
(`drc_tool(decks = //third_party/drc/<pdk>:drc_config)` in
`ledare/toolbox/drc/defs.bzl`), which bundles its compiled decks, output kinds,
own decks, PDK root marker and only the PDK files its decks read—each PDK's
KLayout DRC decks (not Magic's setup, as SKY130 Magic DRC and antenna are
retired)—while `//third_party/drc:resources` carries only KLayout and Magic;
extraction, LVS and fill take their PDK files from the PDK's configured layout
tool targets (`//pdks/<pdk>:extraction`, `:lvs`, `:fill`, exposed on
`PdkInfo.{extraction,lvs,fill}.files`): Magic's and netgen's setup
(`<variant>_magic` and `<variant>_netgen` in third_party/pdk/ciel.bzl) with the
parasitic extraction's patched copy of the tech file
(`<variant>_magic_extraction`; signoff.md, "The parasitic extraction reads a
copy of a PDK's Magic tech file, ...") for extraction and LVS, and the PDK's
fill generator files (`<variant>_magic` or `<variant>_klayout_fill`) for fill;
none reads Ledare's model copies. Magic's rc file adds the PDK's libraries'
layouts to its search path, which Magic never opens, as it reads every cell of a
layout from its GDS. Test targets that invoke tools directly still carry the
`testonly` `//pdks/<pdk>:<pdk>_physical_verification` and `<pdk>_fill_files`
libraries (and `<pdk>_library` for simulating tests), while the checks' planning
and reports read the descriptor alone (netlists_and_simulation.md, "A spec
check's simulations and reports are rules ..."); a test that reads the PDK's own
models depends on `<pdk>_model_sources`, and one that runs the PDK's KLayout LVS
deck on what Ledare draws, `<pdk>_klayout_lvs` (GF180MCU's gf180mcu.lvs and
SKY130's sky130.lvs), with bash alone on its PATH: GF180MCU's logger is patched
to take its memory figure from KLayout, as the DRC deck does, not from the
host's `pmap` (third_party/pdk/gf180mcu_klayout_lvs.patch), and SKY130's starts
no host tool. Each deck runs with the repository's patch of a bug in its
comparison too: GF180MCU's reader takes a resistor's M
(third_party/pdk/gf180mcu_klayout_lvs_resistor_m.patch), and SKY130's deck
compares the top cell's pins (third_party/pdk/sky130_klayout_lvs_top_pins.patch;
signoff.md, "The devices that Ledare draws ...").
`//ledare/layout:physical_verification_pdk_files_test` holds that DRC's, LVS's
and the extraction's programs carry nothing else of a PDK's tree, nor a copy of
the models, `//ledare/tests/pdk_packages_test:<pdk>_layout_tools_agreement_test`
holds that each PDK's `:extraction`, `:lvs`, and `:fill` tool targets carry only
their expected files and nothing else of the installed tree or model copies, and
each block's `name_check_imports_test` that the programs of its checks carry no
PDK file at all, all judged at analysis. The DRC tests read the PDK's answers
from `//pdks/<pdk>:<pdk>_signoff` ("A sign-off answer is in a file that only its
readers load, ..."), and `:<pdk>_library` adds the copies for what simulates, so
that a change to the copies reruns no block's DRC, LVS or extraction, as it
reran every one on both PDKs while `:<pdk>` held them (commit 69ae9a662).
*Rejected:* one target with the copies (every change to them reruns every
layout's checks); the PDK's tree but KLayout's technology files, as
`<pdk>_physical_verification` and the DRC package held it (sky130A's 2,792
files, of which 45 are Magic's and netgen's setup: the rest, which none of them
opens, xschem's symbols, the libraries' Magic layouts and LibreLane's files
among them, and the models that Ledare's copies are made from, which their
action reads from `<variant>_simulation`, were in every planning action's
sandbox and every simulating test's runfiles).

**Ledare patches a PDK's fill generator and Magic's reading of its marks where
they misread what the PDK publishes, each patch a finding with a test that fails
without it, until upstream takes it.** A block's own fill runs the PDK's
generator through the PDK's fill tool (`pdk_fill` in
`ledare/toolbox/fill/defs.bzl`, executing `ledare/toolbox/fill`'s programs with
the PDK's `<pdk>_fill.txtpb` `FillConfig` and generator files referenced by
label), and its marks must keep a stock fill off the block, and leave LVS and
extraction as they were. Each patch in third_party/pdk that serves it is a
finding of third_party/drc/upstream_bugs.txtpb, status `not_reported` until
reported, with the patch as its `workaround` and a test of the patched file that
fails on the pinned one; it is minimal, applies after the patches before it, and
goes when upstream fixes the file. So GF180MCU's `fill_all.rb` takes its thread
count as a number and leaves no unplaced fill cell as a top cell,
`fill_metal.rb` keeps its fill out of `Metal1_BLK` to `Metal5_BLK`, and
`fill_comp.rb` and `fill_poly2.rb` out of `COMP_BLK` and `Poly2_BLK`; GF180MCU's
Magic reads `Metal*_BLK` onto its fill-block plane, and SkyWater's reads its
waffle drops so, rather than as obstructions that overwrote the devices,
contacts and vias under them or moved the extracted capacitances. Where a file
is the DRC package's too, its recorded hash is of the patched file
(third_party/drc/docs/decisions.md). *Rejected:* a wrapper of Ledare's around
each script (it would fix Ledare's runs alone, and an integrator's stock fill
would still fill over a block); running the PDK's own driver (SkyWater's
`generate_fill.py` fails on a path with a dot, needs its file named after the
top cell, and clips its tiles at the cell's size rather than its coordinates;
Ledare runs the style itself); stripping the marks before every tool of Ledare's
(an integrator's stock LVS of a delivered block fails).

**A PDK's descriptor and sign-off file are compiled to binary protos, which
programs load, so that an edit that changes no answer, as a comment's, reruns
only their compile (asked for by the user, 2026-10-31: "It sounds like this
textproto, and maybe also others, should be compiled to a binary proto and then
other actions should read that instead").** `//tools/proto:binary_proto`
(tools/proto/binary_proto.bzl) parses `<pdk>.txtpb` and `<pdk>_signoff.txtpb`
(and `<pdk>_cell_devices.txtpb`, `<pdk>_estimates.txtpb`,
`<pdk>_extraction.txtpb`, `<pdk>_lvs.txtpb`, and `<pdk>_fill.txtpb`) with
protobuf's own C++ text-format parser, deterministically, with no Python on the
build path, and writes `<pdk>_signoff.binpb` and the other files; the
descriptor's public `<pdk>.binpb` is `ledare_pdk_descriptor`'s (ledare/pdk.bzl),
which has `binary_proto`'s compile write a path of its own and the check of the
descriptor's quantities' kinds and dimensions write `<pdk>.binpb` from it, the
same bytes (below). `pdk.load`, `signoff.load` and the models' action read the
binary files, so that no program's runfiles hold the textprotos. An edit of a
comment writes the same bytes, so that no action that reads them runs again: in
a build of every sign-off table, one in gf180mcuD.txtpb reran 1,054 actions,
0.98 h of action time, every layout, planning, DRC, LVS, extraction and check of
the PDK, and one in gf180mcuD_signoff.txtpb 149, every sign-off, matching,
resistor current and high-voltage wells' report (the poly checks' have read it
since), where each now reruns its compile alone (commit 333a32fbf). A file that
doesn't parse fails at its compile, naming the textproto, the line and the
column, including a sign-off-only hazard placed in the descriptor
(`DescriptorSignoff` has no field for it); PDK-specific semantic checks —
quantity units and dimensions of every compiled file, conditionally required
figures (`high_voltage_wells.limits.above`), and a descriptor hazard misplaced
in `<pdk>_signoff.txtpb` — live in `//ledare/pdk:pdk_files_test`, which reads
the compiled `.binpb` files, and an error that names a PDK's file names its
textproto, which a human edits. The descriptor's quantities alone are checked on
the build path too, each of its field's kind and dimension, since a spec reads
them by name, `pdk()` (specs.md, "Every Quantity field of every proto states its
dimension and its kind, ..."): `ledare_pdk_descriptor`, the target that every
reader of a PDK package's descriptor names, compiles the textproto to a path of
its own and has `//ledare/params:check_quantities` (in Rust) write the public
`<pdk>.binpb`, the compiled bytes unchanged, once each quantity passes, so that
no reader, `ledare_pdk`, the pool answers or the models' and sign-off
configurations, reads one that it refused, and the descriptor's path and bytes
are as before; the test still holds them with the other files'. Each compile of
a descriptor or a sign-off file passes only its own `proto_library`'s transitive
descriptor sets (`pdk_proto` alone for descriptors), so that an edit of
signoff.proto reruns no descriptor's compile. The descriptor and sign-off
textprotos are private to their PDK's package, `pdks/<pdk>`
(`exports_files(..., visibility = ["//visibility:private"])`), as Bazel 9
exports to every package a source file that a rule names, so that a target
elsewhere that names one fails with a visibility error, and in the package only
the compiles read them: an aquery finds no other action with one among its
inputs or runfiles (commit 333a32fbf). A block's parameters and requirements
reach its programs written again by an action, its parameters also where the
block merges no values (blocks.md, "`ledare_block` states a block's loading-time
facts, ..."), as textprotos, the format of every block's built parameters; the
other textprotos are goldens, qualification tables and fixtures, each read by a
few tests, and sweeps' inputs, which `bazel run` reads. *Rejected:* the
textprotos in the runfiles, as they were (an edit of a comment reran every
program that loads them); protoc's `--encode` (its errors name the file as
`input`, `input:3:9`); a Python compiler per message (Python on the build path,
and duplicated textproto compilation beside `//tools/proto:binary_proto`); the
textprotos visible, as Bazel exports them by default (a target elsewhere could
read one again, and rerun on every comment, without a word); a block's built
parameters compiled too (every reader of a block's parameters, the merge, the
sweeps and the tools that print them, reads them as text, and writing a block's
file again spares as much).

**The devices that ngspice builds of each subcircuit cell are a file of their
own per PDK, `<pdk>_cell_devices.txtpb`, of a message of their own
(cell_devices.proto, which pdk.proto doesn't import), which only the simulator's
deck writer loads, so that an edit of it, or of its message, reruns no layout,
DRC, LVS or extraction.** Every deck's capture of the operating point names each
device's noise by them (ledare/toolbox/ngspice/docs/decisions.md, "Every
simulation keeps an operating point ..."), as ngspice saves by exact name and
builds each subcircuit's devices under names of the models' own (SKY130's
`msky130_fd_pr__nfet_01v8`, GF180MCU's `m0`, a voltage-dependent resistor as a
behavioural source, "brend"); `binary_proto` compiles each, and
ledare/pdk/cell_devices_test.py holds each to what ngspice builds of every
subcircuit cell of the PDK's classes, an `extracted_cell` too, one entry of each
and of no other. The descriptor, and the code that pdk.proto generates, are
inputs of the drawing, the fill, the extraction and LVS, and of every program
that links pdk.proto: as a field of the descriptor's `Simulation`, the fact
reran the OTA's layout, fill, extraction and LVS on both PDKs and 83 Rust
compiles, where in a file of its own only the planning and the simulations rerun
(the merge request that made the change listed both builds' actions).
*Rejected:* a field of the descriptor (above); the names read from the models by
the planner (planning has the descriptor alone, no copy of the models); names
guessed from the cell's (GF's MOSFETs' `m0` is no guess, and a resistor's
elements are the PDK's choice).

**A PDK's figures are quantities, each in the unit that its file states and of
the kind and dimension that its field states, which
`//ledare/pdk:pdk_files_test` checks on its compiled descriptor, sign-off file,
cell-devices file and estimates, and the check that writes its compiled
descriptor, on the build path; its layout rules stay whole nanometers, and a
number of no unit, or a setting of the netlists, stays a double** (units step 3,
proposals/done/units.md). A figure is a `ledare.Quantity`,
`nominal_supply { value: 1.8 unit: "V" }`, wherever pdk.proto, signoff.proto,
high_voltage_well_rule.proto and estimate_part.proto state a figure, and a
field's name doesn't give its unit, which the quantity states: a class's supply,
a resistor class's sheet and end resistances (`ohm/sq` and `ohm`), a MIM's
`density` (`F/m^2`, stated in `fF/um^2`), the models' temperature and their
diffusion's `diffusion_sheet_resistance` (`ohm/sq`, as a sheet resistance is per
square, decisions/specs.md, "A square, `sq`, is a number, ..."), a mismatch's
`coefficient` and `pair_coefficient` (`%*um`; GF's `par_r`, `0.021 um`, as GF
writes it, is 2.1 % µm), each voltage figure's `at_most`, each electromigration
column's temperature, its limits (the next entry) and its resistances `typical`,
`high` and `low` (Ω, of a square or of a cut alike, which one field states of
either), a resistor's and poly's current `at_most` (`A/m`, stated in `mA/um`),
the narrow poly's `drop` (mV), the hot carriers' `per_square` (nA), the MOS
capacitors' `at_most` (`um^2`), the high-voltage wells' `above`, and a stress
estimate's `kvth0` (`V*m`), `ku0`, `wkvth0`, `wku0` and `reference` (m). Each
file states each figure in the unit that it stated it in, and each reader reads
it through `value_in` in the unit that it read before, which is then exactly the
stated double, so no figure, layout or report moved but where a report holds the
PDK's message itself (the high-voltage wells' report holds the rule). A figure
that a source doesn't give, as SKY130's bidirectional limits, is unset, where it
was 0. `//ledare/pdk:pdk_files_test` calls `quantity.py`'s `check` on every
compiled PDK binary proto (and holds conditionally required figures and
misplaced descriptor hazards), so that a figure without its value or its unit,
or in a unit of another dimension or kind, fails the PDK test suite, naming the
textproto and the field's path, while keeping the compile itself on C++
`//tools/proto:binary_proto` with no Python on the build path; the PDK's files
are no block's parameters, which parameters.py checks where they are read
(specs.md, "parameters.py calls the loader's checks ..."). The descriptor, whose
figures a spec reads by name, is also checked where the build compiles it:
`ledare_pdk_descriptor` compiles it to a path of its own, and
`LedareCheckQuantities`, in Rust, writes the public `<pdk>.binpb` from it, the
same bytes at the same path, once each quantity is of its field's kind and
dimension, so that every reader of the descriptor reads only a checked one and
none reruns; `ledare_pdk` checks one that no such target did, for its own
readers. The sign-off file, cell-devices file and estimates, which their tools
read in units that the tools name, stay with the test. What stays a number: the
layout rules in whole nanometers (`*_nm`), which layout code reads exactly, as
the proposal's "What stays out" keeps lengths; the numbers of no unit, ratios,
fractions, multiples and counts (`supply_scale`, `at_most_squares`,
`least_multiple`, `least_width_multiple`, `contact_ratio`, `max_aspect_ratio`);
and `Simulation.length_unit_m`, the netlists' unit of length, 1 or 1e-6, a
setting of their format that every netlister and copy of the models scales a
length by, not a figure that a source states or a check holds. *Rejected:* the
check in `pdk.load`, `signoff.load` and the estimates' loader (each program
would check each file at each load); the check in the readers' `value_in` alone
(a figure that nothing reads would pass, and one read late would fail late);
keeping a Python textproto compiler solely to run `quantity.check` during
compilation (puts Python back on the build path of every target reading a PDK
binary proto; the descriptor's build-path check is Rust, beside the compile);
every figure restated in its normative unit (the files would no longer read as
their sources state them); `length_unit_m` a quantity of `m` (every reader would
read it in meters again, and a file could state the format's setting in µm,
which would read as another format); the descriptor's check a validation action,
as its name's is (a reader would run beside it, `--norun_validations` or a
reader in the exec configuration would skip it, and the targets that read the
descriptor's own target, the pool answers and the models' and sign-off
configurations, would carry none).

**A current limit's figures are of the dimension of its layer's kind, a current
per length of a conductor's width, `mA/um`, a current of a cut layer's, `mA`, so
`CurrentLimit`'s three fields state "any", and `Tech` reads each in the unit of
its layer's kind, refusing the other.** tech.rs reads every figure of the
electromigration limits through the crate `quantity` where it makes a `Tech`, so
that a descriptor whose limit is of the other kind's dimension, or not whole,
fails every layout and check of its PDK, and a column that Ledare's estimates
add, when the check makes its `Tech` of the filled descriptor; a cut is a layer
of the layout's `cuts`, which `Tech` holds already, and each accessor gives the
figure in mA a µm or a cut, as before. Python that scales or compares a column's
figures (check_estimates.py, the derating of electromigration/limits.py) keeps
each figure's own unit, comparing two of one layer in the cooler's. *Rejected:*
a field for each kind, `unidirectional_per_width` and `unidirectional_per_cut`
and so on (six fields, of which a limit sets three, each restating its layer's
kind, which could disagree with it); the wires' and the cuts' limits in two
lists of two messages (every column of every file rewritten, and a reader still
finds a layer's list by its kind); the kind's dimension checked by the compile
(it would read the layout's cuts, which is `Tech`'s reading).

## Sign-off

**Ledare cites foundry rules and describes its checks in its own words.**
Sign-off, estimates and their comments identify the rule or document location
and retain the published figures. The DRC ledger holds verbatim excerpts. Ledare
tests compare guideline classifications and purposes against the cited ledger
entries. DRC reports can still show the published wording from the DRC package.
*Rejected:* repeating the manual in Ledare's source to make each check
self-contained, which duplicates the source of reference.

**Each PDK has a rules index that answers published guidance, every ledger
guideline and every case its DRC ledger leaves for Ledare.** `<pdk>_rules.txtpb`
records intent, technique, check and outcome, or a whole-row answer for the
chip, a feature the descriptor cannot draw, or an unchecked case with why, and
the PDK's facts that the coverage test reads, as the section of pdk_rules.md's
inventory that lists its guidance ("Ledare's Python names no PDK, ...", above).
A `has` check names an implemented (`tool`) entry in the PDK's compiled
`PdkList` (`:list`) or one of Ledare's own invariant checks: the four invariant
exceptions keys (`drops`, `matching`, `postlayout`, `symmetry`) and the three
checks that no block lists, `Layout.finish` (the drawing program's `finish`
checks), `lvs`, Ledare's LVS, which every layout passes, and `extraction`, whose
fixtures hold the rule (signoff.md, "Ledare's extraction is tested against a
PDK's extraction rules, ..."); any reference to an `unimplemented` entry in
`PdkList` is refused. A check supplied by the package cites its ledger entry;
later work names a step in `rules_steps.txtpb`. The per-PDK coverage test
requires the proposal's guidance rows, each applicable flagged rule's row, every
guideline ledger source, and every case of an applicable partial or uncovered
entry. The index records source keys and fingerprints for guidance. It reads the
published wording, kind, and purpose attributions from the ledger and reads
proposal-backed evidence from the cited line. A change to that evidence needs
review before its fingerprint is updated. A case whose ledger key contains
published prose cites the key by its fingerprint. Storing a copy in the index
would duplicate upstream wording in Ledare. A claim about the guideline deck
must cite a coded guideline entry. Applicability uses required GDS pairs and
device classes, any-of groups, and named areaid/coreid markers; prose scope
names alone do not prove applicability. An absent answer must name a missing
required feature or every option of a missing any-of group. The test resolves
references and rejects stale answers; a resolved `has` key is a reviewed claim,
not proof of its implementation. The package owns completeness of IDs against
the pinned manuals and their keyword sweep, so the index owns Ledare's different
question: what its layouts can reach and what holds it. A figure chosen by
Ledare is named as its own; lack of a PDK figure alone is no impossible answer.
*Rejected:* folding these rows into the sign-off file (most are intent,
technique or outcome, not hazards); a handwritten ID list in Ledare (a missed
manual rule could stay missed); a shared completeness verdict in the DRC package
(other users may draw other layers and classes).

**A PDK lists its sign-off checks and simulation pools on `ledare_pdk` through
`ledare_check`, `ledare_check_tool` and `ledare_pool`, compiled into a path-free
`ledare.PdkList` binary proto (`ledare/pdk/list.proto`), replacing the fixed
hazard catalogue as step 2 moves readers onto it.** Defined in
`ledare/pdk_checks.bzl` and re-exported from `ledare/pdk.bzl` so a PDK package
needs one `load`, each `ledare_check` entry states its key (defaulting to its
target name, matching `[a-z][a-z0-9_]*` so every key works in `--test_filter`
and as a Bazel output group), sign-off table `title`, default `basis` (`rule` or
`guideline`) with optional per-item `item_basis`, exceptions traits
(`shortfall_uses_figure`, `reads_layout`, `reads_spec`, `opt_out`,
`opt_out_follows`, `unfinished`, `circuit_mode`), optional omission words
(`left_out` and `left_out_guidelines`, replacing `Signoff.left_out` for
PDK-listed checks), and exactly one entry kind: a `ledare_check_tool` target
(`tool`), an `unimplemented_reason` (no verdict, no exceptions, never
`unfinished`), or a guideline held by the block's spec (`spec_held`, taking a
`ledare.Holds` tag, `source`, optional `ledger_key` and stated or
package-reading purpose attributions, with no tool, replacing
`Signoff.spec_held_guidelines`). Omissions that a PDK records for Ledare's own
invariant checks (such as GF180MCU's MP.3–MP.12 notes on `matching`, which no
`ledare_check` entry may declare) live in `PdkList.invariant_left_out` (keyed by
invariant key, populated on `ledare_pdk` via `matching_left_out` and
`matching_left_out_guidelines`), keeping every sign-off table omission in one
list proto. Each `ledare_pool` declares a layout simulation pool
(`electromigration` or `channel`), its `opt_out_key`, its planning `figures`,
and the `estimates` its planning reads. In step 2, `ledare_check_tool` is closed
to today's three toolbox shapes (`drc`, `signoff`, and `pool_check`) so that
folding the per-check targets preserves today's action command lines and disk
cache hits; a `pool_check` tool states the readings that its program reads
(`readings`, required), one of those that the pools' readings program writes
(`POOL_READINGS`) and, of a program that states its own, that one: every pool
check's program of the toolbox states it via `PdkCheckProgramInfo`
(`check_program`, forwarded through `exec_program`), so that the map of Ledare's
unmoved programs to their readings, `_LEDARE_POOL_PROGRAMS` in
ledare/pdk_checks.bzl, went with its last entries in step 2's 2.16; a program
that states none, as a PDK's own wrapper of one, is held at its run, where each
readings file states its kind and every pool family's program refuses another's
(signoff.md, "Each check's readings file states its kind, ..."). Its readings
name its run's report, so that which entry of the tool the list puts first
changes no run (signoff.md, "Every check of a layout is a build action ...");
moved toolbox pool-check programs (`voltages`, `diode_bias`,
`high_voltage_wells`, `resistor_currents`, `preferred_resistor_currents`,
`poly_currents`, `narrow_poly`, `hot_carriers` and `electromigration`) read
their per-tool configuration files via `--config` (in the tool's `config` order)
in place of `--answers` / `--signoff` and `pdk.signoff`, with
`hot_carriers_config` compiling a PDK's `ledare.HotCarriers` and filling it from
its estimates in Rust
(`//ledare/toolbox/signoff/hot_carriers:fill_hot_carriers`, writing
`ledare.HotCarriersConfig`, parity-tested against `check_estimates.filled`) in
place of the `"hot_carriers"` `ANSWERS` set, and the electromigration tool
filling its configuration, `electromigration_config`'s compiled
`ledare.Electromigration`, a copy of the descriptor's limits, for each block, as
the `"electromigration"` set's file was: its `block_filler`
(`//ledare/toolbox/signoff/electromigration:fill_electromigration`, in Rust,
parity-tested against answers.py), which a block's sign-off reports run once a
block (`<block>_<pdk>_electromigration_config.binpb`, or of another run of the
family `<target>/<key>/config.binpb`, beside the run's report, so that two such
tools' files don't meet; `LedareElectromigrationConfig`), fills it from the
estimates that the pool's planning reads, its entry's, as the block takes them,
then from the tool's own `estimates`, sky130A's licon figures, writing
`ledare.ElectromigrationConfig`, so that its run keeps compiling one of each
block's (proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.16);
`ledare_check_tool` holds a `block_filler` to a `pool_check` that plans its pool
and its `estimates` to fill `"signoff"`, answer its `readings` and plan nothing;
with `voltages_config` filling a PDK's `ledare.Voltages` file from its
`ledare.EstimatePart` files in Rust
(`//ledare/toolbox/signoff/voltages:fill_voltages`, writing
`ledare.VoltagesConfig`) and replacing the `"voltages"` `ANSWERS` set, and
`resistor_currents_config` compiling a PDK's `ledare.ResistorCurrents` textproto
(or `.binpb`) and filling it from its `ledare.PdkEstimate` read-part files in
Rust (`//ledare/toolbox/signoff/resistor_currents:fill_resistor_currents`, for
either `resistor_currents` or `preferred_resistor_currents`, parity-tested
against `check_estimates.filled`) without naming Ledare's internal proto
targets, while `config_agreement_test` in each toolbox family package holds each
PDK's split configuration equal to its catalogue and table answers until 2.18
drops the catalogue copies, the electromigration tool's limits to the
descriptor's `signoff.electromigration`, which keeps them, as a pool's identity
hashes the descriptor, and its filling, of a block that takes every planned
estimate, to the table's answers; a tool's `memory_mb` is the block's sign-off
reports' to refuse, that run alone; a generic program interface for a PDK's own
checks, a per-block-and-PDK manifest (which nothing would read yet), and a
public `checks` attribute on `ledare_sweep` are deferred. During step 2, every
hazard that is unchecked today is listed by its PDK as unimplemented
(`unimplemented_reason`) with today's reason; per decision 27 (2026-12-04),
unimplemented entries never render as rows among findings and instead appear
only in the closed bottom section ("Unchecked by the PDK") of the Markdown
sign-off table and sign-off view, while pruning inapplicable hazards per PDK
remains a separate later change for review. `narrow_poly` is classified as
`basis = "guideline"` on both bundled PDKs (`gf180mcuD` and `sky130A`), while a
downstream PDK may still declare it as a rule (confirmed in decision 30,
2026-12-04, matching `Signoff.narrow_poly.guideline = true` and the sign-off
table's Guidelines part, after confirming that no exceptions file in `blocks/`
or `ledare/tests/` listed a `narrow_poly` entry), so accepted `narrow_poly`
shortfalls use `guideline_decline` rather than `known_violation`. The list
rules' attribute names stand as declared (decision 29, 2026-12-04). Sweep
entries stay per key. Analysis on `ledare_check`, `ledare_pool` and `ledare_pdk`
refuses Ledare's reserved keys (`symmetry`, `drops`, `matching`,
`matching_guidance`, `postlayout`, `lvs`, `extraction`, `layout`,
`Layout.finish`, `fill_removed`, `fill_mirrored`, `gaps_alike`, `g13`,
`g13_end_cap`, `g13_enclosure`, `g13_space`, `rows_diff`, `rows_poly`, `spec`,
`signoff`, `default`, `pdk_names`, `quantity_dimensions`, `ty`,
`gate_artifacts`, `guidelines`, `transient_figures`), keys beginning with `_`
(hidden Bazel output groups) or `estimates_` or ending with `_estimates`
(colliding with exceptions extraction's per-PDK estimate outputs), keys that
fail `[a-z][a-z0-9_]*` (such as commas or leading `-` that collide with
`--test_filter`), duplicate check keys, duplicate pool kinds or pool opt-out
keys, a pool naming an estimate not declared on its `ledare_pdk`, a pool's
`opt_out_key` on any check entry that does not plan that pool, more than one
distinct tool claiming to plan the same pool (while multiple entries sharing one
configured tool share one run), a tool that reads an undeclared pool kind, and
invalid `opt_out_follows` targets (dangling keys, follow chains, or
unimplemented targets). `ledare_pdk` compiles `<name>_list.binpb` from
Starlark-emitted textproto via `//tools/proto:binary_proto` (no Python on the
build path) and exposes it on `PdkInfo.list` and `OutputGroupInfo.list`, leaving
`DefaultInfo` descriptor-only and keeping `list.proto` free of execution-root or
runfiles paths so one binary serves both build actions and tests without
invalidating when a tool binary or configuration file changes. *Rejected:*
adding the list rules to `ledare.bzl` (already over 11,000 lines); compiling the
list in a new Python program (new programs are Rust or Starlark); an open
PDK-own tool command-line interface in step 2 (would force command-line churn
before folding); encoding execution-root paths into `PdkList` (would force two
files per PDK and couple list metadata to tool paths); keeping
`spec_held_guidelines` and `left_out` in separate side messages (splits a PDK's
check metadata across multiple lists); allowing `matching` as a `ledare_check`
entry to carry its omissions (weakens the invariant boundary); pruning unchecked
hazards inside step 2 (mixes table-content changes with structural migration).

**A PDK answers each check that its list names, in the configuration of the tool
that runs it: by a deck and its rules in the DRC tool's judge configuration, by
the figures that Ledare's check reads, each with its source, in the check's
tool's configuration, or as unimplemented in the list, with a reason. Ledare
never presents a figure that it chose as the PDK's
(proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.18).** A hazard is
something that sign-off checks and that a block's own layout or circuit can
break. Its answer is a message of its own, in signoff.proto, whose oneof
`answer` is, in this order of preference:

- `deck`: one of drc's configured decks, which DRC's action runs, and the rules
  of it that report the hazard, by the names that the DRC report gives them
  (`DrcRule.name`), in the DRC tool's judge configuration (`DrcJudgeConfig`,
  ledare/signoff/drc/judge_config.proto: each hazard beside `drc` that a deck
  answers, by its key, with the deck, its rules, its source and whether it is a
  guideline), which only tests and the tables read: the conformance suite
  (below), and a block's DRC test, which judges a rule that the answer claims
  under the hazard's key (signoff.md, "The DRC test reads `drc` and each hazard
  that a deck answers under its own key, ..."); SKY130's own KLayout deck names
  the 13 Table Ig outputs, while a deck dedicated to one hazard could name none
  of its rules;
- `limits`: what a check of Ledare's reads, with `source`, the document that it
  comes from: the hazard's figures, each with a comment beside it that names its
  rule, as the layout rules' comments do, or, of a rule that states no figure,
  the rule (GF180MCU's well bias, LU.9 and LU.10), in the configuration of the
  tool that checks it: the sign-off tool's for its fourteen
  (`SignoffToolConfig`), each pool check's for its own, and the descriptor's
  four that a program which draws or simulates reads (`DescriptorSignoff`, "A
  sign-off answer is in a file that only its readers load, ...", below);
- `unchecked`, with the reason, in a tool's configuration where the tool runs
  and says why it doesn't hold the hazard (what the PDK doesn't publish,
  "SkyWater's latch-up rules are under NDA", or why the hazard doesn't apply);
  and where nothing checks the hazard on the PDK, the list's entry
  (`ledare_check(unimplemented_reason = ...)`), with its reason, which every
  sign-off report begins with as unchecked.

`guideline` marks an answer whose source states it as a guideline. Which checks
a PDK answers is its list's (`ledare_pdk.checks`), not a message's fields: a PDK
that lists no entry of a hazard answers nothing of it, and a new hazard fails no
PDK that doesn't list it. So nothing finds the hazards by reflection: the crate
`catalogue`, `hazards.rs` and `hazards.py`, which read them from `Signoff`'s
fields, and `pdk_catalogues_test`, which held every PDK to answer every one,
went with the catalogue in 2.18. Each tool's configuration rule validates its
own answers, as `signoff_tool_config`, `drc_judge_config` and the pool checks'
configurations do, and each tool's agreement test holds the copies that it
shares with the descriptor. A floating gate and a floating conductor are no
hazards, but Ledare's invariants on every PDK, as shorts and opens are. No PDK's
answer extrapolates, as the electromigration check fails a use hotter than every
column of limits rather than extrapolate; what a PDK doesn't publish, Ledare
estimates in a file of its own, named as Ledare's in every result that rests on
it ("Estimates", below). The principle was "Every PDK answers every hazard of
`Signoff`", each hazard a field of the catalogue that every PDK set, until 2.18;
its last sentence was "Ledare never chooses a figure that a PDK doesn't publish"
until the user restated it on 2026-10-31 (proposals/done/estimates.md, "The
principle, restated"), as it left each gap unchecked, a silent zero that a
search pays nothing for: "Ledare shouldn't make up PDK numbers to go along with
actual PDK data, but Ledare could provide the tooling for the missing PDK data".
*Rejected:* keeping the catalogue as a projection of the tools' files that a
test holds equal (every answer written twice, and a file that no run reads);
every PDK answering every hazard of `Signoff` through its list, each unlisted
one an entry that says so (a downstream PDK would declare entries for checks
that it never runs, and a new hazard would fail every PDK again); and from
proposals/done/signoff.md, "A catalogue of hazards": a hazard's figures in
`LayoutRules`, as `max_tap_distance_nm` was (the rows draw by the tap distance,
but the check is what it serves, and a hazard's figures would be split between
`layout` and their own message); in `DeviceClass` (it states what generators and
netlists ask for, and would grow with what none of them reads); an optional
field per hazard, unset for unchecked (the silent default that
`max_tap_distance_nm`'s 0 was: "a PDK without a latch-up distance allows any",
without a word); a deck answer inferred from descriptions' trailing rule names
(a convention the deck need not keep). The DRC package's own rules are written
once for each PDK. A rule that reads nets rebuilds them from the GDS, as a deck
does. Hazards remain Ledare's answers, checked on Ledare's nets where their
checks read them; the package's own decks answer no Ledare hazard today.

**A reader that requires a hazard's figures validates its answer through
`pdk.figures.required`.** An unset answer, a deck, an unchecked answer or empty
figures raises the reader's error, naming the PDK and hazard. Readers that
support unchecked answers handle them first; each reader still validates the
particular rules that it needs. The accessor is a library apart from the
catalogue, importing no sign-off messages or judging code, so layout code can
use it without loading signoff.proto. *Rejected:* separate answer-form checks in
each reader (a missing answer once read as unchecked); the accessor in the
catalogue (layout actions must not contain its judging code).

**A sign-off answer is in a file that only its readers load, as a report is, and
its message in a proto that only they import, its tool's configuration since
step 2 of proposals/done/pdk_packages.md: a PDK's descriptor holds the answers
that a program which draws or simulates reads, and each tool's configuration
every other, so that an edit of an answer reruns its own check's actions and
tests alone (decided by the user, 2026-10-30, editing 2a's `Pdk.signoff`; each
answer in its tool's file since proposals/done/pdk_packages.md's step 2, the
catalogue deleted in 2.18).** The descriptor's `signoff` is a
`DescriptorSignoff` (pdk.proto), whose fields, `IN_DESCRIPTOR` (pdk.py), are the
descriptor's hazards, each by its reader: the tap distance and, since step 8c,
the matched cuts, by which the rows draw (`Tech.tap_distance`,
`Tech.matched_enclosure`); the voltage figures, by which `Conditions.resolve`
caps every supply that a test states (`supply_cap`), in every program that
resolves a condition: the spec checks', the symmetry and electromigration
checks' planning, the children's tests; and the electromigration limits, which
the pool's planner reads (`conditions_of`, which plans nothing for a use whose
temperature they don't cover), and so every check of the pool. Every other
answer is in the configuration of the tool that checks it, compiled where the
PDK's package declares the tool, and given to its runs as their `config`
(`ledare_check_tool`): the sign-off tool's fourteen (`SignoffToolConfig`, "The
sign-off program reads its tool's own configuration, ...", below), each pool
check's own, the DRC tool's judge configuration, which its runs don't read and
only the DRC test and the tables do (signoff.md, "The DRC package configures
each PDK's decks ..."), and the matching invariant's configuration on
`ledare_pdk.matching` (`ledare_matching_config`, ledare/pdk_matching.bzl), the
PDK's matching figures filled from its estimates of `matching` and poly's
resistance per square, which the matching report, its test and the tables read.
Where a tool copies an answer of the descriptor's, as the sign-off tool the tap
distance and the matched cuts, its agreement test holds the copy equal. No
program loads a PDK's whole set of answers: the catalogue,
`<pdk>_signoff.txtpb`, which every program that read an answer carried whole,
went in 2.18, its last readers each given its own configuration first ("A PDK
answers each check that its list names, ...", above), and `ledare_pdk` writes no
`PdkManifest.signoff` since. The field stayed in manifest.proto until a change
that rebuilt every program that links the manifest anyway, as dropping it reruns
their actions, every LVS, extraction and layout among them: step 6.3 of
proposals/done/pdk_packages.md, whose body of cards reran them, removed it, its
number (4) and name reserved. `ledare.pdk.signoff` (ledare/pdk/signoff.py), a
test-only library, reads the files of a bundled PDK that Ledare's tests read
through `//pdks/<pdk>:<pdk>_signoff`, and gathers each hazard's answer of them
into an estimate's figures (`answers`), so that a test fills them from an
estimate as the tools' fillers do, or breaks one in a fixture. The messages of
the answers are signoff.proto's, and pdk.proto imports nothing of it, so that no
program that draws, plans or simulates imports their generated code, only the
programs of the checks that read them and, of the tests of a layout's checks,
those whose verdicts read the PDK's answers, the DRC and sign-off tests, through
their program, the answers program (signoff/answers_tests; signoff.md, "The
tests of a layout's checks whose verdicts read the PDK's sign-off answers have a
program of their own, ..."). The high-voltage wells' rule, which its check's
report holds too, is a message of a file of its own,
high_voltage_well_rule.proto, which signoff.proto imports, so that the report's
readers load none of signoff.proto. A cquery found it so (commit 333a32fbf), and
each block's `name_signoff_imports_test` holds it of its layout generator and of
the programs of its checks that don't read signoff.proto's messages, as
ledare/pdk's `signoff_imports_test` does of the programs that every block's
checks share, and ledare/signoff's `reading_signoff_crates_test` of the other
tests' program, signoff/reading_tests, by the crates that it links
(ledare/dependency_test.bzl); signoff.proto stays the hazards' messages' and
estimates' file, so the tests stay. In a build of every sign-off table, a new
message and field of `Signoff` in pdk.proto reran 2,513 actions, 3.8 h of action
time, every planning, layout and check of both PDKs, where in signoff.proto they
rerun 261, 0.29 h, and no planning (commit 333a32fbf). An edit of an answer in a
tool's configuration reruns that tool's runs and the tests and tables that read
its file, and no layout, DRC, LVS, extraction, planning or simulation, where an
edit of a value of the descriptor reruns every layout and every check of both
PDKs, as the blocks' generators load both descriptors
(proposals/framework_feedback.md, "An edit to a PDK's descriptor reruns every
block's layout checks"); an edit of the DRC tool's judge configuration reruns no
DRC. A step that builds a check answers its hazard in its tool's configuration,
with its message in signoff.proto; an answer moves to the descriptor, and its
message to pdk.proto, only where a program that draws or simulates comes to read
it. It extends signoff.md's "A report is in a file that only its readers load"
from reports to figures. *Rejected:* every answer in the descriptor, as 2a had
them (an edit of a figure that one check reads reran every program); the split
by kind, every answer but the tap distance in a sign-off file, as commit
62b8bf346 proposed (the supply cap reads the voltages in every planner, and the
pool's planner the electromigration limits, so that every planner would load the
file, and an edit of any answer in it would rerun every planning action, the
larger part of what a descriptor's edit reruns); a PDK's sign-off file of every
other answer, which every check's program loaded whole until step 2 (an edit of
one check's answer reran every check that read the file, the matching reports of
both PDKs among them, and a downstream PDK had to answer every hazard in it,
whichever checks it lists); the voltages in a file of their own, beside the
models that every simulating program loads (an edit of them would spare only the
layouts and their DRC, LVS, extraction and matching, for a third file);
`pdk.load` merging a sign-off file where a target has it (a program's answers
would depend on its dependencies, and a check without the file would read an
empty answer); the messages in pdk.proto, as they were until commit 333a32fbf
(above); `Pdk.signoff` a `Signoff`, with pdk.proto importing signoff.proto (an
import cycle as the files stand, as signoff.proto imports pdk.proto; with the
messages that both use moved, every program would import signoff.proto's
generated code); the loader in pdk.py (every program imports it).

**The sign-off program reads its tool's own configuration, a `SignoffToolConfig`
of each PDK's, `pdks/<pdk>/<pdk>_signoff_tool.txtpb`, filled from the PDK
package's estimates into the tool's `config`, in place of the catalogue filled;
the catalogue and the descriptor keep their copies of what it holds until step
2's 2.18, held equal by a test, and its report keeps its bytes and its name
(proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.17).** The message
is the framework's (ledare/pdk/signoff_tool.proto), as the sign-off table reads
each run's configuration from 2.18. It holds the fourteen hazards that the
program checks, each of the catalogue's message of its name, in the catalogue's
order, by which the report records the estimates that the checks held:
`tap_distance` and `matched_cuts` copied from the descriptor, whose bytes a
pool's identity hashes whole, and the other twelve from the sign-off file. It
holds too what the program's report carries of the rest of the catalogue, so
that every report keeps its bytes and none of its readers, the tables, the
views, the sign-off tests and the sweeps' entries, reruns: the package's
matched-cut guidelines (`package_guidelines.matched_cuts`), by which the program
judges the matched cuts that it finds; every hazard that the catalogue, filled
from these hazards' estimates, answers as unchecked, with its reason, in the
catalogue's order, gf180mcuD's `high_voltage_wells` and `aging` among them, with
which the program begins every report (`unchecked`), a projection that 2.18
replaces or drops with the report's field; and the fills' records in their
order, which only the fill writes. The PDK's `signoff_tool`
(ledare/toolbox/signoff/tools.bzl) takes its file, its descriptor and its
estimates. Its `<name>_config` compiles the file, a textproto, itself, as
`voltages_config` does, so that a PDK package outside Ledare needs none of
Ledare's internal schema targets (a compiled `.binpb` is taken too). It fills
the file from the estimates of the six hazards whose estimates filled the
`signoff` answers set (`SIGNOFF_ANSWERS` in ledare/pdk/answers.bzl), as that set
was (answers.py's `--signoff-tool`, `check_estimates.filled`, which fills a
hazard by its field's name), and from no other's, so that the move fills nothing
that the set left unfilled; the tool's `config` is that one file, which the run
gives the program (`--config`) where it gave the set's file (`--answers`), its
report under today's name, the user's choice 1 of the design's "What is left to
decide". The program reads whether a hazard runs from its answer's member and
records the estimates in its configuration's order, linking none of the
catalogue's reflection (`hazards_rust`), its report's beginning of it
(`report_rust`), or `SignoffAnswers` (`program_catalogue_crates_test`). The
tool's agreement test
(`//ledare/toolbox/signoff/program:signoff_tool_agreement_test`) holds each
PDK's own file's fourteen hazards and guidelines to its whole catalogue's, and
the configuration that its list wires, filled, to the `signoff` answers set: the
hazards, the unchecked hazards in their order, the guidelines and the fills,
which is what the program read before; the set stays for it and the tests that
read the catalogue filled until 2.18 deletes `ANSWERS`. The move reran every
`LedareSignoff` and `LedareCircuitSignoff` action, the program's path being in
each, and their reports kept their bytes. *Rejected:* moving the fields out of
the catalogue and the descriptor (removing the descriptor's would change every
pool's identity, plans and readings, and the table would read each run's
configuration family by family, 2.18's change over four PRs, rerunning every
table in each); the program computing the unchecked hazards from the catalogue
(it would keep reading the file that 2.18 deletes); listing only the hazards
outside the fourteen as unchecked, which the program would merge with its own
answers in the catalogue's order (it would need the catalogue's order of every
hazard); a filler of its own in Python (no new production Python: answers.py is
edited, and one rewritten would be Rust); renaming the reports
`<target>/<key>.binpb` (their readers have their paths in their actions' keys,
and would rerun); deleting the `signoff` set with the move (its tests and the
agreement test read it until 2.18); filling the configuration from the estimates
of all fourteen hazards (an estimate of another, as a downstream PDK's of its
guard rings, would fill an answer that the report still lists as unchecked,
which the review of the first draft found); the PDK compiling its file with
`binary_proto` (the schema target is Ledare's internal one, which a package
outside Ledare can't name, as the review found too).

**A deck's answer is checked on every PDK by a fixture that breaks the hazard,
drawn with Ledare's API from the PDK's rules: every rule that the answer names
must be one that the deck checks, and the deck must report one of them, or any
violation of a deck of the hazard alone, and no other rule.** A deck's answer is
a claim that nothing else checks: that the rules it names catch the hazard.
`ledare/signoff/conformance_test.py`, which each PDK's package declares for the
checks that its list names (`hazard_conformance_test` of
ledare/signoff/conformance.bzl, `//pdks/<pdk>:conformance_test`, since step 2's
2.18 of proposals/done/pdk_packages.md, a target for each PDK of pdks.bzl in
ledare/signoff before), with the tools that the layout tests get, checks each
fixture of `hazard_fixtures.FIXTURES` of a check that the list has an entry of,
whichever its kind, as the PDK answers its hazard, and skips the others, so that
a PDK that lists fewer checks is held to those alone, by DRC's code
(`drc_check.drc_report`) on the fixture drawn in the test, or by the sign-off
program's report of it, which the build writes (`conformance_fixture_files`,
step 15j of proposals/done/layout_in_rust.md):

- by a deck: that each rule that the answer names is one of the deck's, among
  every category of a KLayout deck's `drc.lyrdb`, violated or not; that the deck
  reports one of them, by its name (`DrcRule.name`), or any violation of a deck
  of the hazard alone; and no other rule, so that it is the hazard that the rule
  caught;
- by Ledare's check: a finding of the hazard that falls short, in the sign-off
  report as the sign-off checks' action writes it, to which the step that builds
  a check adds its own, as 5a's tap distance;
- as unchecked: the hazard in the report as unchecked, with its reason.

A hazard that a deck answers must have a fixture. So a PDK update that renames
or drops a rule that an answer names, or a deck option that drops it, fails, as
does a new PDK's answer that its decks don't back. A fixture breaks its hazard
one way, so it shows that one of the named rules catches it, not each: of
GF180MCU's 24 antenna categories, the antenna's trips `m1`'s, and the others are
held to the deck by their names alone. These fixtures test Ledare's hazard
answers; `drc` owns the fixtures that test each deck rule's ledger claim.
*Rejected:* a fixture per PDK, as GDS or code of its own (each new PDK would
draw each hazard again, and one drawn by the PDK's rules meets them, breaking
its hazard alone); a fixture per named rule (24 for GF180MCU's antennas, each a
layer and a kind of gate, for what a rename or a dropped rule fails already);
checking the answer's rules against the deck's source, as `antenna.rb`'s
`.output` names (the deck's own report lists what it checked, as it ran); the
blocks as fixtures (none breaks a hazard on purpose, so a block that passes says
nothing of whether a rule would catch it).

**A hazard that no check of Ledare's reads answers through one message,
`Hazard`; a check of Ledare's gives its hazard a message of its own, with what
it reads as `limits`.** `Hazard`'s answer is a deck or unchecked, as every
hazard's is until its check is built, and the antenna's stays so (GF180MCU's
KLayout deck, SKY130's own Table Ig antenna check). The step that builds a check
gives its hazard a message of the same shape, with the same field numbers
(`limits` 1, `deck` 2, `unchecked` 3, `guideline` 4, `source` 5, which
`DescriptorTest` checks), its figures as `limits`, or, for a rule that states no
figure, a message that names the rule: so the field's type changes and its wire
and text formats don't. Sixteen have their own, `TapDistance`, `WellBias`,
`Voltages`, `ResistorCurrents`, `HighVoltageWells`, `Electromigration`,
`TapContacts`, `ContactCoverage`, `RedundantCuts`, `MatchedCuts`, `DeviceSizes`,
`MosCapacitorArea`, `HotCarriers`, `SpeedCriticalFanout`, `ButtedTaps` and
`DiodeBias`, the last six hazards added with their checks. *Rejected:* a message
per hazard now (15 near-identical messages); a message of figures for every
hazard now (each check's figures decided before the check that reads them).

**A row of proposals/done/signoff.md's "What the PDKs don't publish enough to
check" is a hazard of its own only where no other check covers it, and otherwise
part of what it qualifies.** The hazards: aging (hot carriers, BTI and TDDB,
with the duty cycle of a gate's excursions that TDDB lifetime would allow, of
which a block may give its own figure to the voltage check), stress migration,
density gradients, self-heating and injection into the substrate, each unchecked
with what is missing. The rest:

- the voltages' (step 6): SKY130's lack of limits for a device's life is their
  kind; a junction's missing figure on GF180MCU and SKY130's missing |V_GB| are
  reasons among their figures; and breakdown, whose figures (GF180MCU's
  characterisation minimums, SKY130's high-voltage failure points) lie at or
  above what the voltages hold a device to;
- the well bias's: the n-well-to-substrate junction, no device of the circuit,
  which its check keeps reverse-biased at DC; and SKY130's latch-up rules under
  NDA, its reason;
- the resistor current's: the transient current, whose figure no source says is
  an average, an RMS or a peak;
- the matching test's: the matched-pair guidelines without a threshold, which
  the PDK's `left_out` names, for the table's matching line, since step 8b
  ("What a check leaves out of a PDK's sources is the PDK's answer, ...");
- none: SKY130's generic resistors, of which the descriptor has no class; a
  class of them would come with its figures or reasons.

So the sign-off table doesn't show "unchecked" beside a check that covers the
row. A row that the PDK answers unchecked is estimated where anything gives a
basis ("Estimates", below): SKY130's well bias, tap contacts, |V_GB| and matched
sizes by GF180MCU's rules, which the PDK's answers leave unchecked, GF180MCU's
junctions' forward bias by GF's own junction model ("gf180mcuD's forward bias is
0.3 V for every class and polarity, ...", below), and its poly resistors'
voltage by SKY130's range where its models are valid; GF180MCU's reverse bias
stays unchecked, as proposals/done/estimates.md's decision 9 gives it no
estimate. *Rejected:* a field per row (several are one PDK's, or a figure of
another hazard); none for them (the table would have nothing to show).

**A PDK's tap distance is per device class: rules of steps by the diffusion's
space to an n-well, each a figure that the PDK publishes for the class.**
`TapDistance.limits` gives each device class one or more rules, each a table of
steps from a space of 0 up, a flat limit one step, and a wider space never
allowing less; a rule of several steps gives the reach within which the space is
looked for (`well_space_within_nm`, GF180MCU's "within 50um"), as
`DescriptorTest` requires. The least that any of them allows at the diffusion's
space holds (`Tech.tap_distance`). Each class has its own figures:

- gf180mcuD's `core`, DF.13 and DF.14's 20 um for 3.3 V devices, and LU.3 and
  LU.4's 15, 30 and 50 um by y, from 0, 1 and 2 um, within 50 um (14.3.1), so 15
  um where an n-well is within 1 um of n-diffusion near it and 20 um elsewhere;
  its `thick_oxide`, DF.13 and DF.14's and LU's 15 um for 5/6 V ones, two rules
  of one step, as the manual gives both;
- sky130A's both 6 um, SkyWater's figure outside areaid.ld, the area that a chip
  marks low tap density, so that it holds a block wherever a chip places it
  (proposals/done/signoff.md, decision 4). The package's own deck holds every
  diffusion within 15 um of a contacted tap (LU.2, LU.2.1 and LU.3); Ledare's
  own fixtures that 6 um would refuse draw at 15 um (rows.md, "A fixture of
  Ledare's whose subject isn't the tap distance draws sky130A at Magic's 15 um,
  ...").

LU.1 and LU.2 are for devices in deep n-wells, and LU.5 for native NMOS, which
the descriptors have none of. The check is Ledare's (signoff.md, "The tap
distance is the furthest point's, ..."), as GF180MCU's deck codes no LU rule and
DF.13 and DF.14 to a diffusion's nearest point; the rows read it (rows.md, "A
row's taps hold it within its devices' tap distance ..."). *Rejected:* one
figure for every class, as `max_tap_distance_nm` was (it held 5/6 V devices to
20 um, which GF180MCU doesn't publish for them); a flat figure per class (no
place for LU's steps); a flat 15 um on gf180mcuD (simpler, and it holds
anywhere, but stricter than the rule wherever wells are 1 um or more away, and
another PDK's rule may have steps that no flat value states:
proposals/done/signoff.md, "Latch-up: the tap distance by its context"); DF.13
and DF.14 alone, as the deck checks them (to a diffusion's nearest point, so
that a long run with one end near its tap passes, and 20 um where LU.3 allows
15); sky130A's 15 um, as the package checks (it holds only where a chip marks
the block low tap density, 50 um or more from the pad frame, which no use
states).

**A PDK's well bias is its rules by their names, the n-well's and the
substrate's, which state no figure: GF180MCU's LU.9 and LU.10, a guideline;
SKY130's unchecked.** `WellBias.limits` (`WellBiasRules`, signoff.proto) names
the source's rule that puts an n-well on the highest potential (`n_well`) and
the one that puts the substrate on the lowest (`substrate`), which a finding
cites, and `source` the document; `DescriptorTest` requires both names of an
answer by them. It is in the PDK's sign-off file, which the sign-off checks'
program loads ("A sign-off answer is in a file that only its readers load,
..."). Reading the highest and the lowest as the roles of a block's ports,
`SUPPLY` and `GROUND`, is Ledare's check's, the same on every PDK (signoff.md,
"The well bias is held on the circuit, ..."), not the descriptor's:

- gf180mcuD's are LU.9 and LU.10 (14.3.1), among the guidelines that its deck
  doesn't code (drm_16), so `guideline` is set: they fail like a rule unless the
  block lists them (signoff.md, "Each process has separate Rules and Guidelines
  parts"), and the report and the sign-off table say "a guideline";
- sky130A's is unchecked: SkyWater's latch-up rules are under NDA (known_issues,
  "Latchup and soft design rules"); Ledare estimates it apart by GF180MCU's LU.9
  and LU.10 (`estimated_well_bias`, "Estimates", below), which its check holds
  there, named as Ledare's rough estimate.

*Rejected:* the roles in the descriptor (each PDK would restate Ledare's reading
of its rule, in the circuit's vocabulary, which no PDK publishes); the rules'
names in one list (a finding couldn't say which rule its body breaks); a message
without fields, the rule implied by the hazard (an answer by Ledare's check
names what it reads, as the catalogue's test's "empty figures" held every such
answer to until step 2's 2.18, and the table quotes it).

**A PDK's voltage figures are each class's and polarity's, a magnitude across
each pair of terminals, each a figure that its source states or unchecked with
why, with their kind: limits for a device's life, or where its models are
valid.** `Voltages.limits` (`VoltageFigures`, pdk.proto) gives each device class
an NMOS's and a PMOS's figures, `TerminalVoltages`: the gate to the source, to
the drain and to the body, the drain to the source, and each body junction's
forward and reverse bias, the same at the source and at the drain; and each
resistor and capacitor class one across its terminals. `kind` is `RELIABILITY`
or `MODEL_VALIDITY`, which the report and the sign-off table say
(proposals/done/signoff.md, decision 3). `Voltages.source` is the default
source; a `VoltageFigure.source` names its own where it differs, as the MIM's
electrical specification differs from the MOSFETs' design manual. The measuring
side records the sources of the actual limiting figures on each finding, never a
joined string that a reader must split:

- gf180mcuD's are its design manual's 14.1, reliability: the gate's DC maximum
  "to any other node of the FET", |V_GB| too, 3.63 V for thin oxide, 6 V for the
  thick oxide of the 6 V process, whose `nfet_06v0` and `pfet_06v0` the
  descriptor uses at 5 V (6.5 V is the 5 V process's, whose devices need the
  V5_XTOR marker; 6 V, the lower, holds whichever "6.5V/6V for 5V/6V process
  thick gate" means); V_DS at most Vddmax, 1.1 of the supply, 3.63 V and 6.6 V;
  the 2 fF/µm² MIM's 6.6 V (its electrical specifications, 6.2(c)); a junction's
  bias and the poly resistors unchecked, as the manual and the specifications
  give none; Ledare estimates apart the forward bias, 0.3 V for every class and
  polarity, from GF's own junction model against its devices' body current in
  normal operation (`estimated_forward_bias`; "Estimates", below, "gf180mcuD's
  forward bias is 0.3 V for every class and polarity, ..."), and the voltage
  across each poly resistor class, by res_high_po's 5.0 V
  (`estimated_poly_resistor_voltage`), each held by the voltage check alone,
  never by the cap of a test's supplies, which reads the descriptor, and the
  reverse bias stays unchecked; a transient is held by the same figures, as the
  manual allows a gate past its DC maximum only at a duty cycle that it doesn't
  quantify (14.1.4.2), unless a block gives its own figure for a class's
  transients, a peak and a duty cycle, with why, which is the block's, not GF's
  (signoff.md, "A block may hold its devices' transients to a figure of its own,
  ...");
- sky130A's are SkyWater's device details' ranges where its models are valid:
  V_GS's, V_DS's and V_BS's, held by magnitude, |V_GD| by V_GS's figure, the
  swap of drain and source (1.95 V for the 1.8 V devices, 5.5 V for the 5 V
  ones), the forward bias by V_BS's positive end (0.3 V for the NMOS, 0.1 V for
  the PMOS, 0 for the 5 V devices) and the reverse bias by its negative end
  (decision 11); 5 V across the MIM and the poly resistor; |V_GB| unchecked,
  "SkyWater's ranges give none", which Ledare estimates apart by each class's
  V_GS figure (`estimated_gate_body_voltage`, "Estimates", below), held by the
  voltage check alone, never by the cap of a test's supplies, which reads the
  descriptor; a transient by the same ranges, unless a block gives its own
  figure for a class's transients, its reason saying that the models are then
  used past their range, which is the block's call, not SkyWater's.

`DescriptorTest` requires a figure or a reason of every one, for every class of
the descriptor and no other. *Rejected:* SKY130's signed ranges (a switch whose
gate is below its source, or a MOSFET whose drain and source swap, is outside "0
to 1.95 V", where its models still hold); one figure for the gate to every other
terminal (sky130A gives none to the body); figures by cell (a block asks for
devices by class, and a class's two cells differ only by polarity); sky130A's 5
V devices' |V_GD| at 11 V, which their ranges reach at V_GS 0 and V_DS 11 V (a
magnitude can't tell that from drain and source swapped, which would let the
gate stand 11 V from its effective source, beyond V_GS's 5.5 V and the 7.3 V at
which hv.rst's gate oxide fails; 5.5 V refuses a drain past it with the gate
low, which a block lists, and costs no block anything, as none uses those
devices); the 6.5 V of GF180MCU's 5 V process for its 6 V devices (another
process's devices). A figure of 0 V, sky130A's 5 V devices' forward bias, gives
a value over it an infinite ratio, which no `at_most` accepts, so such a
shortfall can't be listed. Which of SKY130's figures gf180mcuD's estimates take
is "Estimates", below, "An estimate from another PDK's figures for a device
class takes those of that PDK's class of the same role, ...".

**A PDK's resistor current figures are each resistor class's, a most current per
µm of its width, its strips' widths summed, each a figure that its source states
or unchecked with why, with their kind.** `ResistorCurrents.limits`
(`ResistorCurrentFigures`, signoff.proto) gives each `ResistorClass` of the
descriptor `at_most`, in mA/µm, or a reason, and the figures' kind, the voltage
figures' (`VoltageFigures.Kind`): gf180mcuD its design manual's HRES.11 (10.3)
and PRES.8 (10.1), each "Maximum current density of Poly2 resistor", 1 mA per
µm, which its deck doesn't code (drm_16), limits for a resistor's life; sky130A
`res_high_po`'s "Currents up to 500 µA/µm of width", among the device details'
"Operating ranges where SPICE models are valid", so where its models are valid.
Neither says whether its figure is an average, an RMS or a peak, so it holds the
DC states, and the check reports a transient's unchecked (signoff.md, "A block's
resistors are held to the PDK's current figure per µm of their width ..."). The
current that a PDK prefers, below that figure, is a hazard of its own,
`preferred_resistor_currents`, answered by the same message, as step 8b-3 of
proposals/done/signoff.md proposed with commit fb4d76562, and the user approved
with it (signoff.md, "The current that a PDK prefers in a resistor is a hazard
of its own, ...", which weighs it against a second figure of
`resistor_currents`): sky130A's is the same sentence's "(preferred use ≤ 100
µA/µm)", `guideline` set by its word, of a kind of its own, `PREFERRED_USE`, a
preference that the source states without a reason, within the range where its
models are valid, as SkyWater says no more of it: its models hold to 500 µA, so
the 100 µA is no edge of their validity, and nothing says that it bounds a
resistor's life. gf180mcuD answers it unchecked, as its manual states those
limits alone. Since step 2's 2.15a, the report programs read each hazard's
`ledare.ResistorCurrents` directly from its per-tool `--config` file
(`<pdk>_resistor_currents.txtpb` and, on sky130A,
`<pdk>_preferred_resistor_currents.txtpb`, compiled and filled from any
`ledare_estimate` targets by `resistor_currents_config` via
`//ledare/toolbox/signoff/resistor_currents:fill_resistor_currents`), while the
PDKs' sign-off catalogues keep their copy held equal by
`//ledare/toolbox/signoff/resistor_currents:config_agreement_test` until 2.18
drops the catalogue's copy. `DescriptorTest` requires a figure or a reason of
every resistor class, and of no other, in each answer, and a preferred figure
below the class's figure where both are given. *Rejected:* a figure per strip,
by its cell's width (a resistor's strips share its current, and a block sizes a
resistor by their number); one kind for all figures of a PDK (a PDK's sources
differ by hazard: SKY130's voltage and current figures are both its models', but
GF180MCU's are its manual's limits); the preferred figure of the kind of the
figure beside it, `MODEL_VALIDITY`, as commit fb4d76562 first had it (the table
would say that the models end at 100 µA and that it isn't about a resistor's
life, neither of which SkyWater says); the preferred figure beside the other in
`ResistorCurrentFigure` (the catalogue marks a guideline by its answer,
`guideline`, so each figure would need a mark of its own).

**A PDK's poly figures are a most current per µm of a run's width and a least
width of a run whose DC drop is critical, as a multiple of the poly layer's
least width, with the drop at which it is, each a hazard of its own, its figures
each one that the source states or unchecked with why, and poly's resistance per
square a field of the catalogue beside them: GF180MCU's PL.10, 1 mA per µm, and
5.3 item 4, a guideline whose width and drop Ledare estimates; SKY130's
unchecked, which Ledare's rough estimates fill from GF180MCU's.**
`PolyCurrents.limits` (`PolyFigures`, signoff.proto) gives the hazard's figure
(`PolyFigure`), `poly_currents`' `at_most`, in mA/µm, or `narrow_poly`'s
`least_width_multiple`, and `narrow_poly`'s drop, `drop`, in mV, or a reason
each. `Signoff.poly_resistance` gives poly's resistance per square, typical and
at the extraction's high and low corners, by which the poly checks split a net's
current over its poly and its metal and find a run's drop (signoff.md, "The
current in a layout's poly is held to the PDK's figure per µm of a run's width,
..."). gf180mcuD gives PL.10 (7.7), "Maximum Poly2 current density", 1 mA/µm for
its 3.3, 5 and 6 V devices alike, which its deck doesn't code (drm_16), in the
form of HRES.11's and PRES.8's beside it; and 5.3 item 4, which names no width
and no drop, by its figures with both unchecked, `guideline` set, which Ledare's
rough estimates fill. The width, `estimated_narrow_poly`, is twice the least,
after MP.9's "2 or 3X", the same manual's figure for matched devices' least L
and W, at its lower end, as the matching test reads it, 0.36 µm of PL.1's 0.18
µm; one figure serves the 5 and 6 V devices too, as twice PL.1's 0.20 µm in
their areas, 0.40 µm, is within MP.9's 2 to 3 times of 0.18 µm, and the
guideline is of a salicided line, the same layer in either area. No source found
gives a width at which a salicided line's local increase in sheet resistance
sets in, which would be a better basis, and nothing that Ledare simulates models
the increase, so none was measured. The drop, `estimated_narrow_poly_drop`, is 1
mV, a rule of thumb, a tenth of a small matched pair's random offset
(signoff.md, "A run of poly narrower than a width whose DC drop is at a figure
or above is a guideline of its own, ..."). Poly's resistance is the Magic tech
file's, `allpolynonres`, 7.3 Ω a square, 15 at its high corner and 1.0 at its
low, the models' p+ salicided poly's (sm141064.ngspice, `rsh_ppolyf_s`, 7.3, 15
and 1 at res_typical, res_ss and res_ff); n+ salicided poly's, `rsh_npolyf_s`,
is 6.8, 15 and 1, so that at the typical a run of n+ poly is held at a drop some
7 % above its own. It is in the sign-off file, not in the descriptor, as only
the poly checks read it, as the descriptor's electromigration resistances are
its metals'. sky130A answers both hazards unchecked: SkyWater publishes no
current limit for poly (its one rule of electromigration, x.4, leaves it to
electrical rules that it doesn't publish, and its standard cells' tech LEF,
which its metals' limits are, has no poly layer), nor a guideline on narrow
poly. Ledare's rough estimates fill them from GF180MCU's, as its tap contacts,
well bias and matched sizes take GF180MCU's LU.7, LU.9, LU.10 and MP.9
("Estimates", below): `estimated_poly_currents`, PL.10's 1 mA per µm, as licon's
limit takes GF180MCU's contact's, though SKY130's poly, at 48.2 Ω a square, is
6.6 times as resistive as GF180MCU's; `estimated_narrow_poly`, 5.3 item 4 whole,
at MP.9's 2 of poly.1a's 0.15 µm, 0.30 µm; and `estimated_narrow_poly_drop`, 1
mV, as on gf180mcuD. Its poly's resistance is Magic's `allpolynonres` too, 48.2
Ω a square, 55.8 high and 42.2 low. Since step 2's 2.15b, the report programs
read each hazard's `ledare.PolyCurrentsConfig`
(`ledare/signoff/poly_currents/poly_currents_config.proto`) directly via
`--config` (`<pdk>_poly_currents.txtpb` or `<pdk>_narrow_poly.txtpb` bundled
with `<pdk>_poly_resistance.txtpb`, compiled and filled from the PDK package's
`ledare_estimate` targets by `poly_currents_config` via
`//ledare/toolbox/signoff/poly_currents:fill_poly_currents`), while the PDKs'
sign-off catalogues keep their copies (`poly_resistance` is still read from the
catalogue by the matching check until 2.18 gives matching a framework-owned
configuration), held equal to the catalogues and `table` answers by
`//ledare/toolbox/signoff/poly_currents:config_agreement_test`. `DescriptorTest`
requires each answer's own figures or a reason each, `narrow_poly`'s marked a
guideline, and poly's resistance of every PDK. *Rejected:* PL.10 in the
descriptor's electromigration limits, a figure in each column (it states no
temperature, and its form is HRES.11's, not the electromigration tables'); one
hazard of both figures (the catalogue marks a guideline by its answer); poly's
resistance in each answer, as it was (two copies of one figure, which could
disagree, and an answer that a PDK leaves unchecked whole, as sky130A's, has
none to give); a width of each class of devices, 3.3 V and 5 and 6 V (the
guideline is of the layer, and twice the 5 and 6 V least is within MP.9's range
of the 3.3 V one's); SKY130's poly left unchecked, as SkyWater's own (each
latch-up guideline that SkyWater doesn't publish is estimated from GF180MCU's,
and a check that holds no figure on a PDK finds nothing there).

**A PDK's tap contacts figure is a least fraction of the channels' area, which
each region's taps' contacts must exceed: GF180MCU's LU.7, 3 %, a guideline;
SKY130's unchecked.** `TapContacts.limits` (`TapContactArea.at_least_fraction`),
from the design manual's 14.3.1: "Total equivalent contact area to the channel
area generating substrate current (Poly2 intersecting COMP) should be more than
3%. This is a guideline only", which drm_16 calls "Guideline and not codeable",
so `guideline` is set; holding it per region, each n-well's and the substrate's,
is Ledare's check's, the same on every PDK (signoff.md, "The tap contacts are
held per region, ..."). sky130A answers it unchecked: SkyWater's latch-up rules
beyond the tap distance are under NDA; Ledare estimates it apart by LU.7's 3 %
(`estimated_tap_contacts`, "Estimates", below). `DescriptorTest` requires a
fraction above 0 and below 1. It is in the PDK's sign-off file. *Rejected:* a
figure in contacts per µm of a tap, or a fraction of a tap's area (neither is
what LU.7 states); the channels' area over the contacts', a most (a figure that
GF180MCU doesn't publish).

**A PDK's contact coverage is the widest diffusion without a contact and the
most squares of each conductor that it names without a cut: SKY130's licon.12
and li.2, guidelines; GF180MCU's unchecked, its sources' and drains' figure
Ledare's estimate.** `ContactCoverage.limits` (`ContactCoverageRules`):
`diffusion_without_contact_nm`, licon.12's "Max SD width without licon", 5.7 µm,
and `conductors`, each a layer of the descriptor's layout and its most squares,
li.2's "Max ratio of length to width of LI without licon or mcon", 10 for `li`,
from SkyWater's periphery rules, which flag both NC, "Rule not checked by DRC.
It should be used as a guideline only", so `guideline` is set. Which cuts reach
a conductor, from below or above, is the descriptor's `cuts`', so that the
answer names the layer alone. gf180mcuD answers it unchecked: its contact rules
(CO.1 to CO.11) bound no diffusion that a contact doesn't cover, its DMF.4 and
DFM.10, guidelines that its deck doesn't code, rank and warn without a figure
(DMF.4 a column of contacts across a source or drain best and a corner contact
worst, DFM.10 a corner contact's drain resistance), and it has no local
interconnect; Ledare estimates the sources' and drains' figure apart
(`estimated_contact_coverage`, "gf180mcuD's contact coverage is Ledare's rough
estimate in DMF.4's form, ...", below), with no conductor's. `DescriptorTest`
requires both figures of a PDK's answer by them, each conductor once and one
that cuts join; it reads the PDK's sign-off file alone, so the estimate's shape
is the estimates' test's. It is in the PDK's sign-off file. *Rejected:* a hazard
each (one PDK's two guidelines of contacts, which one check reads in one pass);
the cuts in the answer (the descriptor's cuts already say which reach a layer).

**A PDK's redundant cuts are the cuts that it names, each connection by one of
them held to two cuts: SKY130's x.18, mcon and via1 to via4 with capm_via, a
guideline; GF180MCU's every contact and via, by the notes of its contact and via
pages, a guideline (decided by the user, 2026-10-30; two cuts, not room for two,
2026-10-31).** `RedundantCuts.limits` (`RedundantCutRules.cuts`), each a cut of
the descriptor's layout by its name. sky130A's are from SkyWater's periphery
rules' x.18, "Use redundant mcon, via, via2, via3 and via4", flagged RR,
"Recommended rule at any IP level", and capm_via, which is drawn on via3's layer
(70/44). gf180mcuD's are its contact, via1 to via4 and capm_via, from the design
manual's 7.12, note 2, "For better yield and reliability try to avoid single
contacts on any layer", and 7.14, note 3, "... try to avoid single vias on any
layer (put multiple)", notes that no rule numbers and the deck doesn't code.
Both set `guideline`; neither states a figure, and the check holds each
connection by one of the cuts named to a second, but the single cuts that a
block states (signoff.md, "The redundant cuts hold every connection to two cuts
..."). `DescriptorTest` requires an answer by them to name cuts of the layout,
each once, whose conductors' enclosures of them the layout gives. It is in the
PDK's sign-off file. *Rejected:* a hazard per cut layer (one rule, which one
check reads in one pass); gf180mcuD unchecked, as the proposal first had it (its
notes ask what x.18 asks); sky130A's licon (x.18 names mcon and the vias, not
licon).

**A PDK's matched cuts are each cut of a matched device's, its conductors and
the least metal around it on every side: GF180MCU's 0.12 um, CO.6iii for a
contact's Metal1 and Vn.3iii and Vn.4iii for a Via1's Metal1 and Metal2,
guidelines; SKY130's 0.12 um, TCONOVLP for an mcon's li, a guideline too; in the
descriptor, as the rows and the lowering draw by it (decided by the user,
2026-10-30; the Via1's since commit 5e67809eb; SKY130's by
proposals/done/pdk_rules.md's decision 10, G22, a guideline as the user decided
on 2026-11-06).** `MatchedCuts.limits` (`MatchedCutRules.enclosures`), each a
`CutEnclosure`: a cut of the descriptor's layout, a conductor that it joins and
the figure, in nm, at least the descriptor's own enclosure of the cut by it, on
its sides and its ends, which `DescriptorTest` requires. gf180mcuD's are the
contact by m1, 120 nm, from the design manual's 7.12, "Minimum Metal1 overlap of
contact on all sides for minimum contact resistance variation (guideline)", and
via1 by m1 and by m2, 120 nm each, from 7.14's third items of Vn.3 and Vn.4,
"Minimum Metaln overlap of Vian on all sides for minimum Vian resistance
variation (guideline)" and "Minimum Metal[n+1] overlap of Vian on all sides
...", at n = 1, which the deck doesn't code (drm_16): a matched device's straps
are Metal1, so its cuts are its contacts and its first Via1s, every Via1 on the
Metal1 that joins its contacts, as the user decided (signoff.md, "The matched
cuts hold each matched device's contacts ..."). Via2 to Via4 have no figure, as
no cut that the check holds is one, which the source says, their cost measured
(signoff.md, "A matched device's vias above its first via1s keep ...").
sky130A's is the mcon by li, 120 nm, from the criteria page's Table 4, "Physical
Criteria" (assumptions/04-physical.csv, line 45), "Minimum mcon overlap onto LI
for reproducible contact resistance" (TCONOVLP), read as li's enclosure of an
mcon on every side, as CO.6iii is read; the periphery rules' ct.4 asks 0, and no
deck codes TCONOVLP. A matched device's straps are li and m1 there, so its held
cuts with a figure are the mcons between them. The licon and the vias have none:
the periphery rules' other enclosures of licon, mcon and via to via4 (li.5, m1.4
and m1.5, via.4a and via.5a, m2.4 and m2.5, via2.4 and via2.5, m3.4, via3.4 and
via3.5, m4.3, via4.4, m5.3) are rules that its decks check, none recommended
beyond them, and its only recommendation on cuts is x.18's redundant ones. It is
a guideline: a criterion for reproducible contact resistance, where ct.4 asks 0
and no deck codes it, as CO.6iii is one, though the DRC package's ledger reads
its kind as a rule's; so a block may decline it with its reason (signoff.md,
"The matched cuts hold each matched device's contacts ..."). Its sign-off file
names no guideline of the package's deck for it
(`PackageGuidelines.matched_cuts`), as none codes it, so no deck's findings are
compared with the check's; a coded guideline left unnamed doesn't pass unseen,
as its deck's findings, unjudged, fail the DRC test. The answer is in the
descriptor, with the tap distance's (`IN_DESCRIPTOR`), as the rows and the
lowering read it (`Tech.matched_enclosure`, `Tech::holds_matched_cuts`; rows.md,
"A matched device's contacts are enclosed by the PDK's figure on every side,
..."; routing.md, "A matched device's first vias, ..."), so that its edit reruns
every layout; a descriptor that leaves it unanswered or answers it by a deck
can't be drawn by, which the rows refuse. *Rejected:* the figure in
`LayoutRules`' enclosures (it would hold every cut, where the user held matched
devices' alone, decision 15); in the sign-off file (the rows and the lowering
read it); a hazard of `redundant_cuts`' message, as the proposal first filed it
(another guideline of another quantity); Via2 to Via4's figures beside Via1's
(the table would cite them as held, where no cut that the check holds is one, as
Commit afbf3fa04 found of every via's before the first vias were held); sky130A
unchecked, as it was until G22 (its reason, "SkyWater's periphery rules
recommend no enclosure of a contact or a via beyond the rules that DRC checks",
is true of the periphery rules, and TCONOVLP's criterion asks 0.12 um, which
every sky130A layout drew at 0); TCONOVLP as a rule, the ledger's kind (the page
calls it a criterion, which no deck codes, so that no block could decline it
where its spec stands in the way); a field of the sign-off file saying why no
deck codes a figure (what the ledger and the file's comment already say, and a
missing coded guideline already fails the DRC test); li over every mcon, matched
or not (decision 15 holds matched devices' alone).

**A PDK's answer to the routing over resistors is the resistor classes whose
every resistor its source asks it of, matched or not, a rule with no figure:
sky130A's `poly_high`, by rcx.rst, a guideline; gf180mcuD answers it
unchecked.** `RoutingOverResistors.limits` (`ResistorClasses.classes`, by the
descriptor's roles). SkyWater's rcx.rst asks that "Routing and placement of
devices over or under Precision resistors (xhrpoly_X_X) should be avoided",
which its periphery rules' rpm.1b to rpm.1f name res_high_po's widths so, of
which `poly_high` is res_high_po_0p35. GF180MCU asks it of matched resistors
alone (MP.10, 5.4 item 3), which the matching test holds, so gf180mcuD answers
it unchecked with that reason. The check accepts no area of a body, as the
source gives no figure (signoff.md, "The routing over resistors"). It is in the
PDK's sign-off file. *Rejected:* every resistor class of every PDK (GF180MCU
asks it of none unmatched); a figure in the answer (none is the PDK's, and the
check needs none).

**A PDK's MOS capacitors' figure is the most gate area, in µm², of a block's
MOSFETs wired as capacitors together, a guideline; both PDKs answer it
unchecked, as neither gives one, and Ledare estimates it on both.**
`MosCapacitorArea.limits` (`MosCapacitorAreaLimit.at_most`, in µm²). gf180mcuD
answers it unchecked: its 5.3 item 5 asks to "avoid using large gate oxide areas
as decoupling capacitors" with no figure of large, and its documents give no
defect density of its gate oxide. sky130A answers it unchecked: SkyWater gives
no such guideline. Ledare's estimate on both, 10,000 µm², rests on a gate
oxide's defect density and a yield loss of Ledare's
(`estimated_mos_capacitor_area`, "Estimates", below; signoff.md, "A block's
MOSFETs wired as capacitors, ..."); the source of its answer is GF180MCU's 5.3
item 5 on both, as sky130A's tap contacts' is LU.7. It is in the PDK's sign-off
file. *Rejected:* the answer "not possible", for want of the PDK's figure
(proposals/done/pdk_rules.md, "Where a PDK gives no figure").

**A PDK's hot carriers' figures are a fraction of each class's most |V_DS| and a
current through a channel for each square of it, a guideline's; both PDKs answer
them unchecked, as neither gives one, and Ledare estimates both on both.**
`HotCarriers.limits` (`HotCarrierFigures`: `drain.fraction` and
`current.per_square`, in nA), each figure or a reason. gf180mcuD answers each
figure unchecked, `guideline` set, its source 14.1.4.1 a, b and e, which ask for
longer channels than the least, unless necessary, of an NMOS whose linear-region
current or transconductance is critical at a high V_DS and of one used in both
directions, with no V_DS at which a least-length FET is stressed and no current
at which it conducts. sky130A answers the hazard unchecked: SkyWater gives no
such guideline. Ledare's rough estimates fill both, half of the class's most
|V_DS| (`estimated_hot_carriers`, which on sky130A gives the whole answer,
GF180MCU's source and its mark of a guideline, as its narrow poly's does) and
100 nA a square (`estimated_hot_carriers_current`): signoff.md, "A MOSFET at its
class's least channel length that ...". The most |V_DS| of each class is the
descriptor's voltage figure, which the check reads beside them. It is in the
PDK's sign-off file, as only that check reads it. *Rejected:* the answer "not
possible", for want of the PDK's figure (proposals/done/pdk_rules.md, "Where a
PDK gives no figure"); a least length of its own, as a multiple of the class's
(14.1.4.1 a asks for longer than the least, not for a length).

**A PDK's speed-critical fanout figure is the most devices whose gates a net
that a block states speed-critical may drive, a guideline; gf180mcuD answers it
by its figure, GF180MCU's 14.1.4.1 c's 10, and sky130A unchecked, as SkyWater
gives none, where Ledare's estimate, the same figure, holds it.**
`SpeedCriticalFanout.limits` (`FanoutLimit.at_most`), in the PDK's sign-off
file: 14.1.4.1 c's "In the event of high fanout (>10), speed-critical circuits
should preferably be partitioned so that each driver has smaller number of
fanouts", a guideline that no deck codes, read as at most 10. sky130A answers it
unchecked: SkyWater gives no guideline on a net's fanout, nor on hot carriers.
Ledare's rough estimate there, `estimated_speed_critical_fanout`, is GF180MCU's
figure, another PDK's rule ("Estimates", below; signoff.md, "Each net that a
block states speed-critical ..."), as sky130A's tap contacts' estimate is LU.7.
*Rejected:* sky130A unchecked with no estimate (a block that states a net would
go unheld there, where another PDK's rule of the same stress gives a basis); the
figure in Python (decisions.md, "Ledare's Python names no PDK").

**A PDK's butted taps are its rule that a source on its body be butted to a tap,
a guideline, which gf180mcuD answers by LU.8 and sky130A unchecked; the figures
by which the rows butt one are the descriptor's (`MosRules.butted`), on both
PDKs.** `ButtedTaps.limits` (`ButtedTapRules.rule`, "LU.8"), in gf180mcuD's
sign-off file, names the rule that a finding cites, with 14.3.4 item 3 in its
source; no figure, as the rule states none. sky130A answers it unchecked:
SkyWater's latch-up rules beyond the tap distance are under NDA, and no estimate
stands in, as there is no figure to estimate. The drawing's figures are in the
descriptor, as a program that draws reads them: GF180MCU's NP.4a and PP.4a (0.32
um from the gate), CO.5a and CO.5b (0.1 um), NP.6 and PP.6 (0.22 um) and DF.11
(0.3 um); SKY130's poly.6 (0.30 um), licon.5b (0.06 um) and difftap.4 (0.29 um).
A descriptor without them has the rows refuse a butted row. *Rejected:* the
figures in the sign-off file (the rows draw by them, and only a descriptor's
answers reach a drawing program); sky130A held to GF180MCU's rule as an estimate
(above).

**A diode class names the MOSFET class whose junction its own is, in the
descriptor; a PDK's diode bias answer names the rule that holds its bias, a rule
on both PDKs, and states no figure, as the voltage check's forward bias of the
junction holds it.** `DiodeClass.junction_class`, a device class, with
`junction`, the polarity: N+ in the substrate an NMOS's, P+ in an n-well a
PMOS's. Both descriptors name `core` for `ndiode` and `pdiode`, whose diffusions
are the 1.8 V and 3.3 V devices'. It is in the descriptor, beside the junction,
as the voltage check, whose program loads no sign-off file, counts a block's
diodes by it against a decline or an override of the forward bias's estimate
(signoff.md, "Each diode of a block, at every level, is reverse-biased ...").
`DiodeBias.limits` (`DiodeBiasRules.rule`), in the PDK's sign-off file, names
the rule that a finding cites: gf180mcuD's "ANT.16", whose connection "in a
reverse bias mode" the deck's credit of a diode rests on, and sky130A's
"AntennaDiode", the EGAR condition's credited diode, "a reverse biased diode";
its source names them, so that the guideline basis test holds each cited entry,
a rule, to the answer's kind. The figure is the descriptor's `forward_bias`,
SkyWater's own on sky130A, 0.3 V of an N+ diode and 0.1 V of a P+ one, filled on
gf180mcuD by the PDK package's estimate of it (`estimated_forward_bias`), 0.3 V
of both since 2026-12-05, whose `ledare_estimate` target names both `diode_bias`
and `voltages` in `readers` (`answers = "voltages"`). *Rejected:* a figure in
the answer (it would differ from the voltage check's of the same junction, or
repeat it); the junction's class in the sign-off answer (the voltage check,
which counts the diodes, would load the sign-off file, and every edit of it
would rerun its reports); an estimate of the diodes' own (no new estimate was
asked for, and the junction's holds them); a guideline, 5.4 item 2's
(signoff.md, as above).

**What a check leaves out of a PDK's sources is the PDK's answer, on the entry
of its list that it qualifies: an omission each, what and why, of DRC's decks as
their options run them on the `drc` entry (`ledare_check`'s `left_out` and
`left_out_guidelines`, `CheckEntry.left_out`), and of the matching test's rules
on `ledare_pdk` (`matching_left_out` and `matching_left_out_guidelines`,
`PdkList.invariant_left_out`), which the sign-off table says on the check's
line; and a guideline that only a block's spec holds is an entry of the list of
its own kind, held by the block's spec, with no tool (`ledare_check`'s
`spec_held`, `SpecHeldCheck`), which the table gives a line of the Guidelines
heading (proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.18; the
user's choice 4 of the step's plan).** Neither is a hazard, as nothing checks
it. `ledare_check` and `ledare_pdk` require a what and a why of each omission,
the table writing each as a sentence, its what the subject ("Density isn't
checked: its rules are a die's, ..."). gf180mcuD leaves out its deck's density
rules, which `decks=all,-density` drops, as a die's, which fill brings up to
their coverage and a block alone can't be held to; and says how far the matching
rules hold its matched-pair guidelines (10.6.2), its BUILD file naming the rule
that holds each: MP.3, MP.4, MP.7, MP.8 and MP.10, which state no threshold, to
tolerances of Ledare's own, the reach of a strip's or a plate's dummies and no
unrelated conductors among them; MP.6 and MP.12 in part (the same wiring
compares the wiring's resistance, the symmetry test its capacitance where
declared, and the symmetry test compares the drops and coupling of no group of
resistors or capacitors); MP.9, matched sizes 2 or 3 times the least, the
matching test holds from moderate up, at gf180mcuD's `matching` answer, below.
sky130A leaves out its density rules, which neither of its decks as run checks
(sky130A_mr.drc has none; the PDK's met_min_ca_density.lydrc and Magic's
`density` style, which do, aren't run). The list is read by the tables and the
tests, so an edit of a reason reruns those and no check's action. Until 2.18 the
omissions and the spec's guidelines were also fields of the PDK's sign-off
catalogue (`Signoff.left_out`, `Signoff.spec_held_guidelines`), which every
program that read an answer loaded, so that an edit of a reason reran every
layout's sign-off report action, the matching reports and the DRC and sign-off
tests. *Rejected:* the reasons in the descriptor's comments, as the density's
was (no reader of the table could find them); a reason beside each deck's option
in `Verification` (the descriptor, which every program loads, and the matching
test's rules have no options); a hazard per omission (the sign-off table would
show it unchecked beside the check that covers what it qualifies, which "A row
of proposals/done/signoff.md's ..." rejects); the omissions in the DRC tool's
judge configuration (the matching test's aren't the tool's, and the list already
carries the entry's words that the table reads); a spec-held guideline as a
field of a tool's configuration (no tool checks it: the block's spec does).

**A PDK's matched sizes are a multiple of each device class's least L and W,
which the matching test holds every finger, strip and plate of a matched group's
members to from moderate up: GF180MCU's MP.9, 2, a guideline; SKY130's unchecked
(decided by the user, 2026-10-30).** `Signoff.matching` (`MatchingFigures`)
holds what the matching test reads of a PDK's sources, beside its own rules: no
hazard, as `left_out` isn't, as the matching test, not the sign-off checks,
holds it and the matching line of the sign-off table reports it. Its `sizes`
(`MatchedSizes`) is a figure or unchecked with why, as a hazard's answer is:
gf180mcuD's `least_multiple`, 2, the least of 10.6.2's MP.9, "Do not use
smallest design rule lines and widths. Minimum device dimensions (L and W) used
for matched pair shall be 2 or 3X to the minimum design rules in that technology
for those devices", a guideline that its deck doesn't code, so `guideline` is
set; the least L and W are the descriptor's (`MosfetCell.min_length_nm`,
`min_finger_width_nm`; a resistor's or capacitor's class's `min_width_nm` and
`min_length_nm`), its DRC's least, so the answer states the multiple alone,
which MP.9 asks of every matched device's L and W (signoff.md, "A group of
resistors or of capacitors is measured by the same rules, ..."), the width of a
class of one width too: sky130A's poly_high is the one of SKY130's five
res_high_po widths, 0.35 um, that the descriptor offers, so a strip there falls
short, where another class would widen it. sky130A answers it unchecked:
SkyWater publishes no matched-pair size guideline; Ledare estimates it apart by
MP.9's 2 (`estimated_matched_sizes`, "Estimates", below), which the test holds
there, named as Ledare's rough estimate (signoff.md, "A matched group from
moderate up asks for non-minimum sizes, ..."). `DescriptorTest` requires a
multiple of at least 1 with its source, or a reason. It is in the PDK's sign-off
file, which the matching test's program loads. *Rejected:* a hazard of the
catalogue (the sign-off table would give it a line of its own beside the
matching line, which reports it, and the sign-off checks' action doesn't hold
it); figures of L and W per class (the descriptor's least states them, and MP.9
a multiple of them); twice SKY130's least as sky130A's answer (a figure that
SkyWater doesn't publish, which "Every PDK answers every hazard of `Signoff`,
..." refuses as the PDK's: it is Ledare's estimate, apart).

**A PDK's device sizes are each class's: a MOSFET class by the bins of its
cells' models, which a build step extracts from the models that the simulations
load, and a resistor or capacitor class by each size that the PDK publishes for
it, in the form that it publishes it, an area as an area and a width as a width,
and, for a size of which it publishes no figure, by its generator's limit, which
then holds as a published rule does; each with its source, or unchecked with
why.** The user decided the passives' part on commit f94f932eb.
`Signoff.device_sizes` (`DeviceSizes`), in the sign-off file, answers each class
of the descriptor once (`ClassSizes`), which `DescriptorTest` holds, for the
device sizes' check (signoff.md, "A device's sizes are held to what its class
allows, ..."). `model_bins` answers both PDKs' transistors: their figures are
`<pdk>_model_bins.binpb` (model_bins.proto), which `pdk_model_bins` extracts
from Ledare's copy of the PDK's models, `<pdk>_models`, which the simulations
include, and which only that check and its tests carry (`<pdk>_model_bins`), so
that a PDK update moves them and no copy in the repository goes stale ("A
program reads the part of a PDK's file that it needs, ..."). `sizes` answers the
passives by what the design manual, the device details or the models'
documentation publishes, and by the PDK's Magic generator (`<pdk>.tcl`) for a
size that they don't name, or name with no figure, as a row that reads N/A:

- sky130A's res_high_po at the 0p35 cell's 0.35 µm, which its device details
  (index.rst, lines 18 to 26) and rpm.1b allow it alone, and 0.50 µm long at
  least, its generator's, as the details say "Length is variable" and no rpm
  rule bounds it;
- sky130A's MiM at 2 to 30 µm a side, its generator's, as capm.1 and capm.12
  read N/A, which a DRC review found Ledare would exceed, so that its area is
  900 µm² at most;
- gf180mcuD's resistors at PRES.1's 0.8 µm and HRES.2's 1.0 µm wide at least,
  and 1.0 µm long at least, their generator's, as the manual and the model
  document give no length, the least that the descriptor's classes take too;
- gf180mcuD's MIM at MIMTM.8a's and MIMTM.8b's areas, 25 to 10000 µm², which its
  deck checks as areas too, and at no width or length: its generator's 5 to 100
  µm a side is those rules in sides, as Magic's DRC names MIMTM.8a for its 5 µm
  width (gf180mcuD.tech), which the rules' own form replaces, so a MIM of 50 by
  200 µm passes.

A published rule held in its form agrees with the deck that codes it and holds
no device to more than the PDK asks; where nothing is published, the generator's
limit is the PDK's own statement of the size, which its tool refuses past, and
nothing else would bound it. *Rejected:* the bins as the descriptor's figures,
bounds of `MosfetCell` (a copy, and an edit would rerun every program that loads
the descriptor); the bins copied into the sign-off file (a copy that a PDK
update leaves stale); the bins extracted from the PDK's own files (a second
reading of the libraries and their sections beside the copy's, which can differ
from what the simulations include); the generator's limits held wherever it
states them (a restatement of a published rule, stricter than it, refuses what
the PDK allows, as the MIM of 50 by 200 µm); its limits never held (a size that
only the generator states, as the resistors' least length, is then unchecked);
one waived where the descriptor's class goes below it (the descriptor would draw
what the PDK's tool refuses, as `poly_p` was 0.8 µm long at least).

**A PDK's high-voltage wells' rule is a well layer, a voltage, a marker, which
every well on a net above the voltage needs over it, and the supply at which the
check reads a well's net, as the rule's source names its voltage (decided by the
user, 2026-10-30: nominal, stated in the PDK).** `HighVoltageWells.limits`
(`HighVoltageWellRule`): sky130A's `nwell`, 1.8 V, `hvi` and 1.0 of the use's
supply, from SkyWater's periphery rules' note on hvnwell, "All nwell connected
to voltages greater than 1.8V must be enclosed by hvi", which no deck codes;
gf180mcuD unchecked, as it marks 5/6 V wells by their devices (DV.1 to DV.9,
which its deck checks) and states no rule by a well's voltage. sky130A's supply
is its nominal, as the note's 1.8 V names the core devices' domain, whose wells
the supplies' tolerance takes to 1.95 V at 1.083 of it (signoff.md, "A well on a
net above the PDK's voltage ..."). The marker need not be a layer that the
descriptor's layout draws: sky130A's has no `hvi`, as no block uses its 5 V
devices, so a well above 1.8 V falls short until one does; `DescriptorTest`
requires the well to be one of its layers, and the supply. *Rejected:* the
supply in the check's code (a PDK whose rule names the highest supply would have
no answer); Magic's approximation, an n-well that holds 5 V diffusion, as a
deck's answer (it reads devices, not a net's voltage); an `hvi` layer in
sky130A's layout now (a layer that no row draws, for a check that no block
needs).

## Estimates

**What a PDK doesn't publish, the PDK package estimates in a file of its own per
PDK, `pdks/<pdk>/<pdk>_estimates.txtpb`, declared as `ledare_estimate` targets
on `ledare_pdk.estimates`, apart from the PDK's descriptor and sign-off file,
which hold the PDK's answers alone; every gap with any basis gets an estimate,
on by default, and the PDK's own figure always wins (decided by the user,
2026-10-31: proposals/done/estimates.md; moved to `ledare_estimate` and
`PdkList.estimates` in proposals/done/pdk_packages.md, step 2 PR 2.12).** The
user: "Ledare shouldn't make up PDK numbers to go along with actual PDK data,
but Ledare could provide the tooling for the missing PDK data", and "I think a
named rough estimate beats a silent zero": an agent that designs sees a rough
estimate and makes a call, where it wouldn't consider a gap at all. An estimate
fills only what the PDK leaves out, a figure that it answers unchecked or data
that its models lack; the estimates' test fails one of what the PDK gives, and
the copy of the models fails to build where the models come to draw a mismatch
of a cell that the simulator's configuration doesn't list
(ledare/toolbox/ngspice/docs/decisions.md, "A cell whose models draw no mismatch
gets one from the PDK's documented matching, or, where it documents none, from
Ledare's estimate"), so that the change that brings the PDK's figure into its
files retires the estimate in the same change. An estimate loosens no figure
that Ledare holds, and fills no figure by which drawing reads, so that no layout
depends on one, nor on a block's decline of one or its own figure in its place,
each with a reason (blocks.md, "A block declines one of Ledare's estimates
..."). The estimates of mismatch and stress are the simulator's, as what they
fill is in its configuration: they are declared on the simulator
(`ledare_simulator.estimates`, which refuses a sign-off estimate), the copy of
the models and the deck compiler read them with the configuration's cells
(`mismatch_cells`, `stress_subcircuits`), and an estimate's resting words read
the configuration's cells (`estimates.py`'s `resting`), so that a PDK whose
simulator is another needs none of them; the sign-off's estimates stay
`ledare_pdk.estimates`', apart from any simulator. Ledare's readings of a figure
that a PDK's files publish, as the MIM capacitor's matching on gf180mcuD, stay
the PDK's answers, as the user decided on 2026-10-31, in the simulator's
configuration where the simulator reads them (the MIM's `mismatch_cells` entry,
in the descriptor until step 4.3b: "`Simulation` is a file of its own, ..."),
and the results that rest on one name it as Ledare's reading. G13's width, the
low end of GF180MCU 5.3 item 2's 10 % to 20 %, is such a reading, in the
descriptor on the same ground (`relaxed_line_width_percent`), which drawing
reads, and the sign-off names it as Ledare's (layout_library.md, "A finished
cell draws G13's wider metal lines and cut end pads by default ...").
*Rejected:* each estimate in the descriptor or the sign-off file, marked as
Ledare's (the user's words; a mark is easier to miss than a file of its own, and
an edit of the descriptor reruns every program of both PDKs); estimates in
`blocks`, as `blocks/process.txtpb` states the gradients (Ledare's copy of the
models and its checks read an estimate, and ledare never depends on blocks; the
gradients are a budget of the design, where an estimate is of the PDK); one file
for every PDK (an estimate fills one PDK's gap, which that PDK's update
retires).

**A figure that a PDK's own other models and its model document give is the
PDK's, though the models that Ledare simulates leave it out without a stated
reason, and not an estimate's basis (decided by the user, 2026-10-31:
proposals/done/estimates.md, decision 1).** GF's Xyce models give nplus_u,
pplus_u, npolyf_u and ppolyf_u a pair's coefficient, `par_r`, from which they
draw each body's mismatch, and its model document marks their local statistical
model Y (table 1.4.4) and says in its revision 9 that it "Added mismatch model
for pplus_u/npolyf_u/ppolyf_u/nplus_u"; its ngspice models set that mismatch to
0, as they have since their first release, without a reason. The figure is GF's,
in the PDK's own files and model document, for the devices that it names, as
Ledare takes the MIM's matching from GF's electrical specification and the
voltage figures and electromigration limits from its design manual, not from its
ngspice models. So gf180mcuD's simulator's configuration holds it (its
descriptor until step 4.3b), for ppolyf_u, its `poly_p`, with its source and a
comment that the ngspice port's 0 has no reason that is known, and the copy of
the models puts it back (ledare/toolbox/ngspice/docs/decisions.md, "A cell whose
models set to 0 a mismatch that the PDK's other models draw ..."); ppolyf_u_1k,
which GF's model document marks N, keeps Ledare's estimate. *Rejected* (decision
1's (b)): what counts is what the models that Ledare simulates draw, the Xyce
figures an estimate's basis, the same PDK's figure (it would name as Ledare's a
figure that GF publishes for the device).

**Each estimate says what the PDK publishes of it, what it rests on, a basis of
a kind that the results quote, and how firm it is, in one of two words, "the PDK
package's estimate", a measured figure of a like device within its range, or
"the PDK package's rough estimate", anything else; and it pins the figures of
the PDKs that Ledare pins that it rests on or that its choice weighed (decided
by the user: proposals/done/estimates.md, decisions 8 and 9; wording shifted
from "Ledare's" to "the PDK package's" in proposals/done/pdk_packages.md, step 2
PR 2.12).** A `PdkEstimate` (estimates.proto) gives its name,
`estimated_<what>`, by which results name it, its `phrase` ("resistor
mismatch"), `missing`, `basis`, `firmness`, `source`, `citations`, `derivation`,
`spread`, the facts of what the candidates span, its `pins` (its basis where a
pinned PDK's figure is, as SKY130's `body_pelgrom`, and the same PDK's figures
that its choice weighed, as GF's `par_r`) and what it fills, a `mismatch`, a
`stress`, or a check's figures, `signoff`, a catalogue of the hazards' answers
with only what the PDK leaves out ("A check's figure that the PDK leaves out is
filled from Ledare's estimate ...", below). Each PDK declares its estimates as
`ledare_estimate` targets (`ledare/pdk_checks.bzl`, re-exported from
`ledare/pdk.bzl`) listed in `ledare_pdk.estimates`, stating what each fills, its
`readers` (`["simulator"]` or the check keys / `"matching"`), of a check's
figures the field of the catalogue whose answer it fills (`answers`), its
figures' names where it has several (`figures`, "core: pmos", by which an
override gives each), their unit (none of a rule's, as the well bias's, which
takes no override), and whether a pool's planning reads it (`plans`).
`ledare_pdk` compiles those entries into `PdkList.estimates` (`PdkInfo.list`),
replacing the former `ESTIMATES`, `ESTIMATE_READERS`, and
`ESTIMATE_REASON_READERS` tables in `ledare/listing.bzl` (the exceptions
extraction's reason readers are `signoff`, `spec`, and `table`). The estimates'
test (ledare/pdk/estimates_test.py) fails an estimate without any of them, or
whose name isn't `estimated_<what>`; "MEASURED" firmness of another basis than
the same PDK's figure, another PDK's or a published measurement; a `mismatch` of
a cell that no class names, that `mismatch_cells` lists, or whose definitions
draw a random number; a check's figures that the PDK gives, that fill another
field than its `ledare_estimate` entry names, other figures than it names, or a
figure by which drawing reads, the tap distance's or the matched cuts'; a pinned
figure that a pinned PDK's file no longer gives as the estimate states it, so
that an update that changes one shows in the estimate that rests on it; an
estimate of a voltage figure that its derivation gives as a descriptor's,
SKY130's V_GS figures or res_high_po's voltage, and that differs from the
descriptor's (commit 180a69aa2), or as one figure for every class and polarity,
gf180mcuD's forward bias, and that isn't that figure for each of the
descriptor's MOSFET classes; and a PDK whose estimates file doesn't match
`PdkList.estimates`. The results quote the firmness, the basis's kind and its
source: "the PDK package's estimated resistor mismatch, 3.47 % µm (another PDK's
figure: SKY130's res_high_po and res_xhigh_po)". *Rejected* (decision 8): three
levels, a third for the PDK's own figures (the basis's kind says so already); no
level (a reader would have to know which kinds are measured).

**Each estimate is compiled to a binary of its own, of which a build step
extracts the part that programs read, so that an edit of one reruns its readers
alone, an edit of what they don't read its compile and the extraction alone, and
one that changes nothing, as a comment's, its compile alone.**
`//tools/proto:binary_proto` compiles `<pdk>_estimates.txtpb` to
`<pdk>_estimates.binpb`, and `split_estimates` (`ledare/pdk/estimates.bzl`,
running Rust `ledare/pdk/split_estimates.rs`) splits that binary into
`<pdk>_<name>.binpb`, one per estimate declared by the PDK, and fails where the
file's names aren't those, each once, a file of none too (via `<name>.checked`
in `_validation`). `estimate_part` (estimates.bzl, estimate_part.py) extracts of
each the part that programs read, `<pdk>_<name>_read.binpb`, its figure and the
words that results quote, wrapped by `ledare_estimate` (and the library
`//pdks/<pdk>:<pdk>_<name>`), and of a mismatch's its form alone, without its
coefficient, `<pdk>_<name>_form.binpb`, which the copy of the models reads; the
whole, with its citations, derivation, spread and pins, is
`<pdk>_<name>_whole`'s, the estimates' test's. A program that loads no sign-off
file, a spec check's planner, the copy of the models or the voltage check, reads
the part as an `EstimatePart` (estimate_part.proto), field for field the
`PdkEstimate`'s but `signoff`, the descriptor's `DescriptorSignoff`, whose
fields are the catalogue's by name, number and message (pdk_test.py), so that it
imports nothing of estimates.proto, which imports signoff.proto for a check's
figures, nor of signoff.proto (step 3, as the user decided on 2026-10-30 of
signoff.proto: "A sign-off answer is in a file that only its readers load,
..."), as `estimate_part_imports_test` and each block's
`name_signoff_imports_test` hold; one that does reads it as a `PdkEstimate`. A
program loads the estimates of a kind by their names from the PDK's compiled
`PdkList` (`mismatch_estimates.load(pdk)`, `stress_estimates.load(pdk)`,
`check_estimates.load(pdk, ...)`): each matching entry of `PdkList.estimates`
must be present in the manifest/runfiles, and the loader fails naming it where
it isn't; a PDK without entries of that kind loads nothing. The answers sets
(`pdk_answers` in `ledare/pdk/answers.bzl`) filter `ledare_estimate` providers
at analysis time rather than reading a central `ESTIMATES` table at loading.
Neither pdk.proto nor signoff.proto imports estimates.proto, nor does a spec
report, whose readers import nothing of it, so that an edit of its messages
reruns only the programs that load an estimate, as `estimates_imports_test`
holds of block code's libraries, the spec's and the layout's, and of the
programs that every block's checks share. What an edit reruns, by kind (the
mismatches' measured in commit a333586f9, a new check's figure's in commit
180a69aa2; the rest by the programs that carry them, unmeasured):

- an estimate's citations, derivation, spread or pins: its compile and its
  extractions, which write the same bytes, and the estimates' test;
- a mismatch's figure, or the words that results quote: the planning and the
  reports of its PDK's spec checks, which ledare.bzl makes depend on its
  library, as which circuits have the cell isn't known when the build is
  analysed, and only the simulations of the requests of circuits that have its
  cell; the sweeps' and the conformance test's runs; and the tests that read the
  reports. The copy of the models reads its form, whose extraction writes the
  same bytes, so no copy and no other Monte Carlo solver action reruns;
- a new or removed mismatch: also the listing of mismatches, so every spec
  check's planning and report on both PDKs, and its PDK's copy of the models, so
  every Monte Carlo solver action of the PDK;
- a new estimate of a check's figure (proposals/done/estimates.md, steps 3 to
  5): its compile, the listing of every estimate, which only the estimates' test
  reads, and the listing of its readers, so their reports on both PDKs, the
  readers' programs being one for both (the sign-off checks') or carrying the
  listing for both (the voltage check's, the matching check's), and their tests;
  no planning (measured in commit 180a69aa2: two of gf180mcuD's estimates of
  voltage figures, six figures, reran the 68 voltage reports, every sky130A one
  and 12 of gf180mcuD's writing the same bytes, the tests of the 26 that
  changed, every sign-off table's check and 12 of Ledare's tests, and nothing
  else);
- a check's figure, or the words that results quote: the answers actions of its
  readers on its PDK, and their reports there and their tests; of an
  electromigration figure, as licon's, the electromigration check's reports
  alone, as the planning reads the pool's programs' file, which it doesn't fill
  (before the answers files, every pool's planning on its PDK reran too, writing
  the same bytes: of licon's, sky130A's, about 90 actions and 211 s of their
  logged time, measured in commit 9e5cdc518);
- a column that the pool's planning reads (`plans`), or its words: its PDK's
  answers actions of the pool's programs and of the electromigration report,
  every pool's planning on its PDK and the reports of the checks that read the
  pool there, as each reads one of those files, those beside the
  electromigration check's writing the same bytes, as they read only the
  temperatures that it covers, and no simulation unless those change, as an edit
  of its figures leaves the plans' requests as they were; and its tests. A
  block's decline or override of it: the actions of that block's own two answers
  files, its planning and the pool's reports on the PDK, an override's beside
  the electromigration check's writing the same bytes, and the simulations that
  the decline leaves out; its reason, the tests, the tables and the sign-off
  view's manual data action (`name_<pdk>_signoff_data`) alone. Adding the two of
  sky130A, with the inverter's use at 125 °C (step 5), as the programs changed
  too, reran every pool's planning on both PDKs, 204 actions, and the five
  checks' 340 reports, each writing the same bytes but sky130A's
  electromigration reports, which name licon's figure, and the inverter's
  voltage and high-voltage wells reports there; the 15 simulation actions of the
  inverter's pool at 125 °C, and no other; and the inverter's spec checks'
  planning and reports, which read its requirements, simulating nothing
  (measured in commit 9e5cdc518);
- a block's decline of a mismatch, or its figure in place of one (blocks.md, "A
  block declines one of Ledare's estimates ..."): its spec checks' planning and
  reports on the PDKs that have the estimate, the Monte Carlo sessions whose
  requests it changes, and its tests and tables; its reason, the tests, the
  tables and the sign-off view's manual data action (`name_<pdk>_signoff_data`)
  alone, as no check's action gets it (measured in commit 9b1205e30: the Miller
  OTA's decline reran its gf180mcuD checks' planning, merges, 14 sessions and
  two reports, nothing on sky130A). *Rejected:* one binary per PDK (an edit of
  one estimate would rerun the readers of every one); a source file per estimate
  (one file per PDK is Ledare's list of its gaps, read in one place, and the
  compile splits it as finely); one listing of every estimate in every reader (a
  new check's figure would rerun every planning action of both PDKs); a planning
  program of the electromigration check's apart from its report program,
  carrying the planned estimates alone, so that an edit of a figure that only
  the check holds, as licon's, reran no planning (every block would build a
  program more on each PDK, and the planning and the report, which find the
  pool's conditions and bind its simulations by the same code, would be two
  programs to keep alike, for an edit that writes the same bytes and simulates
  nothing); the loader in pdk.py, or a merge of whatever estimates a target has
  (every program imports pdk.py, and a program's figures would depend on its
  dependencies, as `pdk.load` merging the sign-off file would have, "A sign-off
  answer is in a file that only its readers load, ..."); the names that a
  program reads on its command line (each reader, the conformance test's and the
  fixtures' too, would carry what `ESTIMATES` says, and a program couldn't tell
  a name that its PDK lacks from one that its target left out);
  estimates.proto's enums in the spec report (every spec check's program imports
  spec_report.proto, so that an edit of estimates.proto would rerun every
  planning action); every program reading `PdkEstimate`, whose `signoff` is the
  catalogue, as proposals/done/estimates.md first had it (every planner, the
  copy of the models and the voltage check would import signoff.proto, so that a
  new hazard would rerun every planning action of both PDKs); a source file, or
  a message, of a check's figures apart from the mismatches' (the file is one
  list of the PDK's gaps, and the part extracted for each reader keeps its
  form).

**An estimate's figures are a message of their own, `HazardAnswers`
(signoff.proto), a hazard's answer under the hazard's field, which holds no
PDK's file (proposals/done/pdk_packages.md, 2.18, chosen on 2026-12-05, and step
6.3).** Each estimate gives a hazard's figures in the hazard's message under the
hazard's field of `HazardAnswers` (`PdkEstimate.signoff`), which
`check_estimates.filled`, the tools' fillers and the analysis-time check of an
estimate's field (#169's) fill a tool's answer from by the field's name; a test
gathers a PDK's own answers into it (`ledare.pdk.signoff`'s `answers`). It was
`Signoff`, the catalogue of a PDK's sign-off file, which 2.18 deleted with each
PDK's `<pdk>_signoff.txtpb` and every reader of one, keeping the message and its
bytes until step 6, so that no program that links signoff.proto's generated code
was rebuilt for a name. Step 6.3 renamed it and took out the catalogue's fields
that no estimate fills, which have their homes elsewhere since 2.18 ("What a
check leaves out of a PDK's sources is the PDK's answer, ..."): what the checks
leave out of the PDK's sources (`left_out`, the PDK's list's entries), the DRC
package's guidelines that Ledare's checks judge (`package_guidelines`, the DRC
tool's judge configuration's), poly's resistance (`poly_resistance`, the poly
checks' configurations') and the guidelines that a spec's limit holds
(`spec_held_guidelines`, the list's spec-held entries); the message reserves
their numbers and names, and the estimates' fields keep theirs, so that every
estimate's file is the bytes that it was. `ledare.pdk.signoff` reads what the
checks leave out and poly's resistance of their homes (`left_out`,
`poly_resistance`), and the sign-off program's testing facade takes the matched
cuts' guidelines of the judge configuration. The matching configuration
(matching_config.proto) and the DRC tool's judge configuration
(judge_config.proto) import signoff.proto's hazard messages and
`PackageGuidelines`. *Rejected:* renaming it at 2.18 (every estimate's file and
every program that links the message would have rerun for a name, which step 6
reruns anyway); keeping the name `Signoff` (it names the catalogue that a PDK's
sign-off file held, which no file holds); a name of an estimate's (`PdkEstimate`
and estimated_figure.proto's `EstimatedFigure` are other messages, and a test
gathers the PDK's own answers into it); the new configurations' messages in
signoff.proto (every report program links it, and would be rebuilt).

**A check's figure that the PDK leaves out is filled from Ledare's estimate in
the configuration that the check's program reads, a file of the build for each
PDK and tool, which says whose each filled figure is; the check measures against
every estimate, and what a block declines or overrides of one reaches its test,
the sign-off table and the sign-off view's manual data action
(`name_<pdk>_signoff_data`) alone, but of a column of the electromigration
limits that the pool's planning reads, which reaches the pool's actions too
(decided by the user: proposals/done/estimates.md, "A check's figure").**
`check_estimates.filled` (ledare/pdk/check_estimates.py) fills a copy of an
answer, by its field of an estimate's figures (`HazardAnswers`), or of the
descriptor's answers for the layout pools: a hazard that the PDK answers
unchecked, whole; a figure answered unchecked within one answered by its
figures; `matching.sizes`; and, of the electromigration limits, a column above
the PDK's hottest that gives every wire and cut of the hottest, never at or
below it, where it would stand in for the PDK's coolest column above a use's
temperature, which holds the use more strictly, and the figures of a layer that
the PDK names `unlimited`, which it then limits in every column, as the check
reads a layer as limited at every temperature or at none, and which a figure at
a temperature that no column has, as where a block declines that column, holds
nothing of; but no figure above the same layer's in the next cooler column, or
none where that one gives one, as a limit falls with temperature, so that a
hotter column holds no wire or cut more loosely than a cooler one; and no
bidirectional figure of a layer whose figures the PDK gives without one, or, of
one that it leaves unlimited, where it gives none of any layer, as sky130A's
source, where the check holds each direction of a reversing current to the
steady limit. It refuses anything else, a figure that the PDK gives above all,
as the PDK's own figure always wins, and a figure that drawing reads or that two
estimates give. Each tool's configuration is filled so in an action of its own,
with the fill's record in its order, which its reports name: the sign-off tool's
(`//ledare/pdk:answers_tool`'s `--signoff-tool`, `LedareSignoffConfig`, since
step 2's 2.17: "The sign-off program reads its tool's own configuration, ..."),
each pool check's by its tool's filler (the voltage and diode bias checks'
`voltages_config` since 2.14, the poly checks' and the resistor currents' since
2.15, the hot carrier check's `hot_carriers_config` since 2.16, and the
electromigration check's of each block, which the tool's filler writes as the
block takes the planned estimates, in Rust, since 2.16), the matching
invariant's (`ledare_matching_config`, by `fill_matching`, in Rust, since 2.18,
whose parity test holds it to `filled`), and the layout pools' answers of each
block (`ledare_pool_answers`, `//ledare/pdk:answers_tool`, `LedarePoolAnswers`),
the descriptor's answers (descriptor_answers.proto, which imports nothing of
signoff.proto) filled from the estimates that the pools' planning reads. Until
2.18 an action of ledare/pdk's wrote the answers of each PDK and set of readers
(`ANSWERS` in ledare/pdk/answers.bzl, proposals/done/layout_in_rust.md, Decided
17), the catalogue filled (signoff_answers.proto) for the programs that loaded
the sign-off file, and for the sign-off table the catalogue filled from every
sign-off estimate (proposals/done/signoff_table_in_rust.md, "The answers: a set
of the table's own"); the table reads each run's configuration and the matching
configuration since, which the build fills alike (`--config=<family>|<file>`,
`--matching-config`), and the sets went with the catalogue;
`//ledare/pdk:answers_tool` now fills both remaining files in Rust (next entry).
Each action of those programs is given its file and reads it in place of filling
it; what reads the descriptor itself still does, as the cap of a test's
supplies. A sweep, which stays Python and runs the checks' Rust programs as
processes on files (Decided 18), is the one exception: it fills the answers in
its process through the same functions as the answers actions
(`check_estimates.filled`, ledare/pdk/planned_estimates.py's `take`) before
passing them as files. A check's code reads figures as before; its report keeps
each fill in words (`EstimatedFigure`, estimated_figure.proto, which imports
nothing) with how many items it held, each item's `estimate`, and, where an
estimate holds the figure, every item's value, so that a test holds it to a
block's own figure as the action held it to the estimate's. The cap of a test's
supplies and the rows read the descriptor alone, and so does the voltage check's
part 1, the use's highest supply against each class, as the cap does: an
estimate holds each device, so sky130A's |V_GB|, the class's V_GS figure,
changes no part-1 finding, and gf180mcuD's poly resistors' voltage leaves those
classes' part-1 findings unchecked, as each resistor's own findings hold it, and
its forward bias, which part 1 doesn't bound, none. A column above the PDK's
hottest is a figure that planning reads (`plans = True` on `ledare_estimate`):
the pool's planning finds a use's temperature covered by it (`conditions_of`),
and so does every check that reads the pool, from the answers file of the pool's
programs, filled from it alone, and the electromigration report from its own,
filled from it and the check's other figures (`take` in
ledare/pdk/planned_estimates.py). A block's decline or override of it reaches
the actions of the block's own two files (`_planned_answers` of the pool's
programs, and the electromigration check's, which its sign-off reports compile,
`signoff_reports`), without its reason, through its extraction's file of what
the planning reads (`planned` of `ESTIMATE_KINDS`, `--taken-estimates`), and
through them the planning and those actions, as a mismatch's reaches the spec
checks' planning: declined, the use above the PDK's hottest is uncovered, and
fails as where no source covers it, the error naming the decline (`uncovered`);
overridden, its one figure is its derating, the share of the PDK's hottest
column that it takes, 0.374 of sky130A's 90 °C one, at most 1, as a block may
loosen Ledare's estimate but not past the PDK's own figures at a cooler
temperature, and the block's own derating gives the column that the check holds,
as the report says. So a decline of it can't pass: at a use's temperature that
the PDK covers, as sky130A's uses' 90 °C, the column holds nothing, and the test
refuses the decline; at one above the hottest, as the inverter's 125 °C there,
the check measures nothing, and fails; a block that judges the column wrong for
it overrides it. The override as a derating, and that a decline can't pass, are
the coordinator's calls on commit 9e5cdc518. An estimate of a layer's figures
alone, as licon's, is a check's figure, which the action holds and the test
holds again to the block's own, in mA a contact, or leaves unchecked where the
block declines it. Every block compiles its own two files, of an empty file of
the extraction's where it takes none or has no exceptions file, whose bytes are
then the PDK's own (`<pdk>_pool_answers`), so that neither a path nor a byte of
what its pools read depends on whether it has an exceptions file, and an edit of
a reason, a comment or another estimate reruns the extraction alone
(proposals/done/symbolic_block_macros.md, "Exceptions"; until 2026-12-02
ledare.bzl declared them only for a block that took one, from arguments that it
formatted of the block's attributes, its other blocks reading the PDK's, which a
rule can't choose by a file of the extraction's). *Rejected:* each program
filling its own answers (three readers of one rule; and then, in each program's
process, which a port to Rust would have to fill again, where a file is what any
program reads); one file of every estimate of a PDK for all its readers (each
reader would rerun on an edit of an estimate that it doesn't read); a block's
declines of a check's figures in the files (a decline would rerun the fill and
the check's action, which measures against every estimate); estimates.proto's
messages in the reports (their readers would import signoff.proto); the report's
words without each item's estimate (a line couldn't tell which items rest on
which figure); a decline or an override in the action's arguments (each edit
would rerun the check), but of a column that planning reads, whose decline
changes what the pool simulates; the column's override reaching the test alone,
as a check's figure's (the test would need each layer's figure of the PDK's
hottest column to derate it again, where the action has them); the four checks
beside the electromigration check finding the use covered from the pool's plan
rather than the column (a pool that plans nothing would read as one that covers
nothing); every item's value on every PDK (the reports of a PDK's own figures
would change for no reader).

**The PDK answers filler (`//ledare/pdk:answers_tool`, `ledare/pdk/answers.rs`)
is a Rust binary writing `LedarePoolAnswers` (`DescriptorAnswers`) and
`LedareSignoffConfig` (`SignoffToolConfig`), sharing `EstimatePart`
electromigration filling and planned-column derating with
`fill_electromigration` through `//ledare/pdk:planned_estimates_rust`.**
Replacing `answers.py` removes the last Python binary from the PDK estimate
fills (`answers_no_python_test`) while keeping the build flags and writing
outputs byte-identical to Python's `SerializeToString(deterministic=True)` on
valid schema-conforming inputs (neither output message contains `map` fields,
and `buffa` encodes fields in ascending field-number order) so downstream plans,
simulations, and sign-off reports stay cache hits. Both `answers_tool` and
`fill_electromigration` refuse unknown fields on all protobuf inputs via
`build_decode::options().with_unknown_field_limit(0)` (matching
`fill_matching.rs`) so non-canonical unknown fields cannot silently re-encode
and alter action keys; both parse flags with `signoff_command` (`Help::None`,
`Stored::Once`). `//ledare/pdk:planned_estimates_rust`
(`ledare/pdk/planned_estimates.rs`) holds `decode_strict`, `taken_of`, `parts`,
`take_electromigration`, `take_descriptor`, and the shared `EstimatedFigure`
record and earlier-fill helpers, importing nothing of `signoff.proto` or
`estimates.proto` so `fill_electromigration` keeps its minimal schema boundary,
and reusing `//ledare/pdk:estimates_rust` unchanged for `taken` and firmness
words. Python's `check_estimates.py`, `planned_estimates.py`,
`descriptor_answers.py`, `estimates.py`, and `taken_estimates.py` stay for
sweeps, `//ledare/spec/dut`, and parity/unit tests (`answers_parity_test` and
`fill_electromigration_parity_test`). *Rejected:* keeping `answers.py` in Python
(leaves Python on every block's `LedarePoolAnswers` and every PDK's
`LedareSignoffConfig` build path); duplicating electromigration `take` inside
`answers.rs` instead of sharing `planned_estimates_rust` with
`fill_electromigration` (would maintain a third copy of the derating,
unlimited-layer, and monotonicity rules); placing the shared crate in
`//ledare/toolbox` (framework code outside `ledare/toolbox` may not depend on
the toolbox); or adding filling code to `estimates_rust` (would rebuild
planners, `estimates_extension`, and `//ledare/spec` on every change).

**An estimate from another PDK's figures for a device class takes those of that
PDK's class of the same role, as the descriptors name their classes by role; and
gf180mcuD's estimate of a poly resistor's voltage holds each of its poly
resistor classes.** "Class for class" was the user's decision of gf180mcuD's
forward bias (proposals/done/estimates.md, decision 9), which the user replaced
on 2026-12-05 by one figure of GF's own physics ("gf180mcuD's forward bias is
0.3 V for every class and polarity, ...", below); that the next such estimate
follows the rule, and `poly_p`, are the coordinator's calls on commit 180a69aa2.
Each descriptor names its device classes by the same roles, by which a block
asks for devices ("Devices by role"): `core`, the process's thin-oxide devices,
GF180MCU's 3.3 V ones and SKY130's 1.8 V ones, and `thick_oxide`, its
thick-oxide devices at a 5 V supply, GF180MCU's 6 V devices and SKY130's
g5v0d10v5. So gf180mcuD's diffusion's stress takes SKY130's coefficients of each
class (below). Its poly resistors' voltage, res_high_po's 5.0 V, holds
`poly_high` and `poly_p` alike (`estimated_poly_resistor_voltage`): GF gives
neither a voltage, and decision 9 is of "a poly resistor's voltage", taken
before commit e5cfe60b5 added `poly_p`. *Rejected:* the classes matched by their
supplies (GF180MCU's 3.3 V devices lie between SKY130's two classes, so no range
is theirs by voltage); `poly_high` alone (GF's unsalicided p+ poly, a poly
resistor too, would answer its voltage unchecked where decision 9 gives a poly
resistor a figure).

**gf180mcuD's forward bias is 0.3 V for every class and polarity, Ledare's rough
estimate from GF's own junction model against the body current that its devices
generate in normal operation, which GF180MCU's core latch-up rules cover
(decided by the user on 2026-12-05, in place of SKY130's V_BS ranges class for
class).** `estimated_forward_bias`, `basis: RULE_OF_THUMB` ("physics, without a
measurement of a like process"), `firmness: ROUGH`, holds `core: nmos`,
`core: pmos`, `thick_oxide: nmos` and `thick_oxide: pmos` at 0.3 V each, where
it held 0.3, 0.1, 0 and 0 V, SKY130's model-validity ranges copied class for
class; the estimates' test holds the one figure for each of the descriptor's
MOSFET classes (`test_one_figure_holds_every_class_and_polarity`). sky130A's
0.3, 0.1 and 0 V stay: they are SkyWater's own statement of where its models are
valid, in its descriptor, not an estimate. In the user's words, the old figure
"was taken with very little regard to any real physics", and "an estimate like
this that's absurdly conservative just invites instinctive bypass":

- 0.1 V is where SKY130's pfet_01v8 model stops being fitted, neither a physical
  threshold nor GF's; the split by polarity and class is an artifact of those
  fitting ranges.
- A downstream ADC project's small logic library exceeded the 0.1 V PMOS figure
  in four cells (a NOR2's series PMOS node, two flip-flops, a divider), each a
  kick through a gate's overlap 0.12 to 0.24 V above the supply for tens of
  picoseconds, and each took the same `estimate_override`, 0.3 V. Ledare's own
  inverter sat at 0.107 V and the buffer at 0.103 V on gf180mcuD, passing only
  within the transient's 7.4 mV tolerance: a figure that a minimal inverter
  barely meets separates nothing.
- GF's own models (the PDK's sm141064.ngspice, `typical`, `sw_stat_global` and
  `sw_stat_mismatch` 0, ngspice's operating point with gmin 1e-18): a 1.2/0.28
  µm pfet_03v3's drain junction, 0.6 µm² and 3.4 µm of perimeter, forward-biased
  against its body with gate and source on the body, conducts at 125 °C 3.0 pA
  at 0.1 V, 0.19 nA at 0.24 V, 1.1 nA at 0.3 V, 20 nA at 0.4 V, 0.37 µA at 0.5
  V, 6.8 µA at 0.6 V and 126 µA at 0.7 V; at 27 °C 0.04 fA at 0.1 V, 0.09 pA at
  0.3 V, 0.2 nA at 0.5 V and 0.45 µA at 0.7 V. Class and polarity barely matter:
  at 125 °C from 0.1 to 0.4 V, nfet_03v3 (L 0.28 µm), pfet_06v0 (L 0.5 µm) and
  nfet_06v0 (L 0.7 µm), with the same junction, are within about 25 % of it, at
  0.3 V 1.09 (pfet_03v3), 0.94, 0.95 and 0.95 nA.
- Normal operation generates far more body current, by impact ionization, which
  GF's 14.3 says its core latch-up rules cover ("core latch-up rules only
  addresses the latchup immunity from the internal substrate current generation
  of MOS devices under normal operation"): the same 1.2/0.28 µm nfet_03v3 at
  V_DS 3.63 V, swept over V_GS, peaks at 3.2 µA of body current at 27 °C and 2.1
  µA at 125 °C, the pfet_03v3 at 41 nA and 30 nA. So at 0.3 V and 125 °C a
  PMOS's junction, 1.09 nA, conducts about 28 times less than that PMOS's
  simulated peak body current, 30 nA, and an NMOS's, 0.94 nA, about 2000 times
  less than that NMOS's, 2.1 µA; 0.4 V, 20 nA, would be about level with the
  PMOS's.
- A NOR2 like the downstream one (ss, 125 °C, 3.63 V, 10 fF load, each series
  PMOS 2.4 µm in two fingers, each NMOS 0.6 µm): a 50 ps input edge kicks the
  series node 0.24 V above the supply, past 0.1 V for 49 ps, and the node's two
  junctions, by their modelled diode, conduct about 7e-21 C an edge, 0.04 of an
  electron's charge; a 20 ps edge kicks it 0.44 V, about 7e-19 C, four
  electrons. At 0.3 V and 125 °C the device's channel conducts about 18 times
  its junction (the operating points above, 20 nA at the drain against 1.09 nA
  at the body), so a kicked node discharges through the channel.
- GF's words ask for less than the old figure held: 14.3.3 speaks of a diode
  "under dc forward bias" and of "significant over voltage and under voltage
  conditions", and 14.3 of junctions that the circuit "expects ... to be forward
  biased" (third_party/drc/gf180mcuD/coverage.md, "14.3 forward-biased junction
  I/O-rule trigger" and "14.3.3 forward-biased diode marking and rings").
- 0.3 V was the alternative that the estimate's `spread` already named and that
  decision 9 weighed.

It still catches real conduction: the buck stage's switch node, 0.68 V below vss
in each dead time, stays past it and keeps its `forward_biased` statement. The
probe decks were scratch decks of the change, not kept; the figures above are
enough to redo them. *Caveats*, which keep it ROUGH: comparing a junction's
injection with impact ionization's substrate current as triggers of latch-up is
Ledare's argument, not GF's, and no reliability or latch-up expert has reviewed
it; the models' junction is an ideal diode (`njs` 1, 1.01 and 1.0541, no
recombination term visible at a low bias), so the real current at a low bias may
be higher than modelled, against those margins, about 28 times for a PMOS and
about 2000 times for an NMOS, each to a simulated peak, not a measured one; the
check stays a test of the peak voltage, so a very fast edge can pass 0.3 V
harmlessly and is still refused, and a slow excursion just below it is accepted;
and the diode bias check reads the same figure, so a diode's anode may now stand
up to 0.3 V above its cathode on gf180mcuD, of either polarity. *Rejected:*
SKY130's ranges class for class, the previous decision (above); 0.4 V (level
with the PMOS's own body current in normal operation, no margin); a figure of
current from GF's diode model at the excursion (the check holds volts, and it
would need a figure of current and a measurement of its own); a peak-and-duty or
charge allowance for forward bias, which would pass a fast edge's few electrons
(deferred until a block needs one; the transient figure stays without the
forward bias: signoff.md, "A block may hold its devices' transients to a figure
of its own, ...").

**gf180mcuD's diffusion's stress is Ledare's rough estimate, BSIM4's stress form
with SKY130's coefficients of the class of the same role against the reference
length of GF's own cards, which a block declines or scales as it does any
estimate (decided by the user, 2026-11-08: proposals/done/diffusion_stress.md,
"gf180mcuD's stress, by Ledare's estimate").** GF's cards set `ku0`, `kvth0` and
`kvsat` to 0, 196 of its 198 by stating it and two by BSIM4's default, without a
stated reason, against a `saref` of 0.44 µm in its 3.3 V devices' cards and 1 µm
in its 6 V devices' (`pfet_06v0`'s by BSIM4's default), so each finger's SA and
SB, which the extraction writes (signoff.md, "Each finger's sa and sb are ..."),
move nothing there. `estimated_diffusion_stress` gives each class and polarity
SKY130's KVTH0, KU0, WKVTH0 and WKU0, from nfet_01v8's cards and lod.spice, and
GF's `saref` as its reference, which Ledare's copies of GF's models write into
GF's subcircuits of the four classes' cells, and each extracted finger takes at
the scale that its block's choice gives
(ledare/toolbox/ngspice/docs/decisions.md, "Ledare's estimate of a PDK's
diffusion's stress is written into the PDK's MOSFET subcircuits ..."). The
reference is the `saref` that GF's cards state, on an assumption: that GF
characterised its devices at that geometry, so that a finger drawn as the card
states is the device that it describes, which moves by nothing, and any other by
the stress beyond it, as BSIM4's terms are differences of 1/(SA + L/2) from the
reference's. The cards don't establish it: with their coefficients at 0, nothing
that they predict depends on `saref` (b4v5temp.c), and no source of GF's that
Ledare has says at what geometry its devices were measured. On that assumption
SKY130's reference, 1.04 to 3.0 µm by bin, would count again what GF's card
holds: against its 3 µm a core NMOS finger 1 µm wide and 0.28 µm long at SA = SB
= 0.44 µm moves its |Vth| by +23.0 mV and its mobility by −7.7 %, a PMOS one by
−77.1 mV and +9.9 %; without it, neither reference is the better, and GF's at
least moves a finger drawn as the cards state by nothing. The current mirror, a
ratio of its fingers, moves alike against either: after layout its mean ratio by
−6.11 % against both, and its worst ratio over its conditions by −7.32 % against
GF's reference and −7.35 % against SKY130's 3 µm, as a ratio cancels what its
fingers share. The classes follow "An estimate from another PDK's figures for a
device class takes those of that PDK's class of the same role, ...": `core`,
GF's 3.3 V devices, takes SKY130's 1.8 V devices' coefficients, and
`thick_oxide`, its 6 V devices, SKY130's g5v0d10v5's; GF's 5 V devices, which no
class names and no block draws, get none, and would take g5v0d10v5's by the same
role. It is a rough estimate, and how far it holds is uncertain. Its
coefficients are another process's, of another node and its isolation, which
SKY130 fitted to its own devices over its own diffusion lengths, extrapolated to
GF's process and, against GF's reference, to diffusions tens of µm long;
SKY130's own classes span 7.9e-9 to 3.5e-8 V m of KVTH0, and no figure of GF's
process holds them. So the shifts that it gives a finger inside a long
diffusion, +77 to +93 mV of a core PMOS's |Vth| at 3 to 30 µm against 0.44 µm,
and with them the folded cascode's shortfalls after layout (blocks.md, "On
gf180mcuD the folded cascode lists ..."), are as uncertain. It applies BSIM4's
form whole, the mobility's term too, as ngspice applies it to SKY130's own cards
since a patch of its BSIM4 code, which had set the mobility back to the
unstressed one (third_party/ngspice/README.md, "Patches"): a core NMOS finger 1
µm long, at 0.27 µm against 3 µm, near threshold in the linear region, moves by
−14.7 % with SKY130's cards and by −14.8 % by the estimate
(ledare/pdk/stress_bsim4_test.py, which wraps SKY130's cards, their KVTH0 and
KU0 set to 0, in a subcircuit as the copy writes GF's). A block declines it, or
gives its own scale of the coefficients, with a reason (blocks.md, "A block
declines one of Ledare's estimates ..."), which its spec checks and sweeps take
as they take a mismatch's and its Spec line names (signoff.md, "The spec's line
names what its results rest on ..."). *Rejected:* SKY130's reference (on the
assumption above, it counts what GF's card holds again); the coefficients
written into the cards, as KVTH0, KU0 and KVSAT, which BSIM4 would apply with
KVSAT's factor too (GF's cards of the four cells are copied into each corner's
section of them, 16 bins of each 3.3 V cell in each of six, about 200 cards in
15 sections, any one of which, missed, would leave a corner without the
estimate, where the subcircuits are in one section that every corner loads);
"Ledare's estimate" (no measured figure of GF's process or of a like device
within its range).

**gf180mcuD's contact coverage is Ledare's rough estimate in DMF.4's form, the
most that a centred column of contacts at CO.2a's space leaves past its end,
0.305 µm, of the sources and drains alone (proposals/done/pdk_rules.md, decision
7; the figure, measured first against the rows, the author's call on G20).**
DMF.4 ranks a transistor's contacts, a corner contact the worst and a column
across the region the best, and DFM.10 says that a corner contact raises a
matched device's drain resistance, guidelines without a figure. The check's own
form is DMF.4's, each source or drain's widest stretch along its gate that no
contact reaches (signoff.md, "The contact coverage reads each net's runs without
a cut, ..."), so the estimate gives its figure alone
(`estimated_contact_coverage`, a rough estimate, from the same PDK's figures,
CO.4, CO.1 and CO.2a): a column at CO.2a's space, 0.25 µm, centred, as layout-c
and the rows (mos.py) draw one, leaves that space between its contacts and, past
each end, CO.4's 0.07 µm and less than half of a contact and a space, CO.1's
0.22 µm and CO.2a's, or another contact would fit, so 0.305 µm at most, which
the estimates' test derives from the descriptor's contact. The figure assumes
the column centred: one pinned to an end can leave up to 0.535 µm at the other
and fall short with no room for another contact. So a region of any width meets
it by a centred column, one just under 0.83 µm, which holds one contact, leaving
up to 0.305 µm on each side of it; a corner contact falls short on a region over
0.595 µm, and a centred one where a second fits with room to spare, over 0.83
µm, as DMF.4's layouts a and b. Decision 7 took DFM.10 as held alike by a figure
that holds a corner contact on any region wider than a contact, 0.36 µm with
CO.4's enclosures, and neither 0.305 µm nor CO.2a's 0.25 µm does, nor would any
figure that a region of every width can meet, which is 0.305 µm at least: a
corner contact passes up to 0.595 µm at the one and up to 0.54 µm at the other,
so a matched pair at MP.9's least width, 0.44 µm, one with a corner contact and
one centred, passes either. So DFM.10's comparison of matched devices' contact
positions is the matching test's same contact positions (signoff.md, "Every
matched group asks for the same contact positions, ..."). The rows' sources and
drains on every gf180mcuD layout meet it, at worst 0.295 µm (signoff.md, the
same entry). *Rejected:* CO.2a's 0.25 µm alone (no contacts meet it on regions
of some widths, 0.72 to 0.83 µm, and 5 µm among others: 88 of the rows' 843
sources and drains, none of which holds another contact, would fall short, and
it holds DFM.10 no better); SKY130's licon.12, 5.7 µm (another PDK's rule of the
same quantity, which passes a corner contact on any region narrower than that,
so DMF.4 in part and DFM.10 not at all, decision 7's alternative); estimates.md
as it stood, the hazard unchecked with its reason corrected (decision 7's other
alternative); a figure of a conductor's squares (gf180mcuD has no local
interconnect, and DMF.4 asks nothing of metal).

**A PDK's declared sign-off estimates and its listed check tools' configurations
must agree, and `ledare_check_tool` and `ledare_pdk` refuse any mismatch at
analysis.** Five toolbox configuration rules (`voltages_config`,
`resistor_currents_config`, `poly_currents_config`, `hot_carriers_config`,
`signoff_tool_config`) fill their configurations from their own `estimates`
attributes; `diode_bias_config` forwards a compiled `ledare.DiodeBias` `.binpb`
unchanged while declaring the `diode_bias` hazard (`estimates = []`) so
`diode_bias_tool` combines two hazard-declaring configs (`diode_bias` and
`voltages`); `electromigration_config` compiles the PDK's base electromigration
limits alone, while `electromigration_tool`'s `block_filler` (`_block_config` in
`ledare/signoff_reports.bzl`) fills each block's configuration from the planned
pool's `estimates` and the tool's own `estimates` attribute. Together these
replace the legacy central `ANSWERS` selection from `ledare_pdk.estimates`.
Without an analysis check, a PDK could declare a `fills = "signoff"` estimate on
`ledare_pdk` and omit it from that hazard's tool configuration—leaving the check
silently `unanswered`—wire an estimate into a tool configuration without
declaring it on `ledare_pdk`, bypass the check by wrapping a configuration in a
`filegroup` or passing a raw `.binpb`, or pass a configuration built for the
wrong hazard (such as a `narrow_poly` config to `poly_currents_tool`). Each
toolbox configuration rule therefore returns `PdkCheckConfigInfo`
(`ledare/pdk_checks.bzl`, re-exported from `ledare/pdk.bzl`) stating the
`ledare.Signoff` `hazards` it fills and the `PdkEstimateInfo` `estimates` it
took, and a hazard-free program's plain configuration file says so explicitly
via a named `check_config(name = ..., src = ..., hazards = [])` target
(forwarding `src` unchanged without adding an action, and refusing any `src`
that already provides `PdkCheckConfigInfo` so a config rule's output cannot be
relabelled). Each toolbox `pool_check` and `signoff` report program states the
`hazards` its configuration answers on `PdkCheckProgramInfo` (`check_program` in
`ledare/toolbox/signoff/check_program.bzl`, forwarded through `exec_program`,
with `signoff_report` forwarding `:signoff`'s `FilesToRunProvider` directly so
report action keys stay unchanged). `PdkCheckProgramInfo` stays public so a
downstream PDK's custom program can state its own readings and hazards; the
program's stated hazards are trusted and a custom program is responsible for
stating them truly, as this check guards against honest omissions rather than a
PDK that deliberately misstates its own program. For `signoff` and `pool_check`
tools (leaving DRC's estimate-free judge `config` out), `ledare_check_tool`
requires `program` to provide `PdkCheckProgramInfo`, requires any
`block_filler`'s `readings` hazard to be among `program`'s `hazards`, requires
every `config` target to provide `PdkCheckConfigInfo`, refuses any empty-hazard
`config` on a program that answers hazards (so a `filegroup`-wrapped config
cannot hide behind `check_config` beside a real config), requires every
`config`'s `hazards` to be a subset of the program's `hazards` and their union
to equal them, and gathers their `estimates` alongside any `block_filler`'s
`tool.estimates` onto `PdkCheckToolInfo` (`config_hazards`, `config_estimates`).
`validate_pdk_checks_and_pools` in `ledare_pdk` then holds both directions
across every distinct listed tool: every `fills = "signoff"` estimate declared
on `ledare_pdk` must be taken by every listed tool whose `config_hazards`
includes its `answers` (counting a `block_filler` tool's planned pool's
`estimates` as taken so planned estimates are not demanded twice), and no listed
tool may take an estimate absent from `ledare_pdk.estimates` or resolved from a
different `ledare_estimate` target. Any failure names the PDK, the estimate, the
hazard, and the tool, with no build action rerun. *Rejected:* passing
`ledare_pdk`'s estimate list down into each tool config at analysis (creates a
cycle because `ledare_pdk` depends on its checks and tools); silently skipping
`config` targets without `PdkCheckConfigInfo` (a `filegroup` or raw `.binpb`
bypassed the check); taking `hazards` from an attribute on `ledare_check_tool`
instead of `PdkCheckProgramInfo` (a direct `ledare_check_tool` call could omit
`hazards` or pass the wrong hazard and bypass the check); trusting a config's
`hazards` without matching the program's `hazards` (a `poly_currents_tool` given
a `narrow_poly` config left `poly_currents` estimates unchecked); allowing
`check_config` to wrap a target that already provides `PdkCheckConfigInfo`
(could strip a filled config's hazards); validating only in per-family agreement
tests (protects only the bundled PDKs, not downstream PDKs); comparing estimate
names alone without checking `PdkEstimateInfo.label` (would allow a tool config
and `ledare_pdk` to point at two different `ledare_estimate` targets sharing one
`estimate_name`).

**A program reads the part of a PDK's file that it needs, which a build step
extracts, and the file keeps the form in which people read and write it, rather
than files split by what each program reads (asked for by the user, 2026-10-31:
"consider keeping the file structure and then adding a build step that extracts
only the part a later build action needs").** An edit of the file reruns each
extraction, whose output stays the same where the edit isn't of its part, so
that nothing that reads it runs again. The estimates' entry above applies it.
The descriptor and the sign-off file, which every reader loads whole, could
follow (proposals/framework_feedback.md, "An edit to a PDK's descriptor reruns
every block's layout checks"). Stick's `stick_check` reads the descriptor whole
too, for its layers; their extraction can come with the framework's action that
runs Stick's front end (routing.md, "The front end reads each variant as the
build writes it, ..."). *Rejected:* splitting the sources by what each reader
needs, as a listing per kind in listing.bzl or an estimate's words in a file
apart from its figure (the files would follow the build's readers rather than
what they say, and change shape with each new reader); a reader that loads the
whole file (an edit of what it doesn't read reruns it, as a new check's figure
would rerun every planning action).

## Tools

**A package in `third_party` keeps its repository-owned integration code beside
its upstream builds, patches or translated code.** Keeping a tool's build rules,
launchers and tests together makes its provenance and maintenance easier to
inspect. Splitting them by authorship between `tools` and `third_party` would
scatter one integration across both trees. The directory is not a claim that
every file has an upstream author or the same licence.

**Repository-wide lint rules, policy and the HawkEye build overlay live in
`tools/lint`.** They are maintained together with the repository's own checks.
`third_party/lint` holds the upstream `rules_lint` patches.

**The project template's `.bazelversion` matches Ledare's pin byte for byte.** A
checked-in copy travels with the template and works in a project of its own. The
lint build compares the two files so a version bump updates both pins.

**Ledare's Python executables and tests and Rust crates use shared language
requirements from `ledare/language_versions.bzl`.** Each executable and test
sets `python_version = PYTHON_VERSION`, and each Rust crate sets
`edition = RUST_EDITION`, including targets generated by macros and the PyO3
wrapper. Internal tests follow the same policy so that omissions have one rule,
and an update changes the shared constants instead of every target. The
`tools/lint/language_versions.bzl` aspect checks resolved attributes across
repository-owned dependency graphs in the lint build; external dependencies and
the independent DRC package own their requirements. A companion check verifies
that MODULE.bazel registers the shared Python version: module files cannot load
`.bzl` constants. `project_template/MODULE.bazel` likewise declares direct
`protobuf` and `rules_python` dependencies matching Ledare's versions and
registers the shared Python version with `is_default = True` (checked by
`//tools/lint:project_template_language_versions`), so adopting projects can
load `proto_library` and `py_test`, enable `bootstrap_impl=script` in
`project_template/.bazelrc`, and analyze `py_library` targets such as
`ledare_measurement`'s `<name>_library` in wildcard builds (`bazel test //...`,
`bazel build --config=lint //...`) against Ledare's Python 3.12 wheels rather
than `rules_python`'s 3.11 default. Its direct `rules_rust` dependency, matched
the same way, lets `project_template/.bazelrc` set
`--@rules_rust//rust/settings:codegen_units=1` as Ledare's root build does:
without it, rustc in an adopting project splits each crate, Ledare's included,
into several code generation units that it can run in parallel, while Bazel
schedules each action as one CPU, and `@rules_rust` is not visible to a root
module that does not depend on it. The root project chooses the Rust compiler;
Ledare's own root build pins it. Relying on root language defaults in Ledare's
own targets was rejected because toolchain extensions give that choice to the
consuming project. Repeating version literals was rejected because they drift
and make upgrades touch hundreds of targets.

**Ledare declares protobuf 37, uses the matching Python 7.37 wheel, and aligns
rules_python with protobuf's 2.3.0.** Protobuf 35's `MODULE.bazel` called the
deprecated `@rules_rust//crate_universe:extension.bzl` with `crate.from_specs()`
and no `lockfile`, which `rules_rust` 0.71.1+ rejects for non-root modules
whenever `bazel mod deps` evaluates every module extension in the graph.
Protobuf 37.0 switches to `extensions.bzl` with checked-in `Cargo.lock` and
`Cargo.Bazel.lock`, and raises `rules_python` to 2.3.0 (and `rules_cc` to
0.2.18). Ledare updates both `MODULE.bazel` and `project_template/MODULE.bazel`
to `protobuf` 37.0 and `rules_python` 2.3.0 so downstream projects share the
same versions without root-only version overrides, keeping its root-only patches
that hide protobuf's pure-Python runtime and precompile `rules_python`'s
directories. A future graph that selects a newer protoc must update the Python
runtime alongside it. Native decoding keeps its existing errors; parity tests
ignore protobuf 35+'s backend-specific DecodeError suffixes.

**Linux x86-64 and macOS ARM64 use pinned LLVM 23.1.5; other hosts keep LLVM
22.1.8.** The macOS 27 SDK's TAPI files contain `arm64e.x1` entries, which LLVM
22's `ld64.lld` rejects before it can link even Rust's process wrapper or
protoc. LLVM's [upstream fix](https://github.com/llvm/llvm-project/pull/224185)
first shipped in 23.1.3; MODULE.bazel pins both 23.1.5 archives by SHA-256. The
shared release keeps compiler and formatter behavior aligned on these hosts. Mac
builds default to macOS 15.0 for both targets and build tools in Ledare and the
project template. The pinned KLayout Ruby archives target 14.0 on ARM64 and 15.0
on x86-64. A shared 15.0 minimum covers both architectures and keeps the
executable's deployment target consistent with the objects it links.
Architecture-specific settings would complicate downstream configuration, and
suppressing the linker warning would leave the deployment targets mismatched.
Ledare registers that toolchain in its own root build. The LLVM extension
accepts only the root module, so the project template registers the same
toolchain and Linux sysroot in its own MODULE.bazel and disables host compiler
detection. `//tools/lint:project_template_toolchain` compares the parsed
structure of the marked C/C++ toolchain sections, including versions, archive
hashes, sysroot pins and registrations, in the lint build. A source repository
exposes the template's pin files to sandboxed checks because Bazel omits ignored
directories from the source links in its execroot. These sections use literal
arguments and matching names and statement order; comments and formatting may
differ. More general Starlark expressions are rejected rather than interpreted.
A shared `.bzl` constant was rejected because MODULE.bazel cannot load it;
relying on users to update duplicate pins was rejected because they drift. A
consuming project can choose a different compiler, but the shipped template
matches Ledare's. *Rejected:* the host's Apple linker (no pinned linker, and
Linux's LLD flags would need to be removed); editing the installed SDK or
forcing an older one (changes or constrains the host instead of fixing the
pinned tool); keeping Linux on an older compiler (different compiler and
formatter behavior between these hosts).

**Python tooling reads available memory and native thread counts through pinned
psutil.** The sweep's default jobs fit three quarters of its available-memory
estimate, falling back to one job if it cannot read it; the BLAS cap's test
counts all the process's OS threads, including the libraries'. Both APIs work on
Linux and macOS. *Rejected:* total memory (ignores other uses of RAM),
`threading.active_count` (misses BLAS threads), `/proc` alone (Linux only), and
handwritten bindings to Darwin's structures (duplicates psutil's maintained
native implementation for two callers).

**PyArrow is pinned in Ledare's universal lock, `requirements.in` and
`requirements_lock.txt`, beside its other wheels, and only a look's Python
targets depend on it: `//ledare/spec/look:tables` and what a look's
`<name>_python` runs (proposals/done/looks.md, step 5).** An agent reads a
look's tables with a reader that it needn't install, and Ledare's Python 3.12
wheels for its three platforms give it one version everywhere. A project that
builds no look doesn't fetch the wheel: the pip hub, `@pypi`, is a repository of
aliases, and each wheel is a repository of its own that Bazel fetches only when
a target that it builds depends on it. Its extension reads PyPI's index of every
locked package when it is evaluated, which is metadata, not a wheel. Measured on
macOS ARM64 with the pin: with PyArrow's wheel repository and its entry in the
repository cache removed, a build of targets that depend on numpy, SciPy,
KLayout and protobuf (`//ledare/sim/waveforms:waveforms_test`,
`//ledare/spec/look:look`, `//ledare/tests/look_test:tables_test`,
`//framework_tests/private/looks:decisions_check`) fetched those wheels' and not
PyArrow's, whose repository and cached wheel stayed absent; a build of
`//ledare/tests/look_test:pyarrow_test` then fetched both. The pin is 25.0.1,
the last release that reads numpy 1.26, which Ledare keeps: 26 refuses to import
below numpy 2. *Rejected:* a lock of its own (a second hub and a second lock for
a wheel that the one hub already fetches only where it is used); a reader of
Ledare's own in Python (a third reader of the format, where PyArrow is Arrow's
own and read the prototype's plots bit for bit); an unpinned PyArrow that an
agent installs (outside Bazel, and another version on each machine); 26 or later
with numpy 2 (moving the benches to numpy 2 is checked on its own, as
`requirements.in` says).

**Adopting projects use `ledare/format` for block-source formatting and lint.**
`ledare_format` declares `format` and `format.check` commands for drawn
schematics, Stick, benches, specs, Starlark scripts and Bazel files, Python and
Markdown. They use the same native formatters, Ruff, Buildifier and mdformat as
Ledare's own commands; Buildifier's fixable warnings are shared and exclude
integer-division, whose fix would change a script's arithmetic. The project
selects its Python lint configuration. `ledare_format` is a symbolic macro;
`ledare_lint` is a rule. The template explicitly lists each format and checker
in their `formatters` and `checkers` attributes so users can remove entries
individually, including Ruff and Markdown link checking. An empty list disables
all checks for that target. Implicitly enabling every format was rejected
because it hides the project's choices. Check modes explicitly disable Ruff
fixes, including fixes enabled by the project's configuration.

`ledare_lint` checks a declared, watched source view across BUILD package
boundaries, including unreferenced files, and exposes its report in the existing
`rules_lint_human` output group. The view renames source files so that BUILD
files do not create packages in it, and retains original names for language
dispatch and diagnostics. The project owns its exclusions. Lint runs without Git
or source writes in a sandbox, and checks local Markdown links as well as code
and data formatting. Data-format checks know syntax and canonical text, not
block schemas or PDKs. Formatting commands use Git discovery and attributes as
Ledare's do. Repository-specific SPDX and licensing policies remain in Ledare's
own tooling. The nested `project_template` workspace is ignored by Ledare's
package discovery and license inventory, while its documentation remains
link-checked.

Repeating formatter versions and safe-fix flags in the template was rejected
because they would drift. Importing Ledare's complete formatter target was
rejected because it includes its own LLVM and SPDX setup. Ruff and Buildifier
are regular module dependencies because adopting projects run them too.

**Ruff lint resolves first-party imports against the declared Python source
paths.** The lint runner recreates those paths in a temporary directory, uses it
as Ruff's project root, and passes the source text on standard input. That lets
Ruff find modules and package markers under their original names, as it does
when formatting in the checkout. Generated modules that aren't part of the
source view can be classified explicitly with Ruff's `known-first-party`.
*Rejected:* depending on workspace paths in a lint action, which makes the
result depend on sandboxing, and requiring every project to list its packages in
the Ruff configuration.

**Authored Markdown is formatted by pinned mdformat with its GFM extension and
80-column prose wrapping, through `//:format` and `//:format.check`.** The
formatter understands paragraphs, lists, tables, links and code blocks, so
tables, code and indivisible inline constructs may exceed the target width.
Ordered lists keep consecutive numbering. Tables are compact
(`--compact-tables`): a cell has one space on each side and no padding to its
column's widest, so a row is as wide as its content and an edit shows only the
rows it changes. The existing rules_lint dispatch discovers files and honors Git
attribute exclusions; generated DRC coverage documents retain their generator's
format, and the completed PDK inventory its cited source lines, through
`.gitattributes`. *Rejected:* hand wrapping (repeated review corrections); a
blanket line-length check (rejects legitimate tables and code); Prettier
(another runtime, when the pinned Python toolchain already supported a Markdown
formatter; Node came later, for JavaScript, and moving Markdown to it would
reformat every file for no gain); padded tables (a row of the repository's prose
tables ran to 2,300 columns, and an edit of a column's widest cell re-padded
every row).

**JavaScript is formatted by Prettier and linted by ESLint through rules_lint,
and tested under Node through rules_js, with a Node that Bazel fetches.** The
first JavaScript is the layout/GDS view's script (ledare/view/layout), which a
page holds inline, and its tests are why Node is in the build: they run in
`bazel test //...` by Node's own test runner (`node:test`), with no browser and
no display, on a canvas that records the calls made on it, written in the tests,
in a document of jsdom's (proposals/done/layout_in_rust.md, "The GDS view"). One
test draws pixels, to hold the script's look to KLayout's render
(layout_library.md, "A GDS file is shown by `gds_view`, ..."), on
`@napi-rs/canvas` 1.1.0, which is jsdom's own optional canvas peer: the canvas
API on Skia, built in, with no display. Its native binary is a package for each
platform, which its optional dependencies select, pinned by integrity in the
lockfile as every package is, with no install script; on Linux it links glibc
and libgcc alone. It draws text in the host's fonts, which a build may not have,
so no test holds pixels of text. *Rejected for it:* node-canvas (`canvas`),
whose binary comes from its install script, which fetches one from GitHub,
outside the lockfile, or builds one against the host's Cairo and Pango, neither
hermetic, and which no install script may run here anyway. A test uses one CPU:
one process, one test at a time (`--test-concurrency=1`,
`--test-isolation=none`). rules_js fetches the Node that MODULE.bazel pins and
never runs the host's; the npm packages that package.json names exactly, with
their dependencies, are pinned by integrity in pnpm-lock.yaml, which the pnpm
that rules_js pins writes. Alpine is the first that a build output holds: a
view's whole page embeds its build for a page, which ledare/view/common/alpine
copies out of the package, so that the page loads nothing (schematics.md, "The
schematic view is a fragment that its host supplies Alpine to, ..."). Bazel
installs the lockfile's versions alone and checks each one's integrity.
pnpm-workspace.yaml lets no package run an install script, and has pnpm resolve
no version younger than two weeks; that guards a fresh resolution only, as a
relock keeps a younger version that the lockfile already holds, so a relock's
versions are checked for their age too. package.json, pnpm-lock.yaml and
pnpm-workspace.yaml are npm's and pnpm's own files, not formats of Ledare's
(AGENTS.md, "Conventions"). `//:format` gives JavaScript, CSS
(`ledare/view/**/*.css`), and the JSON that rules_lint counts with it,
package.json among them, to Prettier, in its default style, reading no
configuration file or .editorconfig, so that none outside the repository changes
it. `--config=lint` runs ESLint's recommended rules on each `js_library`'s
sources (//:eslint.config.mjs), every warning an error: a `.js` file as a
browser script, a `.mjs` file as a Node module (or browser ES module under
`ledare/view/**/js/` and `ledare/view/layout/gds/`). Interactive viewer ES
modules are bundled hermetically at build time into one self-contained inline
IIFE per view by pinned `esbuild` (`ledare/view/bundle.bzl`), whose
platform-specific native binaries install via optional dependencies with no
install scripts (just like `@napi-rs/canvas`). rules_lint 2.9.0's ESLint report
needs chalk, which ESLint 10 no longer brings, so
third_party/lint/rules_lint_eslint_10.patch backports rules_lint's own fix until
a release has it. *Rejected:* Biome (formats and lints as one binary without
Node, but needs Starlark of Ledare's own and runs no test); Oxlint through a
newer rules_lint (one binary too, whose aspect loads rules_js's Starlark all the
same, and no test); a script that no test runs (judged worse than Node in the
build); the tests in a headless browser (the page as a reader sees it, but some
hundred megabytes that the build must fetch and run in its sandbox: for what
escapes the canvases that stand in for it); ESLint 9, which needs no patch (its
last release was in July 2026).

**Local Markdown links and heading anchors are checked hermetically by
`//tools/lint:markdown_links`, including in the lint build.** The pinned
markdown-it-py parser reads links, reference links, images and HTML anchors,
excluding code examples and comments. A source-only view supplies every `.md`
file across package boundaries and an inventory of source paths: changing a
linked non-Markdown file's contents needn't rerun the check. Heading IDs follow
GitHub's lowercase, punctuation removal and duplicate suffixes, from rendered
heading text so that images contribute no alt text and raw HTML headings share
the numbering. Fragments on non-Markdown targets belong to their viewer.
Formatting exclusions do not exempt links. *Rejected:* regular expressions over
Markdown (misread code, references and nested markup); network checks (external
availability cannot define a build's result); a Git scan inside the action
(unavailable on remote workers).

**First-party source, Markdown and `.commented.txt` files carry Lumiary AB's
SPDX notices, applied and checked by pinned HawkEye.** Files in `blocks/`,
`docs/` and `tools/` use [Apache-2.0](../../../LICENSES/Apache-2.0.txt). Files
in `framework_tests/` and `ledare/` use
[GPL-3.0-only](../../../LICENSES/GPL-3.0-only.txt). Files under
`project_template/` use [0BSD](../../../LICENSES/0BSD.txt) and omit SPDX headers
so adopting projects can copy them directly. The policy in
[`tools/lint/spdx_policy.bzl`](../../../tools/lint/spdx_policy.bzl) lists the
file extensions that HawkEye checks in the configured directories, including
`.h.in` and `.sh.tpl` templates. Plain text that accepts a leading `#` comment
header uses `.commented.txt`. A blanket rule for `.txt` would also select files
that must preserve literal content. A textproto's two schema lines follow its
SPDX notice where present. Layout and sign-off report golden writers use the
notices supplied by their Bazel declarations. Stick expansion goldens use
`.stkexp`, which selects HawkEye's script style through the shared extension
list. `//:format` runs HawkEye after the language formatters. `//:format.check`
checks the notices using the same policy. Building HawkEye with Cargo would
duplicate the binaries the upstream release already supplies for the supported
hosts. A check for SPDX identifiers alone would miss incorrect owners and
comment styles.

**The lint build checks each Bazel rule's effective license and the SPDX notices
on third-party files.** The root, `blocks/`, `docs/` and `tools/` packages use
the Lumiary AB Apache-2.0 declaration. `ledare/` and `framework_tests/` use the
Lumiary AB GPL-3.0-only declaration. Each BUILD explicitly sets its package
default, because Bazel uses the repository default rather than a parent
package's default. The repository default is an unassigned marker so that an
omission shows up in lint.

Each BUILD declares a package-scoped license `genquery`. Its `siblings()`
expression reads rule labels from the fully loaded package, including aliases
and private, manual or incompatible rules made by macros and finalizers. The
source inventory finds every real BUILD, including export-only packages, and the
pinned Starlark parser checks the top-level query call and first-party defaults.
External BUILD templates have the suffix `.BUILD.bazel` and are checked as
files. The lint aspect requests the queries, so the report can run without
building the audited rules' actions. *Rejected:* a finalizer's
`existing_rules()` snapshot (misses other finalizers' rules), an aspect on each
audited target (aliases and manual rules can escape it), checking BUILD text for
target attributes (would have to reproduce Bazel's macro expansion and
defaults), and keeping a separate list of audited packages (new packages could
escape).

Third-party files retain their original holders and license terms. The
[attribution policy](../../../third_party/licenses/README.md#spdx-annotations)
defines which sources contribute to a rule's metadata and records the known
provenance gaps.

**Textprotos are formatted by the pinned LLVM toolchain's clang-format, in
TextProto mode, through `//:format` and `//:format.check`.** The style uses
two-space indentation and an 80-column limit, reflowing comments and aligning
adjacent string literals without changing field order or values. The language is
explicit because clang-format does not recognize `.txtpb`. The commands discover
tracked and untracked files that Git doesn't ignore, or take explicit files and
directories, as the other formatters do. They honor rules_lint's Git attributes
too: `.gitattributes` excludes generated `*_golden.txtpb` snapshots, whose
entry-per-line form is held by layout_library.md, "Golden hashes pin the blocks'
layouts". *Rejected:* hand formatting (nested comments and adjacent literals
drift); txtpbfmt (a separate Go toolchain and dependency graph for a language
the repository's pinned LLVM already formats); protobuf's parse-and-print (loses
comments).

**A textproto that the build compiles to binary is compiled by one C++ program
on protobuf's own text-format parser, `binary_proto` (tools/proto), which reads
the message's descriptor sets and its full proto name.** The rule
(tools/proto/binary_proto.bzl) takes the message's `proto_library`, whose
transitive descriptor sets it passes, and the name, as the file's
`# proto-message` header gives it. A rule that derives the message or its
descriptors runs the same action through `binary_proto_action`: ledare.bzl
compiles raw `parameters_files` and `requirements_files` `.txtpb` inputs as
Stage 1 (`name_<pdk>_parameters_file_binary`,
`name_<pdk>_requirements_file_binary`, with `allow_partial = True` and
`allow_extensions = True`; Stage 2 merged parameters and requirements are
written directly as deterministic `.binpb` by
`//ledare/params:merge_parameters`), its parameters view's manifest, and each
shard of a spec check's report, for the sign-off table and the verification
views, by `//ledare/spec:spec_report_proto`. The program builds a
`DescriptorPool` of the sets, refusing a file that two of them define
differently, parses the file with `TextFormat::Parser` into a `DynamicMessage`,
and writes it serialized deterministically, by a file that it renames, so that a
failed run leaves no output; of every textproto that the build compiled when it
replaced Python's compiler (`text_format.Parse`,
`SerializeToString(deterministic=True)`), it wrote the same bytes.

Protobuf's C++ parser defines the format (the owner's decision, 2026-11-27): the
program doesn't imitate Python's parser. It adds refusals of its own only where
the parser would otherwise write something other than what the text plainly
says, or drop part of it, without an error, each failing as
`<source>:<line>:<column>: <reason>`: a file that isn't UTF-8 and a string
field's value that isn't; a carriage return that no line feed follows, anywhere,
in a string and at the file's end too, by one rule (the format ends a comment
only at a line feed, so that a comment would swallow what an editor shows as the
next line; CRLF is a line's end), which is stricter than Python's compiler,
which took a bare carriage return as a line's end, and than the specification,
which takes it as whitespace; an octal escape above `\377` (wrapped to a byte),
a `\U` escape beyond U+10FFFF (written as its own text) and a surrogate's escape
without its pair (written as bytes that aren't UTF-8); a number beyond a
double's range, or a float field's value beyond a float's (written as infinity,
as the specification says; `inf` is written `inf`); a singular field given twice
where the parser keeps the last, a field without presence first given its
default; an extension (refused by default; opt-in `--allow_extensions` /
`allow_extensions = True` accepts extensions while keeping all strict checks
reaching inside them, preserving `message_set_wire_format` descriptors and
MessageSet `[pkg.Type]` lookup in the shadow pool), and an `Any` in its expanded
form (`[type.googleapis.com/Name] { ... }`), which no compiled message has and
the checks after the parse don't reach inside (an `Any` by its fields,
`type_url` and `value`, is bytes, and taken); and a name that its message
reserves, which the specification and the parser skip with its value. A missing
required field fails as `<source>: Message missing required fields: <paths>`;
the parser gives no place. A number below a double's range, and an integer past
2^53 for a double, round, as a float given more digits than it holds does. The
other silent cases that the parser could have are loud errors in it: control
characters and NUL outside a string, an unterminated or multi-line string, a
byte-order mark, an unknown field, extension or enum name, a closed enum's
unknown number, field numbers, a field with presence or a oneof given twice,
text after the last field; no "allow unknown" switch is on, and partial messages
are refused by default (opt-in `--allow_partial` / `allow_partial = True`
accepts missing required fields for partial overlay textprotos such as a
variant's or parent block's raw input file, while keeping every other refusal).
(A singular field given twice, and a float's overflow, are found by parsing the
text a second time by descriptors in which every field is repeated and every
float a double; a refusal's place is the offending token's own, a list's value's
too.)

Where it parts from Python's parser, which the specification (protobuf.dev,
"Text Format Language Specification") or C++ decides, as tools/proto's test
holds: a bool takes any unsigned integer spelling of 0 or 1 (`0x1`, `01`); a
minus may have whitespace or a comment before its number (`- 1e-14`); a leading
plus is refused (`+1e-14`); `\?` is `?`, where Python kept the backslash; a
surrogate pair's escapes (`\ud83d\ude00`) are one character, where Python
refused them; a map is written each key once with its last value, sorted by the
keys, where Python wrote its sorted entries from the end (numbers' largest
first), as the program sorts it, the text parser leaving a map the list of its
entries; a message without a required field fails as a parse, where Python's
serialization failed; an error's column is at the token after a field's name,
where Python's was at the name. As the expanded `Any` is refused, its type URLs
and the strings within it are no difference. No compiled message reaches a map,
an extension or an `Any`, and no checked-in textproto, spec report or merged
requirements file holds a bare carriage return or a refused escape.
tools/proto/binary_proto_test.py holds each refusal and difference, and the
program to Python's bytes on random messages of every kind of field of proto3
and of edition 2023 (required fields, closed enums, delimited messages), as the
blocks' requirements are, and on texts where the parsers could part. The PDK's
four textproto families (`<pdk>.txtpb`, `<pdk>_signoff.txtpb`,
`<pdk>_cell_devices.txtpb`, and `<pdk>_estimates.txtpb`) compile with
`//tools/proto:binary_proto` too: a small Rust splitter
(`ledare/pdk/split_estimates.rs`, run by `split_estimates` in
`ledare/pdk/estimates.bzl`) splits the compiled `<pdk>_estimates.binpb` into
per-estimate binaries, and `//ledare/pdk:pdk_files_test` holds the PDK-specific
semantic checks (quantities, conditionally required figures, and misplaced
descriptor hazards) on the compiled binaries ("A PDK's descriptor and sign-off
file are compiled to binary protos, ..."). *Rejected:* a Python compiler of the
message's `py_proto_library`, as there was (Python on the build path; a compiler
per message, whose Python module a macro had to guess from the message's name
where the message is derived, as a block's requirements' is); imitating Python's
parser where it parts from C++'s (the specification and protobuf's own
implementation define the format, and Python's compiler is gone); a hand-written
parser (protobuf's own defines the format); protoc's `--encode` (its errors name
the file `input`).

**C and C++ follow Google's C++ Style Guide: the pinned LLVM toolchain's
clang-format formats them in Google's style through `//:format` and
`//:format.check`, and its clang-tidy holds Google's checks and names in
`--config=lint`.** `.clang-format` is `BasedOnStyle: Google`, which rules_lint's
dispatch applies to C and C++ files as it applies Ruff to Python's.
`.clang-tidy` turns on `google-*` and `readability-identifier-naming` at the
guide's names (PascalCase types and functions, snake_case variables, a class's
members with a trailing underscore, `kConstants`, `PATH_TO_FILE_H_` guards),
every warning an error, in the repository's own headers alone, which its
`HeaderFilterRegex` names, as rules_lint 2.9.0 quotes its own filter so that
clang-tidy takes it for a file. Errors are `absl::Status` and `absl::StatusOr`,
never exceptions: the solver's C ABI catches every exception that its C++ raises
and answers with a status that says so (routing/lowering/solve/cpsat_c.cc).
*Rejected:* cpplint (rules_lint has no linter for it, and clang-tidy's
`google-*` checks hold what it would); clang-format alone (it checks no names).

**OR-Tools' CP-SAT is built from source by Bazel, at a pinned commit of
OR-Tools' main, in a configuration of its own: optimized, and C++20, which
OR-Tools needs.** MODULE.bazel fetches it as a checksum-pinned `http_archive`.
The archive uses the repositories visible to Ledare, so a downstream module can
build the same solver with Ledare's patches and without an override. CP-SAT uses
Abseil, protobuf and zlib. The upstream BUILD files load Skylib and Go rules
while Bazel reads their packages. Abseil stays at 20260817.0, protobuf at 37.0
(no compatibility patch needed since 35+), and rules_cc, bazel_skylib and zlib
keep the versions that Ledare's tools build with. A transition
(third_party/ortools/native.bzl) builds OR-Tools' targets and the code that uses
them with optimization and C++20. Ledare's other C++ builds as C++17 in the
default mode. The code that uses them is the solver's C++
(routing/lowering/solve/cpsat.h and its C ABI), the pin's reproducers
(third_party/ortools/reproducers_test.cc), and the Rust that links the solver,
the lowering's program and the crates' tests that solve, which native.bzl's
`native_binary` and `native_test` build there; `native_clippy` checks such a
target's Rust there for `--config=lint`, as lint's own configuration builds
OR-Tools' C++ as C++17, which it doesn't build in. Those targets are compatible
with that configuration alone, so that `bazel build //...` reaches them through
the transition, and lint's configuration sets its flag, so that clang-tidy reads
them. A cold build of CP-SAT's library took 67 s on 32 cores, 1,858 s of its
actions, and 3 s from the disk cache. The patches, the reproducers of the issues
whose fixes the pin holds, and when to move it are in
third_party/ortools/README.md; the solver's own decision is routing.md, "The
metric solve runs CP-SAT, ...". *Rejected:* the registry's 9.15 (three wrong
answers in its presolve); bumping protobuf for OR-Tools alone at the time
(Ledare later moved to protobuf 35 and 37 for independent reasons); C++20, or
optimization, for the whole repository (every C++ tool would build again, and
every check that they run would run again); OR-Tools' own MODULE.bazel (its pip,
maven and Go extensions would join the repository's, pip's querying PyPI for
OR-Tools' requirements); `archive_override` (it takes effect only in the root
module); `git_repository` (the checksummed archive can be reused from the
repository cache).

**Rust crates come from crates.io through crate_universe, each pinned by its
checksum in lockfiles under //third_party/rust.** MODULE.bazel names each crate
that Ledare's Rust uses directly (`crate.spec`), with its default features off
where it needs none, for Linux on x86-64 and macOS on ARM64 and x86-64;
`CARGO_BAZEL_REPIN=1` rewrites the lockfiles after a spec or the supported
platforms change, and a build without it fetches what they pin. The first is
`sha2`, for the merge tool's and the solver kernel's SHA-256
(ledare/toolbox/ngspice/docs/decisions.md, "Merging is a Rust program, ..." and
"A solver action runs the kernel alone, ..."), which uses the processor's SHA
instructions where it has them, as Python's hashlib does: a stage's requests can
be hundreds of megabytes. The runfiles library is rules_rust's own
(`@rules_rust//rust/runfiles`), the argument parser that replaces the programs'
ports of Python's argparse is `lexopt` (default features off, no dependencies;
proposals/done/layout_in_rust.md, step 19), and the protobuf runtime is buffa
but in the kernel and the merge tool ("Ledare's Rust reads and writes protobuf
with buffa, ..."). What the kernel links is in every solver action's key, so a
crate added to it, or upgraded, reruns every simulation: it uses std where a
crate would save a few lines, as for its session's directory. Within a crate
repository, each crate is built once per platform with the union of the features
that its users ask for. So a large dependency that one program alone uses, such
as the schematic host's `starlark` (`@starlark_crates`, lockfiles in
`//third_party/rust/starlark`) or the interactive viewers' `maud`, `serde`, and
`serde_json`, whose `serde_json` golden_update reads the build's events with too
(`@view_crates`, lockfiles in `//third_party/rust/view`), gets a repository of
its own, and its features change nothing that the solver kernel, the lowering or
Stick link; a crate in both repositories builds once for each. Its
`use_extension` is isolated, as a `crate.spec` that names no repository applies
to every repository of its usage; `@crates`'s own `use_extension` is isolated
too so that its default `crates` repository never collides with another module's
non-isolated `crates` repository (such as `protobuf@37.0`'s or a consuming
project's). *Rejected:* one shared repository (adding `starlark` to `@crates`
changed the features of libc, which the kernel links on ARM64 Macs through
`cpufeatures`, so that every simulation there would rerun, and rebuilt the
lowering and Stick's front end); one usage whose specs each name their
repository (a spec that forgot would enter both); a SHA-256 of Ledare's own (a
few dozen lines, checkable against the standard's vectors, but cryptographic
code to review and keep, and a portable one several times slower than the SHA
instructions); the crates' sources vendored into the repository
(`crates_vendor`: thousands of lines of others' code in review, for what a
checksum pins as well); OpenSSL or BoringSSL built by Bazel (a large C library
for one hash); rules_rust_prost's crate repository (it has no SHA-256).

**Ledare's Rust reads and writes protobuf with buffa, but the solver kernel and
the merge tool, which keep prost, and the cell model's library, which writes and
reads a cell's drawing on the wire itself.** `buffa` from crates.io, with
`buffa-descriptor` for reflection (`DescriptorPool`, `DynamicMessage`).
//tools/buffa's `buffa_rust_library` makes a crate of buffa's code for a
`proto_library`'s own files, which a binary of buffa's code generator
(`buffa-codegen`) writes from the descriptor sets that the `proto_library`
builds. The types of the files that it imports are the crates' of its `deps`,
other `buffa_rust_library` targets, by buffa's extern paths: by type, not by
package, as an importing file can share the imported one's package (pdk.proto
and units.proto are both `ledare`'s). The generator refuses an import that no
crate of `deps` holds, whose types buffa would name as if this crate held them.
A file may import descriptor.proto, as for custom options, but the generator
refuses code that names its types, which are buffa-descriptor's, so that no
crate depends on buffa-descriptor without needing it. It also refuses a nested
type that buffa would name otherwise in an importing crate: buffa renames a
message's module where a sub-package takes its name, and an importer, which maps
the message alone, can't follow the rename. buffa reads protobuf editions, which
the blocks' parameters and requirements use (blocks.md, "Block parameters and
requirements use protobuf editions, ..."), and the Stick front end reads them
dynamically, typed by their own descriptors (proposals/done/stick.md, "The
protobuf library"). Every Rust reader of the build's protobuf files differs from
protobuf in three things that no writer of protobuf writes, as the cell tree's
does (layout_library.md, step 2), for what only a corrupted file holds: it
refuses a field of a number that the schema knows in another wire type, which
protobuf keeps as unknown, and a varint of ten bytes whose last holds bits past
64, which protobuf drops, and it reads a tag of more than five bytes, which
protobuf refuses. And where it writes again a message that it read, it writes an
unknown field that the file held in more bytes than its value needs, a varint, a
length or a tag padded with bytes of no value, in the fewest bytes, where
protobuf keeps the bytes that it read, though neither protobuf's writers nor
buffa pad them. Two of its answers aren't what the descriptor declares: a
singular message field marked `LEGACY_REQUIRED` has `Explicit` presence, and an
unset scalar reads zero, not its `[default = ...]`. A reader that needs what is
declared reads the raw `FileDescriptorProto`, and tools/buffa/buffa_test.rs pins
both answers, so that an upgrade that changes either fails there. A crate's maps
are buffa's HashMaps, which encode their entries in a random order, but with
`ordered_maps`, BTreeMaps, which encode them in their keys' order: a crate of
messages that a program writes as an action's output has it, as the runner's do
(ledare/spec/runner), so that the output is the same bytes in every run, and the
action's readers are cached. The solver kernel and the merge tool keep
`@rrprd//:prost`, the version that rules_rust_prost generates code for: what the
kernel links and the bytes that the merge tool writes are in every solver
action's key (ledare/toolbox/ngspice/docs/decisions.md, "A solver action runs
the kernel alone, ..." and "Merging is a Rust program, ..."), so that no upgrade
of buffa reruns a simulation. The crate `cell_library` (layout_library.md, step
2\) writes the drawing of a cell's message, `Geometry`'s first fields, and reads
it back, by hand, as protobuf writes and reads proto3: the records after it are
cell.py's, protobuf's while Python draws, and the drawing program's, buffa's
(`cell_records`), as protobuf writes them deterministically; the program writes
a child's cells back as read, never decoded and written again, but for one where
the library's merge changes a shape's source (layout_library.md, step 2).
*Rejected:* prost for all of Ledare's Rust (prost-build, 0.13.1 in
rules_rust_prost and on its master, fails on edition 2023 with "unknown syntax:
editions", and prost-reflect, 0.16.5, panics while it builds that error); the
schemas moved to proto3, for prost (every block's parameters would change, with
what editions say of presence); Google's Rust protobuf (it documents no
reflection); buffa's protoc plugin run by the rule through protoc (its files are
one per proto and per package, which the rule would declare before it knows the
packages, where the generator writes one file); one crate for a `proto_library`
and every file that it imports (each importer would hold its own copy of
units.proto's types, which wouldn't be one another's); extern paths by package
(the importing file's own types of the same package would be named as the other
crate's); the kernel and the merge tool on buffa too (every simulation would
rerun, and again at each upgrade of buffa).

**Ledare's Rust decodes every protobuf input through
`//ledare:build_decode_rust`, which reads to protobuf's depth of 100 with no
bound of buffa's on a message's elements or unknown fields.**
`build_decode::decode` reads a message, and `build_decode::options()` gives the
options for the readers that go another way:
`DescriptorPool::decode_with_options`, and `DynamicMessage`'s
`decode_with_options` and `merge_with_options`. The rule has no classes of
input: the files that the build writes, the messages that a program holds in its
own memory and writes again, a PDK's descriptor, a block's descriptor set, an
embedded schema and a tool's config are all read the same way. The rule is the
programs': a test, and code that only tests compile (a testonly target, a test's
helper or program), reads its fixtures with buffa's defaults. *Why:* buffa's
limits protect a program from hostile input, and nothing that a Ledare build
reads is hostile to the code that the build runs already, which includes the
rules and code of the PDK's package and of every block. The inputs grow with the
design, and buffa's default limit on the memory of the elements that a message
makes, 32 MiB, some 200,000 shapes, refused a 12-bit capacitor array after the
build had run for minutes
(`lower: can't decode -: element memory limit exceeded`); the default of
1,000,000 unknown fields is as little use. buffa still bounds the input as a
whole and each length-delimited field in it to 2 GiB less a byte, as protobuf
does. A decoder takes the cell tree's depth (layout_library.md, step 2). The
exceptions: `ledare/pdk/estimates.rs`, `ledare/pdk/planned_estimates.rs`,
`ledare/pdk/answers.rs`, and the sign-off fills `fill_hot_carriers.rs`,
`fill_matching.rs`, `fill_poly_currents.rs` and `fill_resistor_currents.rs`
decode inputs (or a PDK estimate a second time) with
`options().with_unknown_field_limit(0)`, to refuse fields that their message
doesn't carry; `buffa::UnknownFields::decode_from_slice`, a reader of raw wire
fields that takes no options; the code generator in //tools/buffa, an Apache-2.0
package that may not depend on `//ledare`, which bounds its own descriptor sets;
the crate `quantity`, which depends on no other package of Ledare's (specs.md,
"Quantities' units are one library in Rust, ...") and reads only its registry,
embedded and of a fixed size, with buffa's defaults; and the prost users, the
solver kernel and the merge tool. The lint configuration enforces the rule: the
`rust_decode` aspect (ledare/lint/rust_decode.bzl) refuses, in each Rust library
and binary that isn't `testonly`, the crates of PyO3 extensions and of
`native_binary` included, which it reaches through the targets that wrap them, a
message type's own `decode_from_slice`, `DecodeOptions::new()` and
`DecodeOptions::default()`, and a `DescriptorPool` or `DynamicMessage` decoded
without options, in code and in a macro's tokens; a first pass of the rule
missed readers that no review saw until a block failed on them. It reads a
crate's files as rustc finds them from its root, by each out-of-line module
declared outside tests, and skips what `#[test]` or a `cfg` that holds only in
tests marks, as the PDK check does ("Ledare's non-test code names no PDK or PDK
package, ..."); a file's name says nothing: a judge's crate in `reading_tests/`
runs on users' blocks, and a first version that skipped files by name hid five
of its readers. The check reads each file as a syntax tree of rust-analyzer's
parser (`ra_ap_syntax`, in `@lint_crates`), not with a scanner of its own, which
had to tell comments, strings, raw strings, characters and lifetimes apart and
find an item's end by counting braces. *Rejected:* a raised finite limit, such
as 1 GiB, which moves the failure to a larger layout after an equally long
build; a check of a message's size up front, which refuses a layout that the
build can read; options written at each reader, where one that was missed fails
alone; and classing each input as the build's or from outside it, which a first
version did, with buffa's defaults kept on a PDK's descriptor: it capped round
trips of Python's objects that were uncapped before, and files that were
uncapped before, and each new reader needed a judgment of which it was.

**Ledare's Rust reaches Python through PyO3 extensions, which rules_rust_pyo3
builds optimized for the hermetic Python, with the stubs that its stubgen writes
from each extension for ty.** rules_rust_pyo3 is a module of its own, at the
version of rules_rust that MODULE.bazel pins, and brings its own pinned PyO3
(0.29, for the limited API of Python 3.11 and later), whose build reads the
hermetic Python through the toolchains that MODULE.bazel registers.
//tools/pyo3's `pyo3_module` makes a `py_library` of an extension: its
`#[pymodule]`, which converts Python's values and calls the crates that hold the
logic, each a `rust_library` with its `rust_test` beside the Python that it
replaces; the stubs that stubgen writes from the extension, which a build that
isn't optimized links into its own output root, where ty reads a generated
module (a second copy there would conflict with stubgen's in an optimized build,
which `//tools/pyo3:opt_stubs_test` analyses); and the extension's own Rust in
`--config=lint`'s rustfmt, as in its Clippy. rules_rust_pyo3 builds that Rust as
a crate of its own, `<name>_pyo3_shared`, tagged `manual`, which lint's aspects
reach through other targets: Clippy through the extension, `<name>_pyo3`, which
forwards the crate's output group, and rustfmt through a target of
`pyo3_module`'s that names the crate, as rules_rust_pyo3 forwards rustfmt's
group misspelt. //ledare/layout's `rust_sources` gives every Rust source of the
repository's own that a crate builds from, its dependencies' whatever their
package, so that mirrored_test reads all that each extension that lists copies
links (layout_library.md, "A value type's data may be in both languages, ...").
Each extension has a Python test in its package, which imports it as its callers
would. Built optimized, in a configuration of its own unless the build is
optimized itself, an extension adds `<module>.so` and its stub to a program's
runfiles, and nothing else. Each piece brought its crate when it moved, and its
Python calls it (layout_library.md, "A ported piece's Python holds its Rust
value and keeps its API, ..."); rows.md's "The rows' placement is a package of
its own, ..." lists the crates and what each extension links. The extensions are
kept apart as Bazel targets, so that each program loads only those that it
imports (proposals/done/rows_in_rust.md, "The extension";
proposals/done/units.md, "The library"; proposals/done/measurements.md, step 3;
proposals/done/measurement_api.md, step 7), as these examples show:
`ledare.layout._core` (//ledare/layout:core_extension), which the lowering's
records and conversions (`routing/lowering:lowering`) may import — the extension
links the Rust crates behind its Python bindings, including the layout model,
devices, statements, finishing checks, placed rows, intervening rows, taps,
subcell flattening and PDK figures, while the Rust programs use the crates they
need (proposals/done/lowering_in_rust.md, "Helpers outside the package"); and
`ledare.layout.rows._placement` (//ledare/layout/rows:placement_extension), the
placement's stages and its entry, `place`, which they may not: they depend on no
module of the rows but rows:placed; and `ledare.quantity._quantity`
(//ledare/quantity:quantity_extension), quantities' units, which only
ledare/quantity/quantity.py imports, an extension of its own so that specs,
which read units, don't import the layout's `_core` (specs.md, "Quantities'
units are one library in Rust, ..."); `ledare.spec._expectations`
(//ledare/spec:expectations_extension), the expectation core's statistics, which
spec.py imports, an extension of its own, as the checks' statistics are neither
the layout's nor units', so that checks don't import the layout's `_core`, and
which links its own copy of the crate `quantity`, whose units a statistic's
samples convert in, as `_core` does, and of the layout's crates `python_format`,
Python's formats, and `ledare_literals`, Ledare's literals, alone, which the
layout's crates and the spec framework's read; `ledare.pdk._estimates`
(//ledare/pdk:estimates_extension), what a block takes of Ledare's estimates,
how a Monte Carlo sample's netlist deals them and the words in which a passive
unit's spread rests on one, the crate `estimates`, their one implementation,
which the spec checks' words share and sign-off's Rust planner is to link
directly, so that a spec check's pool and the symmetry calibration can't take a
block's choices differently, an extension of its own, private to its package,
which only ledare/pdk/estimates.py imports, so that its importers, the spec
checks' block under test and the sweep among them, load no other's, and which
links the part of an estimate that programs read alone
(proposals/done/measurement_api.md, "Passive units' estimates");
`ledare.spec._reports` (//ledare/spec:reports_extension), the expectation core's
part of a report, its summaries and its text, which reports.py imports, an
extension of its own so that what carries spec.py carries none of
spec_report.proto's messages, which it links with pdk.proto's and
lvs_report.proto's, and their descriptors, of which buffa-descriptor's
reflection writes the text, with its own copies of `python_format` and
`ledare_literals` (a test's own, `ledare.spec._text_format_testing`, writes the
text of any descriptors' message); `ledare.spec._reading`
(//ledare/spec:reading_extension), the merge of a check's shards and the words
in which the spec test and the tables describe a report, which reading.py
imports, with its own copies of `quantity` and `python_format`, so that the
runner, which writes reports, carries nothing of how they are read (specs.md,
"The expectation core is the crate `expectations`, ...");
`ledare.signoff._flat_devices` (//ledare/signoff:flat_devices_extension), each
device of a block at every level by its flat name, the crate `signoff_devices`'
walk, which the readings' programs walk a block by and flat_devices.py wraps for
the sign-off checks' fixtures and tests, an extension of its own, private to its
package, so that they load no check's program's crates; `ledare.spec._readback`
(//ledare/spec:readback_extension), the check of what ngspice read back of
Ledare's estimate of each finger's stress, the runner's crate's `readback`, by
which a pool's rounds and the sign-off checks' prepared sessions hold a session,
and which preparation.py wraps for the sessions simulated in process, an
extension of its own, private to its package, not the sweep's `_runner`, so that
the loop of a pool's stages and a test's calls load none of the runner's other
steps, and which links the runner's crate whole, as `_runner` does, the check
being a module of it, so that the runner's tools stay as they are; and
`ledare.toolbox.ngspice.compile._subcircuits`
(//ledare/toolbox/ngspice/compile:subcircuits_extension), a layout's reference
netlist by the deck compiler's writer of SPICE, which subcircuits.py wraps for
ledare/layout/dummies.py, an extension of its own, not the measurement
framework's `_compile`, which brings the measurement protocol with it, so that a
layout's LVS in process carries nothing of the measurements (layout_library.md,
"A layout's reference netlist, ..."). The second links its own copy of the
first's crates that it reads, as `_core` does of the crate `quantity`, by which
`tech` reads the PDK's electromigration figures ("A current limit's figures are
of the dimension of its layer's kind, ..."), and no Rust value crosses between
any two. *Rejected:* nanobind (the code behind it is Rust, as the Stick front
end is, which reads the rows' crates too); PyO3 from crate_universe (its build
scripts would need the annotations that the module's own crates carry); stubs
written by hand, with a test that holds them to the extension (stubgen's are
what the extension defines, its doc comments among them); an unoptimized
extension in a fastbuild build (the rules and the spacing are called often and
in small pieces); one extension (the lowering's records would carry the
placement, a spec the layout's core, block code the report's messages, and the
runner how reports are read); the read-back's check moved into a crate of its
own, which `_readback`, the runner and the sign-off readers would each link
(moving it would change the runner's and the sign-off readers' binaries, and
rerun every pool's planning and reading actions); the expectation core in
`_quantity` (the quantities' package depends on no other of Ledare's, as
measurement.proto's messages would make it); a wheel built outside Bazel, by
maturin.

**ngspice built from source by Bazel.** Hermetic, relocatable, and usable with
remote execution. Includes KLU and OSDI.

**The PDKs' model text is read by ngspice's own reader, a program that the
ngspice build makes from the same source, which Ledare's framework tools run.**
The card reader (`@ngspice//:cards`, third_party/ngspice/README.md) runs
ngspice's reading of a deck, before its rewrites, and gives each card with its
files' lines; the copies of the models and the model bins' extraction run it as
a subprocess, as they would Magic or ngspice, and block code never does. It
includes ngspice's `inpcom.c` and reads its cards, both internal, so a release
of ngspice rebuilds it and runs its tests; its patch is compiled into it alone,
and the simulator's binaries are the same with it and without it, so that it
reruns no simulation. Why Ledare reads the text so, and what it refuses:
[ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md#netlists),
"Ledare reads the PDKs' model text with ngspice's own reader, ...". *Rejected:*
a Python port of ngspice's reading rules; a second ngspice repository for the
patch, which would compile ngspice twice.

**netgen LVS is built from pinned source by native Bazel C rules, with Tcl and
without Tk or X11.** `//tools/netgen` pins an upstream tagged revision and its
archive's SHA-256; its README records the version and commit. The build
migration and source upgrade are separate commits, so that review isolates
toolchain changes from LVS behavior changes. Its `netgenexec` uses only
`Tcl_Init` and `Tcl_Main`, and its extension only Tcl, as upstream's Tcl-only
configuration does. The interpreter links the existing pinned `@tcl`, the
extension its stub library. The C source lists follow upstream's makefiles; no
source reads configure's platform-probe results, so a generated header supplies
only the build choices, with the source commit as the build date. The launcher
resolves its startup script, extension and Tcl library through runfiles, sets
`CAD_ROOT` and `TCL_LIBRARY`, and passes the script explicitly for batch
commands. Upstream resolves the extension through `CAD_ROOT`; only its
template's install-time tokens are substituted, preserving its path selection
and commands. Compiled install paths name nothing that can exist.
`//tools/netgen:netgen_lvs_test` checks matching and mismatching circuits after
copying the runtime elsewhere, including paths with spaces. See
`tools/netgen/README.md`. *Rejected:* platform-specific binary packages
(unavailable on some hosts, with a separate Tcl runtime and compiler libraries);
upstream configure/make (host tools and unnecessary configure probes); combining
the build migration with the source upgrade (obscures the cause of any LVS
behavior change); a wall-clock build date (different output bytes for the same
inputs).

**Magic built from source, without Tk.** Magic's releases change extraction
results, and building it lets Ledare pin and patch the engine. Ledare only runs
Magic in batch mode (`-dnull`), so it is built as
`configure --without-tk --without-x` builds it: Tcl only, no X11 libraries, and
`magicdnull` as the interpreter. Tcl is built from source too
(`//third_party/tcl`): the Bazel Central Registry has none, and Magic needs its
headers and stub library. As for ngspice, configure's checks run against Bazel's
toolchain (`rules_cc_autoconf`). Moving to 8.3.685 left DRC results, LVS
netlists and resistor networks unchanged for every block on both PDKs, and took
20 to 47 % off coupling capacitances: the inverter's post-layout delay fell by 4
to 5 %, and the StrongARM's decision time on GF180MCU from 1.04 to 0.93 ns.
Upstream later retracted its sidewall normalization analysis: 8.3.703 removes an
extra halving for micron-unit tech files. Those measured improvements do not
establish physical calibration; the
[8.3.703 qualification](../../../third_party/magic/upgrade-8.3.703.md) separates
engine/tech-file characterization from electrical qualification. *Rejected:*
waiting for packaged releases (a dependency on someone else for every release,
and no way to patch); linking against a binary Tcl runtime without headers or
stubs; building Tk and X11 (a GUI Ledare doesn't use).

**KLayout built from source by Bazel, without Qt, in opt mode.** For PDK DRC
decks written for KLayout (GF180MCU's signoff deck). The decks are Ruby, so the
build embeds a prebuilt relocatable Ruby (bazel-contrib/portable-ruby, as
rules_ruby uses) and runs decks with `strmrun`. Without Qt there is no
`RBA::Application`, which GF180MCU's deck asks for KLayout's version; a patch to
the PDK skips that check. The launcher transitions `strmrun` and its
dependencies to Bazel's `opt` mode, so that the toolchain optimizes the whole
DRC engine even in a `fastbuild` or `dbg` build. See
`third_party/klayout/README.md`. The portable Ruby archive, its headers and its
standard library are selected for the target platform together, for Linux x86-64
and macOS on ARM64 and x86-64. The launcher discovers the architecture directory
from the selected archive's `rbconfig.rb`; native extensions resolve Ruby's
exported API against `strmrun` on both systems. Selecting by the host would mix
architectures when cross-compiling, and a fixed architecture path would miss the
Mac releases' native extensions. *Rejected:* hardcoded `-O2` on KLayout's own
sources (leaves expat and zlib unoptimized in `fastbuild`); `-c opt` for the
whole repository (rebuilds unrelated tools); the `klayout` pip package (built
without Ruby, so it cannot run the decks); third-party binary packages (the
available releases were before the 0.30.9 that the GF180MCU deck wants for
parallel runs); klayout.org's `.deb` and `.rpm` packages (need the host's Qt 5,
Ruby and Python libraries); Nix or container images (need Nix or a container
runtime on the host); building Ruby from source (its build bootstraps itself
through a `miniruby`, which is a large Bazel port for no gain over a pinned
prebuilt release).

**Tools get the runfiles environment, from the crate `eda` for Ledare's programs
and from magic_testing.py for the tests that run Magic themselves.** The
wrappers of Magic, netgen and KLayout find their files in the runfiles. Tests
set `RUNFILES_DIR`, but binaries run with `bazel run` (such as sweeps) don't
pass it to their subprocesses, so the runners add the runfiles variables to the
tools' environment. A program runs a tool through the crate `eda`
(ledare/layout/eda.rs), which adds them as eda.py's runners did until step 11d
(magic_testing.py's do still), of the runfiles that a Python program has: found
as rules_python's launcher finds them (the caller's `RUNFILES_DIR` where it
holds the program, else its own tree) and read as its runfiles library reads
them (a manifest where the caller names one, else the tree, each file under it,
not where its link leads), the PDK's root among them; with `PDK_ROOT` and UTC
(below). It reads a tool's output as `subprocess.run(text=True)` did, and gives
what that raised in Python's class and words. The fill, LVS and the extraction
run their tools through it (proposals/done/layout_in_rust.md, steps 10 and 11).
What Python's launcher and interpreter add to every program's environment
(`PYTHONSAFEPATH`, a coerced `LC_CTYPE`, bash's own) isn't the runners', and no
tool's output depends on it. *Rejected:* the runners in the fill's crate (the
extraction would carry the fill, or a copy of the runners); rules_rust's
runfiles discovery, which reads a tree's MANIFEST and so gives the files where
their links lead.

**A runfiles path starts with the repository that owns its file.** A rule passes
the path with `$(rlocationpath)` or, where it already has a `File`, with
`rlocationpath` in `ledare/runfiles.bzl`. Code that selects a Ledare file by
name uses Ledare's canonical repository name from Bazel. Python gets that name
in a generated module, so it can form paths even before a program has opened its
runfiles. `_main` names the root repository, which can belong to another
project. A fixed `_main/` prefix was rejected for repository-owned files because
it can look up the caller's file in place of Ledare's.

**Bazel builds no runfiles trees (`--nobuild_runfile_links`), and a binary run
from bazel-bin needs `--build_runfile_links`.** A sandboxed action or test links
its runfiles from the manifest, so the trees on disk served only binaries run
from bazel-bin, at the cost of their actions and of millions of inodes per
output base (the merge request that made the change measured both). `bazel run`,
and the actions and tests that run outside the sandbox, still get theirs; the
script launcher (below) finds nothing without one. A tool that runs binaries
from bazel-bin builds them with `--build_runfile_links`
(ledare/tables/render.py), which, as an option of the configuration, discards
the Bazel server's analysis cache. *Rejected:* the trees for every binary;
running each binary with `bazel run`, which analyses once per binary.

**A Python program carries the hermetic runtime's standard library and each
third-party distribution's packages as directories, precompiled and read-only,
and starts from rules_python's script launcher.**
third_party/python/rules_python_precompiled_directories.patch makes each entry
of the runtime's `include`, `lib` and `share`, and each of a distribution's
packages (`site-packages/*`), one input, a file or a directory, which a sandbox
links once rather than file by file. Bazel tracks what a source directory holds,
so an edit inside one reruns what carries it. A sandboxed process can't keep
what it compiles, so each compiled every module it imported; the repository
rules compile the standard library and the distributions when they fetch them,
with unchecked hashes, the sources' directory written relative and a fixed hash
seed, so that the bytes are the same in every output base, whose disk cache the
worktrees share, and leave a file that doesn't compile as it is. They make them
read-only, so that a process outside the sandbox, as `bazel run` starts, can't
write its own into a directory that every program's key holds. The launcher is a
shell script, where rules_python's default runs a stub with the host's `python3`
to find the hermetic one. A distribution's library has no `srcs`, so the ty
aspect takes its packages from its `data` (third_party/python/typecheck.bzl),
and `no_dependency_test` counts them as its own files. The merge request that
made the change measured the runfiles and the start-up times. *Rejected:*
rules_python's `precompile` for the repository's own sources (a compile action
and a runfiles entry for each source, and a `.pyc` without its source would cost
tracebacks their lines, for the smaller part of what a process compiles);
trimming the runtime's files (as directories, what they hold no longer sets how
many entries a sandbox links); the runtime as a tree artifact (the linux-sandbox
stages a tree artifact file by file).

**Tools run in UTC.** Magic reads a GDS cell's date in the local time zone (with
`mktime`) and writes it into the cell's `.ext` file, and Bazel doesn't pass `TZ`
to actions and tests, so the date came from the machine's `/etc/localtime`.
Netlists have no date, but LVS tests keep their `.ext` files in their outputs,
which would then differ between machines in different time zones. The crate
`eda`, and magic_testing.py for the tests, set `TZ=UTC` for Magic, netgen and
KLayout, as they set the runfiles variables; the extraction test runs in three
time zones. *Rejected:* `--action_env=TZ=UTC` and `--test_env=TZ=UTC` in
`.bazelrc` (every action's cache key changes, and `bazel run` binaries such as
sweeps don't get it); Magic's `gds datestamp` (it replaces the GDS's dates
rather than reading them the same everywhere, and covers only Magic); patching
Magic to read dates as UTC (`timegm`; a patch for what an environment variable
does).

**Platform-specific dependencies are pinned for Linux x86-64 and macOS on ARM64
and x86-64; native builds must pass before another host is supported.** Python
wheels, including ty's executable, use one universal requirements lock, Rust
crates their shared lockfiles, and portable Ruby archives the same release, so
that their versions stay the same across hosts. Native tool builds and their
integration tests must also work before the whole repository supports another
host platform.

**Tests that require creating non-UTF-8 filesystem names are disabled on
macOS.** Its filesystems reject those names. Disable the smallest independently
runnable case, guarding a filesystem-only block where possible; a recorded test
method's numbered run inventory is kept whole. Invalid UTF-8 file contents and
separate argument-parsing tests still run on every supported host. Disabling
whole targets would hide unrelated coverage, and treating a failed fixture
creation as a pass on Linux would hide a regression.

**Throwaway code can skip type checking.** Scratch code is for exploring and is
thrown away; type errors in it only slow that down. Targets tagged
`no-typecheck` skip ty on their own sources (their dependencies are still
checked), and `manual` keeps them out of `//...`; see AGENTS.md. A target with a
deliberate type error checks that the tag works.

## Deferred

- **Low-threshold devices.** The PDKs' descriptors have core and thick-oxide
  devices only. Rows draw core ones, and gf180mcuD's thick-oxide ones under
  Dualgate, in frames of their own or in runs of rows within a frame. SKY130's
  core PMOS threshold, 1.04 V at fs and -40 °C, keeps the outputs of the
  preamplifier's diode-connected loads below the StrongARM's input range there,
  whatever their size, so the preamplifier has no SKY130 parameters. Its
  low-threshold PMOS waits on two things: sky130A's descriptor data (a device
  class, an `lvtn` marker without `own_wells`, which shares core's wells, and
  its entry) and a reader for lvtn.10, a rule between a band and the n-well that
  holds it, which the marker format doesn't describe ("A MOSFET marker gives a
  space outside it to n-wells only where ...", above).
