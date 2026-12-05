<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-FileCopyrightText: 2020 SkyWater PDK Authors
SPDX-License-Identifier: Apache-2.0

Quotes the SKY130 periphery flag key from
google/skywater-pdk@7198cf647113f56041e02abf3eb623692820c5e1.
-->

# Package decisions

For a package change, start with package independence. Scan the bold decision
titles below and read entries that govern the runner, deck, reports or
configuration being changed.

<a id="package-independence"></a>

**The package names no user and depends on no circuit or framework package, and
its runner names no PDK.**

Its code, data and documents describe the PDKs, tools and checks. Its targets
are public, and its independence test reads the source files exported by each
BUILD file's filegroup. The runner (`//third_party/drc:check`, `:resources`,
`:runner`, `defs.bzl`) carries only the pinned tools and takes every deck
configuration, output classification table, own deck and PDK file set as inputs
(`drc_config` in each PDK's subpackage, passed to `drc_check` or to `:check`).
Per-PDK tests live in each PDK's subpackage, and cross-PDK tests (coverage
across ledgers, `upstream_bugs_test`, configuration tests) live in
`third_party/drc/tests`. This keeps the package usable by any caller and lets
another PDK reuse the runner without editing it. Naming one caller, putting the
package inside a caller, or baking PDKs into the runner would make those
boundaries conventions instead of properties of the package.

**The package adds no patch and runs decks and tools as pinned, but for a patch
that fixes a reproduced bug in an LVS deck's comparison, or in a DRC deck's
check whose right answer the PDK's own sources establish.**

It records findings in `upstream_bugs.txtpb`, with the rule's text, the problem,
its location, confidence, pinned files and hashes, status and an optional
reproducer. An existing workaround is recorded too, so findings stay available
for an upstream report.

Two kinds of bug may be patched, each once a fixture has reproduced it: a bug in
how a PDK's LVS deck compares the netlists, and a bug in how a pinned DRC deck
checks a rule whose right answer the PDK's own sources establish, its manual's
text or its own LVS derivations. A patch may fix either where:

- the finding records the patch as its `workaround`;
- a fixture shows the patched deck right where the pinned one is wrong: a false
  report gone and a missed one caught, as the bug has them, or the correct
  netlist matched;
- the patch is minimal, one finding's change, and is dropped when upstream fixes
  the bug.

Such a patch doubles as the fix to propose when the finding is reported. A deck
that compares or checks wrongly, where both its wrong answer and the right one
are known, gives every caller a wrong answer, and a ledger that records the rule
as checked a false tally. The package's own deck can add a violation that a deck
misses but can't retract one that it reports falsely, and a workaround in one
caller's netlists or tests would leave the bug for every other caller. An LVS
patch changes how the deck compares, not what it extracts.

Running the decks unpatched, their bugs recorded alone, would spare the patches'
cost, which is real: each must apply to every PDK update until upstream takes
it, a patch of a file that another patches applies only after it, and the file's
recorded hash changes with each. It would keep a known wrong answer for that
saving. The other recorded findings stay findings, the own deck filling the
cases they miss, until each is patched in its turn.

The repository's patches remain part of those pins:

- `third_party/pdk/gf180mcu_klayout_drc.patch` guards the version query without
  Qt and changes no rule.
- `third_party/pdk/gf180mcu_klayout_lvs.patch` takes the LVS deck's logged
  memory figure from KLayout, not from the host's `pmap`, and changes only a log
  line.
- `third_party/pdk/gf180mcu_klayout_lvs_resistor_m.patch` makes the GF180MCU LVS
  deck's schematic reader take a resistor's M as that many devices
  (`gf180-lvs-resistor-m`).
- `third_party/pdk/sky130_klayout_lvs_top_pins.patch` makes the SKY130 LVS deck
  compare the top cell's pins (`sky130-lvs-top-pins`).
- `third_party/pdk/gf180mcu_klayout_antenna_equality.patch`,
  `gf180mcu_klayout_antenna_well_credit.patch`,
  `gf180mcu_klayout_antenna_mimb_stack.patch` and
  `gf180mcu_klayout_antenna_mimb_plate_short.patch`, applied in that order, make
  the GF180MCU antenna deck pass a ratio at its limit, credit the COMP on a node
  rather than an Nwell's area, join FuseTop to Via3 on four metals alone, and
  split Via4 by FuseTop on five (`gf180-antenna-equality`, `-well-credit`,
  `-mimb-stack` and `-mimb-plate-short`).
- `third_party/pdk/gf180mcu_klayout_de3_equality.patch` lets an NDMY of exactly
  DE.3's 15000 um2 maximum pass (`gf180-de3-equality`).
- `third_party/magic/mask_hints_of_the_top_cell.patch` preserves a top cell's
  mask hints when copying its paint for hierarchical checks.
- `third_party/pdk/gf180mcu_magic_blockage_import.patch` and
  `third_party/pdk/sky130_magic_waffle_drop_import.patch` make the Magic tech
  files read GF180MCU's `Metal1_BLK` to `Metal5_BLK` and SkyWater's waffle drops
  onto the fill-block plane rather than as obstructions of the planes that
  devices and wires are on (`gf180-magic-blockage-import`,
  `sky130-magic-waffle-drop-import`); they change no rule's check.

Calling these inputs unpatched would hide behavior needed to reproduce a check.
A deck file's recorded hash is of the file as pinned, with the repository's
patch applied where there is one.

**The runner carries, of each PDK's files, only those its decks read.**

`:resources` carries only the pinned tools (Magic and KLayout). Each PDK's
subpackage defines a `drc_config` target (`//third_party/drc/<pdk>:drc_config`)
that bundles its compiled deck configuration (`decks.binpb`), output
classification table (`output_kinds.binpb`), own decks, PDK root marker, and
only the PDK files its configured decks read—each PDK's KLayout DRC decks
(neither sky130A nor gf180mcuD configures Magic DRC anymore, so neither carries
Magic's setup). Callers hand those inputs to the runner through `drc_check`'s
`config` attribute or `:check`'s `--config`, `--output-kinds`, `--pdk-root` and
`--package-root` arguments. Tests that run decks over a PDK's device libraries
add their GDS through that PDK's `:device_libraries`. Every DRC action and test
links its runfiles, and a PDK's tree is thousands of files that no deck opens. A
deck that reads another of a PDK's files adds that file's filegroup
(third_party/pdk/ciel.bzl) to its `drc_config`. The whole tree would cost each
action that linking; a host PDK path would leave the files unpinned; baking all
PDKs into `:resources` would force every PDK's files onto callers of another.

**Deck configurations and the data read by tests that run decks reach them as
compiled binary protos.**

The shared `binary_proto` rule in `tools/proto` writes deterministic bytes, so
editing a textproto's comments reruns its compile alone. The runner carries
`decks.binpb`, and the library scans, retirement test and rule-inventory tests
read compiled findings, retirement records, ledgers, unread lists and upstream
findings. The text deck configurations are private to their packages.
Source-reading tests and refresh tools may still read text; refresh tools retain
the required proto headers. Parsing these text files directly would rerun
expensive physical-library scans and deck fixtures on documentation edits.
Compiling the entire ledger for the runner would lose its finer boundary: it
still reads only the output classification table described below.

**The package's own decks use KLayout's DRC language.**

The PDKs use that language, and its regions, edges, nets and devices provide the
operations the rules need directly on GDS. Python over gdstk would require
geometric operations of our own; a caller's layout objects would couple the
check to that caller and exclude other GDS.

**A rule's figures are the PDK's, or explicitly say whose they are.**

A figure from the PDK cites its rule. A figure chosen where the PDK publishes
none states that fact and its basis in the output description and, later, the
ledger. Presenting a chosen figure as the PDK's would give a reader false
evidence; silently dropping the check would hide what is not checked.

**Each rule relied on is tested with a fixture that breaks it and one that meets
it.**

Tests draw their GDS with gdstk. Cases are chosen per rule: boundaries,
orientations, corners, topology, hierarchy and applicability where its coding
can fail. There is no fixed fixture count. For an own-deck rule, its failing
fixture must be reported under that rule's ID by that deck and missed by the
PDK's decks; its passing fixture must pass every deck. Rules checked by a PDK's
deck have the same pairs. A family fixture alone does not establish that each
rule works, and trusting a declared rule alone can miss a check that can never
fire.

**The isolated KLayout test batcher shares startup alone: each deck runs in a
child forked before any deck has run.**

[The batcher](../isolated_klayout.py) keeps each fixture's original GDS, top,
names, deck variables and resource context, with a new DRC engine and separate
working directory and report per job. Children run serially under the test's
one-CPU budget; each must exit successfully, finish its protocol and produce a
valid report. The initialized parent runs no deck, so Ruby globals and class
definitions cannot leak either. Sharing one engine would require resetting its
deep store, connections and selections as well as Ruby state. A geometric canvas
would change name-based exclusions and global hulls or area, and could connect
independent active fixtures. Sharing startup by forking preserves those
boundaries without changing the decks or weakening the fixtures' assertions.

Physical-library scans use an explicit one-use immutable input, inspect its
complete actual top inventory before sharding, and select only those tops. Its
DBU and top metadata are read once for that run. This avoids a per-job GDS read
without retaining native layouts or caching metadata by a mutable path across
runs. Synthetic callers keep the single-top guard. Both complete library decks
also retain equivalence regressions against ordinary independent executable
starts, so sharing startup does not remove that runner's real-library coverage.

**The check reads its cell from the GDS where its caller names none: the GDS's
one top cell, or a refusal of none or several.**

`//third_party/drc:check`'s `--top` and its build rule's `top` are optional.
Without them, the program lists the GDS's top cells, as KLayout reads them, and
checks the one, refusing with status 2 a GDS of no top cell or of several before
any deck runs, as the decks check a GDS of one top cell whichever the caller
names (`runner.check`). A top that the caller names passes as given, `""` too,
which the program refuses: the rule's `top` is None by default, so that an empty
name isn't taken as none. A GDS made by a build action, as a layout's, has a top
that the action names, which a rule's attributes can't hold, as they are fixed
before any action runs. A required `top` would make such a caller run the decks
through code of its own, which duplicates the program, or write the name to a
file that a wrapper reads, which adds glue for nothing. Choosing a top among
several, the first or the largest, would check a GDS that the decks refuse.

**A check fails if its output cannot be accounted for completely.**

A failed tool, an incomplete protocol or report, and a description not in the
active rule list fail the check. A run also verifies the loaded Magic technology
against the file whose declarations it reads. Treating unknown descriptions or
missing completion as passing would hide a tool or PDK change. Tool chatter is
kept in logs; all structured results must be read, with every native marker
value preserved.

**KLayout places retain marker strings and parsed bounds in nm.**

The deck's strings preserve polygons, edge pairs and other marker data without
losing precision. Where a geometric marker parses, its bounds are added in
integer nanometers: each coordinate snapped to the layout's database unit, which
the runner reads from the GDS that the deck checks, as every coordinate of a
marker is a multiple of it, then rounded outward. A parsed double carries noise,
-0.82 um read back as -0.8200000000000001, which rounded outward from itself was
-821 nm, a nanometre off the cut that the marker names, so that a reader
matching markers to shapes missed them. All parsed report coordinates therefore
use nm. Replacing a marker by its box would lose its shape; using native um for
parsed KLayout coordinates would mix units with Magic's rectangles; rounding to
the nearest nm would lose a marker's fraction of a nm, which rounding outward
keeps inside its bounds; snapping to a fixed picometre would round inward a real
coordinate of a finer unit within half a picometre of a nanometre, which the
report can't tell from noise without the unit.

**A KLayout place names the GDS cell of its marker's frame and, where a deep run
reported the marker in a variant of the cell, the variant as KLayout names it,
with the one placement that KLayout's report lists.**

In deep mode, after an operation that splits cells (an edge filter by angle,
anisotropic sizing, `snap`), KLayout can report a marker in a variant of a cell,
which an item names by the cell and the variant, "CHILD:r90", "CHILD:m45", or a
number of its own, "CHILD:1", for entries of one cell written with none. Its
report lists each such cell (`<cells>`) with the GDS cell's name, the variant's
text and at most one placement in the top cell, and the marker's coordinates are
in the cell's frame. Both configured PDK decks do so on a layout that places a
cell at two orientations: `gf180mcu.drc` filters edges by angle early, and
`sky130A_mr.drc` snaps wide metal. The reader looks each item's `<cell>` up
among the listed cells by the name that KLayout builds from each entry's
`<name>` and `<variant>`, so that `Place.cell` is always a GDS cell, `variant`
is the variant's text as written, "" where there is none, and `first_placement`
is the listed placement, its angle, mirror and magnification read by KLayout's
own parser and its displacement taken from the text to the nearest nanometre,
not snapped to the database unit (a cell inside a magnified one is placed off
that grid in the top); it refuses an item whose cell isn't listed, a cell listed
twice, more than one placement or one in a cell other than the top, and a
transformation with anything after it (KLayout's parser reads the first and
leaves the rest), as output it can't account for. The report says what KLayout's
says and no more: a variant's other placements aren't in it, so a reader can't
place such a marker at every placement where it applies; what it can do is show
the marker at the listed placement and say that it is one placement of a variant
that may be placed elsewhere too. The fields carry all that KLayout's report
says of a variant, as adding one later would rerun every caller's every check
again. A deep run counts a violation once per item, so once per variant, not per
placement, and a marker that the parent's shapes cause near a child may be
written in the top and in the child's variant both, as `gf180mcu.drc`'s M1.2a in
the runner's test, or in the variant alone, as `sky130A_mr.drc`'s m2.2 there.
*Rejected:* the qualified name as the cell (it names no GDS cell, so a reader
framed boxes in nothing); splitting the name at its colon (a GDS cell's own name
may hold one, as a cell imported from another file keeps its name); framing the
marker in the base cell without its variant (a reader would show it at
placements of other variants, where nothing is wrong); rebuilding the variants'
placements from the GDS (a guess at how KLayout formed them, which depends on
each deck's operations); running the decks flat by their own switches
(gf180mcuD's antenna rules need hierarchical layers, and `sky130A_mr.drc` sets
deep mode itself); overriding KLayout's report writer to list every placement (a
patch of the tool or the decks that no reproduced bug calls for, against the
patch decision above); an option to check a flattened copy of the top cell, so
that every marker is in the top at each placement where it applies (the owner's
decision of 2026-11-28: "Hierarchical DRC is really not a bad thing, it can
avoid a lot of work"; flattening checks a cell once per placement and reports
its markers per placement, which gives up the work that the hierarchy saves at
scale, changes what a violation counts, and defeats a deck's selection of cells
by name: `sky130A_mr.drc` leaves the cells that it names out of its m1 enclosure
of mcon (`791_m1.4`) and holds them to `m1.4a`'s smaller figure, a selection
that finds nothing below a flat top: in a probe by this change's first review,
not repeated since, a fuse cell with no such finding deep had four flattened).

**A KLayout report's tags, and each item's tagged values, are in their names'
order.**

A deck that puts properties on its markers, as GF180MCU's antenna deck puts
`GATE_AREA`, `DIODES_AREA`, `ANT_PERIMETER` and `RATIO`, has KLayout write them
in the order of its ids of their names, which a run numbers as it first meets
them: three runs of the deck on one GDS wrote two orders, in the native report
and in the package's, which reads each value as a place. So the runner writes
the report's tags' elements in their names' order, and each item's values'
elements with its untagged ones first, a marker's geometry, as KLayout wrote
them, then its tagged ones in their tags' order, in the rewrite that makes its
paths portable. Names are compared as XML and KLayout's quoting decode them, so
that a tag and its values sort alike; each element keeps its bytes, a value that
spans lines with it; and every other byte stays as KLayout wrote it, as does a
list that isn't whole elements as KLayout indents them, so that a report of no
tags is the same bytes. A re-executed deck then writes the same bytes, as a
build action must for its readers' caching, wherever its lists are whole
elements. The report is read as KLayout wrote it before it is sorted, so that of
several bad markers the one refused is KLayout's first. Sorting in a caller
would leave the package's own report and native files differing run to run;
sorting every value would reorder a marker's geometry, which KLayout's order
means.

A KLayout waiver database made against a native report from before this order
may need making again, as KLayout's `ReportDatabase.apply` matches a waiver by
its item's sequence of values. Nothing in the repository applies one, its users
listing their exceptions their own way, and GF180MCU's antenna deck's order of
values was already unstable across runs; a path that kept the old order for
waivers was rejected, as no user of the package needs one.

**Magic's rule list is read from its active technology declarations.**

Magic prints violated rules alone. Reading the loaded technology's declarations
also records passing rules, under the same descriptions, with its style and
variants respected. Real-tool fixtures check message expansions. A separate
hand-maintained list could drift from the deck; listing only violations would
leave passing rules unknown. A declaration is no proof that its implementation
works; each rule needs its fixtures.

**The ledger classifies each reported output as a rule or guideline.**

The runner joins each output name and deck ID to the ledger's output mapping,
read from the table compiled from the ledger (next entry), and copies its kind,
purposes, title and guideline ID into the report. A rule that is not mapped
remains a rule. If one output serves both a mandatory rule and a guideline, the
mandatory kind takes precedence; the shared `PL.6` output is such a case. This
makes a report sufficient to present guideline findings separately. It also
makes the classification an input of every check, which reruns when an output's
classification changes (next entry). Leaving the classification out of the
runner would force every report consumer to do a second join with the ledger,
and could silently mix soft findings into mandatory rule findings. The report
and CLI count mandatory rule violations and guideline findings separately, so a
guideline marker cannot inflate a rule total.

**The runner reads each output's classification from a table that the build
compiles from the ledger, never the ledger itself.**

`:output_kinds` (output_kinds.py) compiles each PDK's `rules.txtpb` to
`<pdk>/output_kinds.binpb`: for each output that an entry maps, its deck ID and
name, kind, purposes, title and guideline ID, which is all that the runner
copies. The rows are sorted and written deterministically, and `:resources`
carries the tables and no ledger. A run therefore parses no text, where parsing
a ledger of 2 MB took 0.3 s of every check. An edit of the ledger that changes
none of those fields, such as a description, a citation, a case or a need,
writes the same bytes and reruns no check. A ledger that doesn't parse fails its
compile, which names the file, line and column. The ledger's tests, the coverage
documents and other readers read the text, as people write it. Parsing the text
at each run, as before, cost 0.3 s per check and reran every check on every edit
of the ledger. Compiling the whole ledger to binary would read in 1 ms but still
rerun every check on every edit. A classification kept by hand beside the ledger
would be a second source to keep in step.

**The ledger titles each reading of the guideline deck, and names each of its
outputs' published guideline ID, which the report carries.**

A title is a short name of the reading's check, not of its verdict or figure. A
guideline ID is what a layer's outputs share, "SH.2" of "SH.2_COMP", or the
output's name where it has no layer. Each is the same in every entry that cites
an output, and no other deck's reading or output has one. So a reader names and
groups guideline findings by the package's reading without parsing the ledger or
the outputs' names. A title per output would repeat one name over a guideline's
layer outputs; one ID per reading can't name the via levels' own IDs, V1.3iii to
V4.3iii, of one entry; a reader that kept them, or split names by its own rule,
would hold the package's readings outside the package that documents them, a
copy for each PDK.

**Published guidelines have their own kind, one or more purposes, and a separate
deck.**

The source words, flags and section context decide the kind entry by entry. A
rule whose source includes guideline wording for a distinct subclause records a
reasoned override. A guideline records the manual's purpose words or says that
the entry states none, and attributes each purpose to a stated manual phrase or
a reasoned package reading. Several purposes can apply to one guideline, such as
contact resistance and its variation; forcing one purpose would hide that reason
to use it. The package's KLayout guideline deck can run alone or alongside the
unchanged rule decks. Its output descriptions identify any numerical reading
chosen where the manual gives no figure. Mixing guideline checks into rule decks
with a severity flag would make it harder to run and present them separately;
omitting their checks would discard useful geometric advice. Whether a guideline
gates sign-off is each user's choice.

**A guideline output identifies each checked layer, or each cut and conductor
when the check pairs them.**

The report carries marker geometry but no layer field. A consumer of the report
cannot infer a finding's layer from geometry where different masks coincide,
particularly at stacked vias. A published guideline can therefore have several
outputs in one ledger entry. One place can carry findings under several outputs,
so their counts can exceed the number of distinct places. KLayout's report
database assigns a marker a category and value, not a per-marker layer; the
report retains that structure. Adding a layer field to `report.proto` would
require the runner to infer it from the category, duplicating what the deck
already knows and the ledger already maps. Keeping one combined category would
leave findings ambiguous; making each consumer infer layers from geometry would
repeat a guess.

**SKY130 RR and NC entries are guidelines; mixed RC entries stay rules because
they are required at IP level.**

The manual's `docs/rules/periphery/periphery.csv` Use/Explanation flag key
defines RR as recommended at any IP level and NC as “Rule not checked by DRC. It
should be used as a guideline only.” The key defines RC as recommended for chips
but required for IP. RR and NC source rows are soft even when their sentences
say “must”; the flag key sets their kind. An NC row needs a reasoned override
only if a separate manual statement makes the whole entry mandatory. An RC row
stays mandatory for the scope where the manual requires it and records why its
recommendation wording did not change its kind. Classifying an NC row as a rule
from its own “must” sentence would contradict the flag key's explicit guideline
instruction. Treating the flag letters as severity within a single rule deck
would prevent a user from running the advice alone.

**The ledger states evidence and leaves completeness policy to its users, who
answer exceptions by rule.**

Coverage describes the configured decks together; each deck's reading and exact
outputs preserve the evidence for that verdict. A missing layer in a particular
layout does not make a rule inapplicable to the PDK variant. Needs state the
minimal feature prerequisites for violating a rule: all listed features together
and at least one option from each any-of group. Exemption contexts are recorded
separately. Users decide applicability and record exceptions by rule in their
own policy; the package supplies no automatic exemptions. This keeps an
exception from silently covering a newly relevant rule.

**Needs name layers and devices as the pinned sources name them.**

A user matches needs by name against what it draws, so a name no source gives
never matches, and an exception resting on it never lapses. Each PDK's
`needs_names_test` holds a needed layer's GDS pair and name to a pinned layer
map, and a device class written as an identifier to the manual or the device
library. A class written as a phrase describes what the manual describes without
naming a device. Where no pinned map defines a layer, the entry says so instead
of inferring a pair; the test keeps no list of exceptions, which would keep data
that contradicts its own entry.

**A source-place key distinguishes table rows that share a rule ID.**

The published ID remains unchanged and is not made artificially unique. The key
identifies a CSV record within its manual file; prose entries can use their
source and place without inventing a manual ID. Merging duplicate IDs would
discard distinct words, figures and coverage. The temporary unread list uses
these keys and requires an entry without a verdict for each, rather than
silently inferring unread rules from the absence of coverage.

**The own deck fills only the cases the running PDK decks miss.**

The PDK decks run as pinned, with the repository's patches; the own deck
excludes their covered cases. This keeps one finding from being reported again
by the package. The SKY130 sections document the source expressions behind each
exclusion, with covered-case fixtures. When a patch makes a PDK deck check what
the own deck filled, the own deck's check goes and its fixtures move to the PDK
deck's tests. Repeating a full rule would inflate counts and hide which engine
establishes each part of its coverage; kept as a cross-check, the own check
would report each violation a second time.

**A published periphery rule governs its geometric pair over a process
criterion.**

SKY130's assumptions.rst Tables 3a, 3c and 3e give semiconductor process
criteria. The periphery tables give layout figures and scopes for specific drawn
pairs. The package codes the periphery rule and records the criterion beside it;
it codes a criterion only when no periphery rule covers that pair. This
preserves the published permissions and exemptions. The direct KLayout scan of
pinned `sky130_fd_sc_hd.gds` found P+ DIFF at difftap.8's 0.180 um N-well
enclosure in 403 tops and N+ TAP at difftap.10's 0.180 um enclosure in 12 of its
442 tops. The [standard-cell library test](../sky130A/library_test.py) checks
every top against the own deck. Magic's `sky130A.tech` has no PPTS rule
declaration, so the former `criteria.PPTS` output duplicated the published
difftap.8 pair and is retired. Applying Table 3's different figures to those
pairs would reject permitted layouts; retaining the duplicate output would
report one geometry twice. Treating a process criterion as a waiver of a
stricter periphery rule would lose its check.

**Primitive-library assertions share the complete own-deck scan, while synthetic
fixtures retain their isolated rule contexts.**

The SKY130 primitive scan retains the CAP2M and direct-metal zero-finding guards
and the poly guard's one exact RF NPN marker, independently of the editable
findings list. It checks these outputs on every top in the same run that pins
all findings, requiring the NPN top and own deck before partitioning the tops.
Full and reduced decks gave identical selected rule results on all 266 pinned
tops before consolidating the poly and metal scans; their synthetic fixtures
still exercise the reduced contexts. Repeating one library scan per rule family
wastes deck startup and unrelated checks. Removing the strict guards and relying
on the findings list alone would let a later list edit accept a forbidden
finding without an explicit policy change.

**The sky130A configuration retires both Magic's `drc(full)` and its separate
antenna check, and records every remaining loss in the ledger.**

The own deck takes over the drawn-layer cases it codes; the ledger marks cases
still absent with `not_coded`. The own KLayout deck now checks Table Ig's
antenna ratios and EGAR condition, including raw cuts, diode credit and
pAntennaShort. Magic's separate antenna deck gave a false positive on a gate
connected to a substrate tap; keeping it would reject legal layouts. The runner
still accepts Magic decks for another configuration. The user chose this
direction: "Moving away from Magic is a good thing imo". Continuing to run both
DRC engines would retain the contact-model and device-typing defects of the old
deck and make the same finding appear twice. Retiring the DRC style without
making losses explicit would overstate coverage. Filtering Magic's antenna
findings after it ran would make one deck's output depend on a second
interpretation of its geometry. Table Ig's published figures determine the
configured check. Magic's 0.36, 0.845 and 1.26 µm metal thicknesses come from
its `height` table, which describes the stack for extraction. They are not
antenna rule figures. Its Via1 limit 3 and K=18 copy the mcon entry and occur in
none of Tables Ia-Ig. The retirement record keeps these differences; the antenna
ledger has no `.magic_proxy` outputs because they would enforce a model height
or a tech-file error instead of a published antenna rule. D6's DRC
`.magic_proxy` outputs retained stricter rule figures.

**Huge-metal attached features follow the manual beyond the PDK halo.**

The manual spaces the first stated length of an attached feature to metal, not
only to another feature inside the huge-metal halo. The PDK checks leave that
corner case. The gap check uses the manual's scope; limiting it to errors.csv's
narrower description would keep the gap. The assumptions' HugeM minimum W and L
of 3 um is read as inclusive; the own check includes exactly 3.000 um, which
both PDK decks lose. A 1 nm working database unit retains every legal 5 nm
vertex and keeps that boundary independent of the GDS database unit; a
source-sized DBU adjustment can wrongly include 2.995 um when the source unit is
5 nm. Direct spacing from an exact-threshold huge shape is a separate rule,
which `sky130A/sections/magic_metal.drc` checks as m1.3b, m2.3b, m3.3d and
m4.5b; coding the attached-feature rule does not complete it. The device-library
findings and their places are in
[the SKY130 rule notes](../sky130A/own_rules.md#physical-libraries).
