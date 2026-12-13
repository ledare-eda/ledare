<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# PDK packages and sign-off check lists

A PDK in Ledare is a Bazel package containing a `ledare_pdk` target (loaded from
`@ledare//ledare:pdk.bzl`). Each block receives its project's PDK table via
`pdks = {"<short_name>": "<label>"}` on `ledare_block`
([writing_a_block.md](writing_a_block.md#build)), and the framework reads the
PDK's compiled files through its `PdkInfo` provider.

> [!NOTE] `ledare_pdk`'s `checks`, `pools`, `estimates`, `matching_left_out`,
> and `matching_left_out_guidelines` attributes declare and validate check-list
> and estimate metadata (compiled into `<name>_list.binpb` on `PdkInfo.list` and
> the `list` output group). Exceptions extraction, validation, `unfinished`
> checking, the sign-off tables, and `<block>_<pdk>_signoff` (and
> `<target>_<pdk>_circuit_signoff` of a target without a layout) read
> `PdkInfo.list`. A block's sign-off report actions run through each listed
> tool's executable and action traits, one run of each tool in
> `<block>_<pdk>_signoff_reports`, with an output group per check key
> (`--output_groups=<key>`), and `<block>_<pdk>_signoff` judges every listed
> entry with one JUnit case per entry and `--test_filter=<key>` support (a
> filter naming no listed key passes). A check that a PDK leaves unimplemented,
> or doesn't list, has no run and no report; a sweep's entry of its key says its
> status. The `voltages`, `diode_bias`, `high_voltage_wells`,
> `resistor_currents`, `preferred_resistor_currents`, `poly_currents`,
> `narrow_poly`, `hot_carriers`, and `electromigration` report programs read
> their per-tool configurations via `--config`, and so does the sign-off program
> (`signoff_tool`); the electromigration check's is filled for each block. Each
> pool check's readings file states its kind, the check's key, and every pool
> check's program refuses a file whose kind is missing or another check's.

Ledare's own invariants—shorts, opens and floating conductors (`Layout.finish`),
LVS (`lvs`), geometric matching (`matching`), electrical symmetry and matched
drops (`symmetry`, `drops`), and the post-layout specification
(`postlayout`)—apply to every PDK and are not listed by a PDK. Every other
sign-off check belongs to the PDK's list.

## Declaring a PDK's check list metadata

Load the list rules from `@ledare//ledare:pdk.bzl` and the preconfigured toolbox
macros from `@ledare//ledare/toolbox/signoff:tools.bzl`:

```starlark
load(
    "@ledare//ledare:pdk.bzl",
    "ledare_check",
    "ledare_estimate",
    "ledare_pdk",
    "ledare_pool_answers",
)
load(
    "@ledare//ledare/toolbox/signoff:tools.bzl",
    "channel_pool",
    "electromigration_config",
    "electromigration_pool",
    "electromigration_tool",
    "hot_carriers_config",
    "hot_carriers_tool",
    "poly_currents_config",
    "poly_currents_tool",
    "resistor_currents_config",
    "resistor_currents_tool",
    "signoff_tool",
    "voltages_config",
    "voltages_tool",
)

signoff_tool(
    name = "signoff_tool",
    config = "my_pdk_signoff_tool.txtpb",
    descriptor = ":my_pdk_descriptor_binpb",
    estimates = [":estimated_well_bias"],
)

electromigration_config(
    name = "my_pdk_electromigration_config",
    src = "my_pdk_electromigration.txtpb",
)

electromigration_tool(
    name = "electromigration_tool",
    config = [":my_pdk_electromigration_config"],
    estimates = [":estimated_licon_electromigration"],
)

voltages_config(
    name = "my_pdk_voltages_config",
    estimates = [":estimated_gate_body_voltage"],
    pdk = "my_pdk",
    src = "my_pdk_voltages.txtpb",
)

voltages_tool(
    name = "voltages_tool",
    config = [":my_pdk_voltages_config"],
)

resistor_currents_config(
    name = "my_pdk_resistor_currents_config",
    src = "my_pdk_resistor_currents.txtpb",
)

resistor_currents_tool(
    name = "resistor_currents_tool",
    config = [":my_pdk_resistor_currents_config"],
)

poly_currents_config(
    name = "my_pdk_poly_currents_config",
    poly_resistance = "my_pdk_poly_resistance.txtpb",
    src = "my_pdk_poly_currents.txtpb",
)

poly_currents_tool(
    name = "poly_currents_tool",
    config = [":my_pdk_poly_currents_config"],
)

hot_carriers_config(
    name = "my_pdk_hot_carriers_config",
    src = "my_pdk_hot_carriers.txtpb",
    estimates = [":estimated_hot_carriers"],
)

hot_carriers_tool(
    name = "hot_carriers_tool",
    config = [":my_pdk_hot_carriers_config"],
)

ledare_pool_answers(
    name = "my_pdk_pool_answers",
    descriptor = ":my_pdk_descriptor_binpb",
)

electromigration_pool(
    name = "electromigration_pool",
    figures = [":my_pdk_pool_answers"],
)

channel_pool(
    name = "channel_pool",
    figures = [":my_pdk_pool_answers"],
)

ledare_check(
    name = "tap_distance",
    shortfall_uses_figure = True,
    title = "Tap distance",
    tool = ":signoff_tool",
    unfinished = True,
)

ledare_check(
    name = "well_bias",
    basis = "guideline",
    circuit_mode = True,
    title = "Well bias",
    tool = ":signoff_tool",
)

ledare_check(
    name = "electromigration",
    opt_out = True,
    shortfall_uses_figure = True,
    title = "Electromigration",
    tool = ":electromigration_tool",
)

ledare_check(
    name = "voltages",
    circuit_mode = True,
    opt_out = True,
    opt_out_follows = "electromigration",
    shortfall_uses_figure = True,
    title = "Voltages",
    tool = ":voltages_tool",
)

ledare_check(
    name = "resistor_currents",
    circuit_mode = True,
    opt_out = True,
    opt_out_follows = "electromigration",
    shortfall_uses_figure = True,
    title = "Resistor currents",
    tool = ":resistor_currents_tool",
)

ledare_check(
    name = "poly_currents",
    opt_out = True,
    opt_out_follows = "electromigration",
    shortfall_uses_figure = True,
    title = "Poly currents",
    tool = ":poly_currents_tool",
)

ledare_check(
    name = "hot_carriers",
    basis = "guideline",
    circuit_mode = True,
    opt_out = True,
    opt_out_follows = "electromigration",
    shortfall_uses_figure = True,
    title = "Hot carriers",
    tool = ":hot_carriers_tool",
)

ledare_check(
    name = "aging",
    title = "Aging",
    unimplemented_reason = "The foundry publishes no aging model",
)

ledare_pdk(
    name = "my_pdk",
    descriptor = ":my_pdk_descriptor_binpb",
    checks = [
        ":tap_distance",
        ":well_bias",
        ":electromigration",
        ":voltages",
        ":resistor_currents",
        ":poly_currents",
        ":hot_carriers",
        ":aging",
    ],
    pools = [
        ":electromigration_pool",
        ":channel_pool",
    ],
    ...
)
```

`ledare_pdk` validates the declared checks, tools, pools, and omissions at
analysis time, preserves the declaration order of `checks`, and compiles the
list metadata into a path-free binary protobuf (`<name>_list.binpb`), exposed on
`PdkInfo.list` and the `list` output group.

## Check entries (`ledare_check`)

Each `ledare_check` target states one metadata entry in the PDK's list:

- **Key and title.** `key` defaults to the target's name (`name`). Keys must
  match `[a-z][a-z0-9_]*` (valid as `--test_filter` patterns and Bazel output
  groups) and must not collide with Ledare's reserved keys (`symmetry`, `drops`,
  `matching`, `matching_guidance`, `postlayout`, `lvs`, `extraction`, `layout`,
  `Layout.finish`, `fill_removed`, `fill_mirrored`, `gaps_alike`, `g13`,
  `g13_end_cap`, `g13_enclosure`, `g13_space`, `rows_diff`, `rows_poly`, `spec`,
  `signoff`, `default`, `pdk_names`, `quantity_dimensions`, `ty`,
  `gate_artifacts`, `guidelines`, `transient_figures`), begin with `_` or
  `estimates_`, or end with `_estimates`. `title` is the single-line
  human-readable name for the check.
- **Basis.** `basis` is `"rule"` (default) or `"guideline"`. Checks whose items
  mix rules and guidelines override specific items with `item_basis`. The
  earlier `ledare_pdk(guideline_checks = ...)` attribute and
  `PdkInfo.guideline_checks` field have been removed: PDK authors declare
  guideline checks with `ledare_check(basis = "guideline")`, and provider
  consumers read `PdkInfo.checks` or `PdkInfo.list`.
- **Exceptions and mode traits.**
  - `shortfall_uses_figure`: whether an accepted shortfall states `at_most`, a
    ratio to a PDK figure.
  - `reads_layout`: whether the check reads a layout (default `True`).
  - `reads_spec`: whether the check reads spec reports (default `False`).
  - `opt_out` and `opt_out_follows`: whether a block may opt out of the check in
    `unchecked`, and the check or pool opt-out key it follows.
  - `unfinished`: whether a listed shortfall marks the block unfinished.
  - `circuit_mode`: whether the check supports circuit-only mode, which the
    circuit-only sign-off of a target without a layout runs; requires its `tool`
    to set `circuit_mode = True`.
- **Omissions.** `left_out` and `left_out_guidelines` map a subject (`what`) to
  the rest of its sentence (`reason`) for omissions recorded on the check's
  entry, ordered naturally by subject (so `MP.6` precedes `MP.12`).

Every `ledare_check` sets **exactly one** of three entry kinds:

1. **Implemented (`tool`)**: references a `ledare_check_tool` target. Multiple
   entries may reference the same configured tool target to declare that they
   belong to the same tool (for example `drc` and `antenna` both reference
   `drc_tool`, and the geometric/circuit checks reference `signoff_tool`).
2. **Unimplemented (`unimplemented_reason`)**: records a hazard that matters on
   the PDK with nothing checking it yet. Unimplemented entries have no tool, no
   exceptions, and cannot set `unfinished = True`; they never appear as rows
   among a block's findings and are listed only in the closed bottom section
   ("Unchecked by the PDK") of the sign-off table and sign-off view.
3. **Spec-held guideline (`spec_held`)**: records a foundry guideline held by a
   limit of the block's spec (`"SUPPLY_WIRING"` or `"RESISTOR_SIZE"`), with
   `basis = "guideline"`, `source`, optional `ledger_key`, and purpose
   attributions (`spec_held_stated_purposes` and `spec_held_reading_purposes`).

## Tool (`ledare_check_tool`) and pool (`ledare_pool`) declarations

`ledare_check_tool` declares a check tool's shape (`"drc"`, `"signoff"`, or
`"pool_check"`), its executable (`program`, plus `adapter` and `decks` for
`"drc"`), action metadata (`mnemonic`, `progress_message`, `memory_mb` of 0, 512
or 1024, and circuit-mode variants), input traits (`reads_cells`,
`reads_circuit`, `reads_children`, `reads_periods`, `reads_pools`,
`plans_pool`), of a `"pool_check"` the readings that its program reads
(`readings`, required: one of the pools' readings, and of a program that states
its own, as every toolbox program does via `PdkCheckProgramInfo`, that one), and
any `config` files carried on the tool. A program that states no readings, as a
wrapper of a toolbox program, is held at its run instead: each readings file
states its kind, the check's key, and every pool check's program refuses a file
whose kind is missing or another check's. For `"pool_check"` tools
(`voltages_tool`, `diode_bias_tool`, `high_voltage_wells_tool`,
`resistor_currents_tool`, `preferred_resistor_currents_tool`,
`poly_currents_tool`, `narrow_poly_tool`, and `hot_carriers_tool`), the report
action passes each file in `config` via `--config` in declaration order. A
`"pool_check"` tool that plans its pool may name a `block_filler`, as
`electromigration_tool` does, with `estimates` that answer its `readings` and
that no pool's planning reads: a block's sign-off reports then run the filler
once a block, with `--pdk`, `--config` of each of `config`, `--planned` of each
estimate of the pool's entry, `--estimate` of each of `estimates`,
`--taken-estimates` of what the block takes of the planned ones, and `--out`,
and pass its output via `--config` in place of `config`: beside the run's
report, `<block>_<pdk>_<readings>_config.binpb` of the run whose report keeps
the family's own path, and `<target>/<key>/config.binpb` of any other tool that
reads the same readings. A `"signoff"` tool's report actions read its one
`config` file, the sign-off program's configuration (below), via `--config`. So
changing either kind of tool's `config` reruns its reports. For `"drc"`, `decks`
(required for `"drc"` and refused on other shapes) takes a `drc_config` target
(from `@ledare//third_party/drc:defs.bzl`, providing `DrcConfigInfo`) bundling
the compiled `drc.Decks` proto, optional `output_kinds`, own decks, PDK root
marker, and the PDK files the decks read, which the DRC runner reads via
`--config`, `--output-kinds`, `--pdk-root`, and `--package-root`; `config` stays
judge-only (the PDK's DRC judge configuration, `ledare.DrcJudgeConfig`, which
the sign-off test's judge and the sign-off tables read), so it can change
without rerunning DRC. A `memory_mb` other than 0, 512 or 1024 fails that tool's
runs alone, in each block's sign-off reports. Entries that name one configured
tool share one run of it, whatever their order in `checks`.

`ledare_pool` declares a layout simulation pool's `kind`, optional
`opt_out_key`, `figures` files, declared `estimates`, its `planner` and, of an
`electromigration` pool, its `readings_program`. The pool's rounds run its
planner, and a block's readings action runs the `electromigration` pool's
readings program, which reads the `channel` pool too, so `ledare_pool` holds
each program to the pool's kind by what the program states in
`PdkPoolProgramInfo` (`plans`, `reads`), as the toolbox's programs do. It
refuses a planner of another kind, a program that states nothing, an
`electromigration` pool without a readings program, and a `channel` pool with
one. Where no block compiles its own answers, as of a test's fixture, the
planners and the readings program read the pool's one `figures` file.

That file is the PDK's layout pools' answers, which `ledare_pool_answers`
(loaded from `@ledare//ledare:pdk.bzl`) writes as `<name>.binpb`, a
`ledare.DescriptorAnswers`: the descriptor's sign-off figures (`descriptor`, the
PDK's compiled descriptor) filled from those of `estimates` that the pools'
planning reads (`plans = True`), as a block that takes every one has them. Each
block compiles its own answers alike, from what it takes of the same estimates,
so a PDK passes the same estimates to its pools and to `ledare_pool_answers`.

`@ledare//ledare/toolbox/drc:defs.bzl` wraps `ledare_check_tool(shape = "drc")`
with Ledare's DRC runner (`//ledare/toolbox/drc:drc_program`, aliasing the
PDK-independent `@ledare//third_party/drc:check`) and report adapter
(`//ledare/toolbox/drc:drc_adapt`): pass `decks` (a `drc_config` target from
`@ledare//third_party/drc:defs.bzl`, read by the runner) and `judge` (the PDK's
`ledare.DrcJudgeConfig` textproto, which the macro compiles into the tool's
judge-only `config`; see
[The DRC tool's configuration](#the-drc-tools-configuration)).

`@ledare//ledare/toolbox/signoff:tools.bzl` wraps `ledare_check_tool` and
`ledare_pool` with the executables and action traits of Ledare's other built-in
sign-off programs so a PDK passes only its configuration files and declared
estimates:

| Macro | Shape / kind | Purpose |
| -- | -- | -- |
| `signoff_tool` | `signoff` | Wraps the geometric and circuit sign-off program; fills its configuration (`config`, below) from the PDK's `estimates` |
| `electromigration_config` | rule | Compiles a PDK's `ledare.Electromigration` textproto (or `.binpb`), its limits, for `electromigration_tool`'s `config` |
| `electromigration_tool` | `pool_check` | Wraps the wire and cut current report program; plans the `electromigration` pool; fills its `config` for each block from the estimates that the pool's planning reads, as the block takes them, then from its own `estimates` |
| `voltages_config` | rule | Compiles a PDK's `ledare.Voltages` config filled with its `ledare_estimate` targets into a `ledare.VoltagesConfig` binary proto |
| `voltages_tool` | `pool_check` | Wraps the device terminal voltages report program; pass the PDK's compiled `ledare.VoltagesConfig` in `config` |
| `resistor_currents_config` | rule | Compiles a PDK's `ledare.ResistorCurrents` textproto (or `.binpb`) and fills it from `estimates` for `hazard` (`resistor_currents` or `preferred_resistor_currents`) into a binary proto for `resistor_currents_tool` or `preferred_resistor_currents_tool` |
| `resistor_currents_tool` | `pool_check` | Wraps the resistor DC current density report program; pass the PDK's compiled `ledare.ResistorCurrents` in `config` |
| `preferred_resistor_currents_tool` | `pool_check` | Wraps the preferred resistor DC current density report program; pass the PDK's compiled `ledare.ResistorCurrents` in `config` |
| `high_voltage_wells_tool` | `pool_check` | Wraps the high-voltage well marker report program; declare a named `check_config` target wrapping `:<pdk>_high_voltage_wells_binpb` and pass its label (for example `[":<pdk>_high_voltage_wells_config"]`) in `config` |
| `poly_currents_config` | rule | Compiles a PDK's `ledare.PolyCurrents` textproto (or `.binpb`) and `ledare.LayerResistance` poly resistance textproto (or `.binpb`) and fills unchecked figures from `estimates` for `hazard` (`poly_currents` or `narrow_poly`) into a `ledare.PolyCurrentsConfig` binary proto |
| `poly_currents_tool` | `pool_check` | Wraps the non-resistor poly DC current density report program; pass the PDK's compiled `ledare.PolyCurrentsConfig` in `config` |
| `narrow_poly_tool` | `pool_check` | Wraps the narrow poly width and DC drop report program; pass the PDK's compiled `ledare.PolyCurrentsConfig` in `config` |
| `hot_carriers_config` | rule | Compiles a PDK's `ledare.HotCarriers` textproto (or `.binpb`) and fills it from `estimates` into a `ledare.HotCarriersConfig` binary proto |
| `hot_carriers_tool` | `pool_check` | Wraps the least-length MOSFET hot-carriers report program (reads `electromigration` and `channel` pools); pass the PDK's compiled `ledare.HotCarriersConfig` in `config` |
| `diode_bias_config` | rule | Wraps a PDK's compiled `ledare.DiodeBias` `.binpb` for `diode_bias_tool`, forwarding it unchanged and declaring the `diode_bias` hazard |
| `diode_bias_tool` | `pool_check` | Wraps the reverse-biased diode report program; pass `[":<pdk>_diode_bias_config", ":<pdk>_voltages_config"]` in `config` (using `diode_bias_config` and `voltages_config`) |
| `electromigration_pool` | `electromigration` | Declares the electromigration layout simulation pool with the toolbox's planner and readings program, and its opt-out key |
| `channel_pool` | `channel` | Declares the channel-current simulation pool with the toolbox's planner |

`signoff_tool` takes three PDK files. `config` is the PDK's own
`ledare.SignoffToolConfig` (`ledare/pdk/signoff_tool.proto`) as a textproto
(`pdks/<pdk>/<pdk>_signoff_tool.txtpb` in this repository), which the macro
compiles itself, so a PDK package outside Ledare needs no schema target of
Ledare's; a compiled `.binpb` is accepted too. `descriptor` is the PDK's
compiled descriptor, and `estimates` its `ledare_estimate` targets. The
configuration holds:

- the PDK's answers to the fourteen hazards that the sign-off program checks,
  each the hazard's message (`ledare/pdk/signoff.proto`) of the same name;
- the DRC package's matched-cut guideline IDs that the program judges
  (`matched_cut_guidelines`);
- the hazards that every report begins with as unchecked, with their reasons, in
  the PDK's list's order (`unchecked`): each entry that the list leaves
  unimplemented, and each that its tool answers unchecked whole.

The macro's `<name>_config` target compiles the file and fills it from those of
`estimates` that fill the well bias, the tap contacts, the contact coverage, the
redundant cuts, the MOS capacitors' area or the speed-critical fanout, and
records each fill in `fills`, which a PDK's own file leaves empty. An estimate
of another of the fourteen hazards fills nothing yet. That filled file is the
tool's `config`, which the program reads; the target's output group `own` holds
the PDK's own file, compiled. The bundled PDKs' configurations copy the
descriptor's tap distance and matched cuts, which drawing reads, and a test
holds the copies equal, and `unchecked` to the PDK's list.

At analysis time, `ledare_check_tool` and `ledare_pdk` enforce that:

- A `pool_check` tool's `reads_pools` includes every pool required by its
  `readings` kind (`electromigration` for all pool readings, plus `channel` for
  `hot_carriers`).
- Every pool kind named in a `pool_check` tool's `reads_pools` is declared in
  `ledare_pdk.pools`.
- Every estimate named on a pool is declared in `ledare_pdk.estimates` with
  `plans = True`.
- Every pool lists the same `estimates` and `figures`, as a block's pools and
  their readings share one answers file of the pools' programs, filled from
  those estimates.
- Every estimate with `plans = True` is named by a listed pool, so that a
  block's decline or override of it reaches that answers file.
- The `electromigration` pool's readings program reads the results of every pool
  that the listed `pool_check` tools' readings need: `hot_carriers`'s need the
  `channel` pool's too.
- A pool's `opt_out_key` is only used as a check's key when that check's tool
  plans that pool.
- Every `signoff` or `pool_check` tool's `program` provides
  `PdkCheckProgramInfo` stating the hazards its configuration answers (as every
  toolbox report program does). A program's stated hazards are trusted; a
  downstream PDK supplying a custom program is responsible for stating its
  readings and hazards truly.
- Every `config` target of a `signoff` or `pool_check` tool provides
  `PdkCheckConfigInfo` (returned by the toolbox's configuration rules, or by a
  named `check_config(name = ..., src = ..., hazards = [])` target from
  `@ledare//ledare:pdk.bzl` for a hazard-free program's plain configuration
  file, forwarding `src` unchanged and refusing any `src` that already provides
  `PdkCheckConfigInfo`). A raw `.binpb` or `filegroup` is refused; an `alias` to
  a config rule keeps the provider.
- A tool whose program answers hazards (non-empty `PdkCheckProgramInfo.hazards`)
  takes no empty-hazard `config` target; every `config` target's `hazards` must
  be a subset of the program's `hazards`, their union must equal the program's
  `hazards`, and any `block_filler`'s `readings` hazard must already be among
  the program's `hazards`.
- Every `fills = "signoff"` estimate declared in `ledare_pdk.estimates` is taken
  by every listed tool whose configuration fills that estimate's hazard
  (`answers`), counting a `block_filler` tool's planned pool's `estimates` as
  taken without demanding them twice, and no listed tool's configuration takes
  an estimate absent from `ledare_pdk.estimates` (or from a different
  `ledare_estimate` target).

The toolbox's layout pools (`electromigration_simulations`,
`hot_carriers_simulations`), pool readings (`electromigration_readings`), and
`"pool"` answers (`pool_answers`) targets are declared for every block and PDK
and read `PdkInfo.pools` at analysis time. Where a PDK does not list a pool of a
kind, that pool's rounds, solver target, stage results, and (when no layout pool
is listed) `"pool"` answers and readings declare zero actions and return empty
providers. When the `electromigration` pool is listed,
`electromigration_readings` writes the readings that the PDK's listed
`pool_check` tools read, none of an entry listed unimplemented, reading
`hot_carriers_simulations` only when a listed tool reads the `channel` pool. So
gf180mcuD's readings action writes seven files, without `high_voltage_wells` and
`preferred_resistor_currents`, which it lists unimplemented, and sky130A's all
nine.

## Estimates (`ledare_estimate`)

Where a foundry publishes no figure or model data, a PDK package may declare
named estimates as `ledare_estimate` targets (loaded from
`@ledare//ledare:pdk.bzl`). List `"signoff"` estimates in `ledare_pdk.estimates`
and `"mismatch"` / `"stress"` estimates in `ledare_simulator.estimates`
([below](#simulator)); `ledare_pdk` gathers both into `PdkInfo.estimates` and
refuses any estimate listed on both:

```starlark
ledare_estimate(
    name = "estimated_well_bias",
    file = ":my_pdk_estimated_well_bias_read_binpb",
    fills = "signoff",
    readers = ["well_bias"],
)

ledare_estimate(
    name = "estimated_gate_body_voltage",
    figures = [
        "core: nmos",
        "core: pmos",
    ],
    file = ":my_pdk_estimated_gate_body_voltage_read_binpb",
    fills = "signoff",
    readers = ["voltages"],
    unit = "V",
)
```

Each `ledare_estimate` declares:

- `estimate_name`: estimate identifier matching `estimated_[a-z][a-z0-9_]*`
  (defaults to the target's `name`).
- `fills`: `"mismatch"`, `"stress"`, or `"signoff"`.
- `readers`: `["simulator"]` for `"mismatch"` and `"stress"` estimates, or the
  check entry key(s) (or `"matching"`) that read a `"signoff"` estimate.
- `answers`: for `"signoff"` estimates, the field of the estimate's figures
  (`ledare.HazardAnswers`) filled by this estimate (defaults to the sole entry
  of `readers`; required when `readers` has multiple entries, such as
  `["diode_bias", "voltages"]`). Must be a fillable field (any hazard field not
  read by drawing — excluding `tap_distance` and `matched_cuts` — or
  `matching`).
- `figures` and `unit`: named sub-figures (when an estimate holds more than one
  figure) and their unit (empty for a rule with no numeric figure).
- `plans`: whether a layout simulation pool's planning reads this `"signoff"`
  estimate (requires a single figure and a non-empty `unit`).
- `file` (and `coefficients` for `"stress"`): the compiled `.binpb` read-part
  file (and stress coefficients file).

`ledare_pdk` validates that estimate names are unique, every estimate listed by
a pool sets `plans = True`, every `"signoff"` estimate's `readers` name either
`"matching"`, an implemented check in `checks`, or (when `plans = True`) a
declared pool's `opt_out_key`, and (in its `_validation` action) that every
declared estimate's `file` and stress `coefficients` exist and build. It
compiles all declared estimates into `PdkList.estimates` (`PdkInfo.list`), which
exceptions extraction, the sign-off judge, and the sign-off tables validate and
read against. Results resting on an estimate present it as
`"the PDK package's [rough] estimate"` or
`"the PDK package's [roughly] estimated ..."`.

## The matching invariant

Ledare's own invariants cannot be declared as `ledare_check` targets. A PDK
gives the matching invariant its figures through `ledare_pdk`'s `matching`, a
`ledare_matching_config` target (loaded from `@ledare//ledare:pdk.bzl`), which
the matching reports, the matching test and the sign-off tables read:

```starlark
load("@ledare//ledare:pdk.bzl", "ledare_matching_config")

ledare_matching_config(
    name = "matching_config",
    estimates = [":estimated_matched_sizes"],
    figures = "my_pdk_matching.txtpb",
    poly_resistance = "my_pdk_poly_resistance.txtpb",
)
```

- **`figures`**: the PDK's own `ledare.MatchingFigures` as a textproto (or a
  compiled `.binpb`): the non-minimum size of matched devices (`sizes`), a
  multiple of each class's least or unchecked with why, and the guideline rules
  that its sources state (`guideline_rules`). The rule compiles it itself.
- **`estimates`**: the PDK package's `ledare_estimate` targets of `matching`,
  which fill a size that the PDK leaves unchecked; `ledare_pdk` refuses a
  configuration filled from other estimates than its own of `matching`.
- **`poly_resistance`**: poly's resistance per square
  (`ledare.LayerResistance`), by which the matching test's `equal_wiring` meshes
  a net's poly; without it the rule isn't measured.

Omissions a PDK records on the matching invariant go on `ledare_pdk` through
`matching_left_out` (rule-level) and `matching_left_out_guidelines`
(guideline-level), and are compiled into `PdkList.invariant_left_out` in natural
subject order.

## Layout tools

A PDK that supports drawn layouts declares its parasitic extraction, LVS, and
fill tools on `ledare_pdk` through the optional `extraction`, `lvs`, and `fill`
attributes (exposed as `PdkInfo.extraction`, `PdkInfo.lvs`, and `PdkInfo.fill`).
A circuit-only PDK needs none of them; a layout rule (`block_layout`,
`layout_lvs`, or `layout_extraction`) on a PDK that omits the tool of its kind
fails at analysis, naming the PDK and the missing kind. DRC is declared as a
check tool (`drc_tool` in `@ledare//ledare/toolbox/drc:defs.bzl`, wrapping
`ledare_check_tool(shape = "drc")`) and attached to the PDK's `checks` list
([below](#the-drc-tools-configuration)).

Each layout tool is a `ledare_layout_tool` target (loaded from
`@ledare//ledare:pdk.bzl`, returning `PdkLayoutToolInfo`), closed by `kind`
(`"extraction"`, `"lvs"`, or `"fill"`):

- **`program`** (and **`reference_netlist_program`** for `kind = "lvs"`,
  **`mirrored_program`** for `kind = "fill"`): the tool's executables, in exec
  configuration.
- **`tools`**: external EDA executables required by the kind (`magic` for
  `extraction`; `magic` and `netgen` for `lvs`; `klayout` and `magic` for
  `fill`), each in exec configuration.
- **`files`**: the PDK files the tool reads (such as Magic/netgen setup or fill
  generator scripts), declared by label rather than copied into the PDK package.
- **`config`**: the tool's configuration: for `extraction`, exactly one file,
  the extraction tool's configuration
  ([below](#the-extraction-tools-configuration)); for `lvs`, exactly one file,
  the LVS tool's configuration ([below](#the-lvs-tools-configuration)); for
  `fill`, exactly one file, the fill tool's configuration
  ([below](#the-fill-tools-configuration)).
- **`spice_card_format`** (required for `kind = "extraction"` and
  `kind = "lvs"`, refused for `fill`): the PDK's compiled cards' facts, a
  `ledare.toolbox.spice.CardFormat`
  (`@ledare//ledare/toolbox/spice:card_format.proto`), written as
  `<pdk>_spice_card_format.txtpb` in the PDK's package: how its devices are
  written as SPICE cards (its MOSFETs' form, fingers written as devices, the
  parameter that counts devices in parallel and the parameters that an extracted
  MOSFET may carry) and the netlists' unit of length, which the extraction reads
  Magic's netlist by, and reads each resistor's and capacitor's size in to give
  it in whole nanometres on its typed result, and LVS reads the capacitors'
  sizes and writes its reference netlist by. A PDK that runs no simulation still
  states it for these tools. A PDK with a SPICE simulator gives its tools the
  file that the simulator takes as `spice_card_format` ([below](#simulator)):
  `ledare_pdk` refuses a PDK whose simulator and tools take different files, as
  the extraction reads the netlists that the simulator writes by them.
- **`mnemonic`**, **`progress_message`** (and **`reference_netlist_mnemonic`**,
  **`reference_netlist_progress_message`** for `kind = "lvs"`,
  **`mirrored_mnemonic`**, **`mirrored_progress_message`** for `kind = "fill"`):
  Bazel action metadata.

A layout tool's executables are built for the tool target's execution platform,
while the layout's own actions run them on the layout target's.
`ledare_layout_tool` refuses `exec_compatible_with` at analysis, so that both
stay on the default execution platform; a build on more than one kind of
execution platform isn't supported yet.

Ledare's toolbox provides thin macros wrapping its bundled executables so a PDK
package passes only its PDK files, the tool's configuration and, for the
extraction and LVS, the PDK's cards' facts:

| Macro | Package | Kind / shape | Purpose |
| -- | -- | -- | -- |
| `magic_extraction` | `@ledare//ledare/toolbox/extraction:defs.bzl` | `extraction` (`ledare_layout_tool`) | Wraps Ledare's Magic parasitic extraction executable and Magic, with the tool's configuration, `config`, and the PDK's `spice_card_format` |
| `netgen_lvs` | `@ledare//ledare/toolbox/lvs:defs.bzl` | `lvs` (`ledare_layout_tool`) | Wraps Ledare's reference-netlist writer, Magic + netgen LVS executable, Magic, and netgen, with the tool's configuration, `config`, and the PDK's `spice_card_format` |
| `pdk_fill` | `@ledare//ledare/toolbox/fill:defs.bzl` | `fill` (`ledare_layout_tool`) | Wraps Ledare's fill and mirrored-fill executables, KLayout, and Magic, with the tool's configuration, `config` |
| `drc_tool` | `@ledare//ledare/toolbox/drc:defs.bzl` | `drc` (`ledare_check_tool`) | Wraps the PDK-independent DRC runner and Ledare's report adapter, with `decks` (`drc_config`, read by the runner) and `judge` (the PDK's `ledare.DrcJudgeConfig`, read only by the judge and the tables) |

Declare a PDK's descriptor with `ledare_pdk_descriptor`, from
`@ledare//ledare:pdk.bzl`, and name that target wherever a descriptor is read:
it writes `out` once each of the descriptor's quantities is of its field's kind
and dimension, so that every reader of the target, `ledare_pdk`, the pool
answers (`ledare_pool_answers`), the sign-off tool's configuration
(`signoff_tool`) and the rest, reads the checked descriptor alone; a descriptor
of another kind, `nominal_supply` in `dBV` for a field of `V`, fails the build.
`ledare_pdk` takes a `.txtpb` or a raw `.binpb` too, which it checks itself for
its own readers alone: a `.txtpb` into `<name>.binpb`, and a raw `.binpb`, as a
downstream `binary_proto` writes it, into a path of its own,
`_<name>/descriptor.binpb`, its bytes unchanged, so that its producer's file and
the checked one never meet. A target that reads that raw `.binpb` directly, as a
pool answers' or a sign-off tool's that names it, reads it unchecked, so declare
the descriptor with `ledare_pdk_descriptor` instead.

Example declaration in a PDK package:

```starlark
load("@ledare//ledare:pdk.bzl", "ledare_pdk", "ledare_pdk_descriptor")
load("@ledare//ledare/toolbox/extraction:defs.bzl", "magic_extraction")
load("@ledare//ledare/toolbox/fill:defs.bzl", "pdk_fill")
load("@ledare//ledare/toolbox/lvs:defs.bzl", "netgen_lvs")
load("@ledare//tools/proto:binary_proto.bzl", "binary_proto")

binary_proto(
    name = "my_pdk_extraction_binpb",
    src = "my_pdk_extraction.txtpb",
    out = "my_pdk_extraction.binpb",
    message = "ledare.toolbox.extraction.ExtractionConfig",
    proto = "@ledare//ledare/toolbox/extraction:config_proto",
)

binary_proto(
    name = "my_pdk_lvs_binpb",
    src = "my_pdk_lvs.txtpb",
    out = "my_pdk_lvs.binpb",
    message = "ledare.toolbox.lvs.LvsConfig",
    proto = "@ledare//ledare/toolbox/lvs:config_proto",
)

# The PDK's cards' facts, which its simulator takes too ([below](#simulator)).
binary_proto(
    name = "my_pdk_spice_card_format_binpb",
    src = "my_pdk_spice_card_format.txtpb",
    out = "my_pdk_spice_card_format.binpb",
    message = "ledare.toolbox.spice.CardFormat",
    proto = "@ledare//ledare/toolbox/spice:card_format_proto",
)

magic_extraction(
    name = "extraction",
    config = ":my_pdk_extraction_binpb",
    spice_card_format = ":my_pdk_spice_card_format_binpb",
    files = [
        "@my_pdk//:PDK_ROOT",
        "@my_pdk//:magic_setup",
    ],
)

netgen_lvs(
    name = "lvs",
    config = ":my_pdk_lvs_binpb",
    spice_card_format = ":my_pdk_spice_card_format_binpb",
    files = [
        "@my_pdk//:PDK_ROOT",
        "@my_pdk//:magic_setup",
        "@my_pdk//:netgen_setup",
    ],
)

binary_proto(
    name = "my_pdk_fill_binpb",
    src = "my_pdk_fill.txtpb",
    out = "my_pdk_fill.binpb",
    message = "ledare.toolbox.fill.FillConfig",
    proto = "@ledare//ledare/toolbox/fill:config_proto",
)

pdk_fill(
    name = "fill",
    config = ":my_pdk_fill_binpb",
    files = [
        "@my_pdk//:PDK_ROOT",
        "@my_pdk//:fill_scripts",
    ],
)

# The descriptor, compiled and checked: every reader of this target, the
# `ledare_pdk` below as the pool answers and the sign-off tool, reads
# `my_pdk.binpb` once each quantity is of its field's kind and dimension.
ledare_pdk_descriptor(
    name = "my_pdk_descriptor_binpb",
    src = "my_pdk.txtpb",
    out = "my_pdk.binpb",
)

ledare_pdk(
    name = "my_pdk",
    descriptor = ":my_pdk_descriptor_binpb",
    extraction = ":extraction",
    fill = ":fill",
    lvs = ":lvs",
    root = "@my_pdk//:PDK_ROOT",
    ...
)
```

### The extraction tool's configuration

The extraction tool's `config` is a `ledare.toolbox.extraction.ExtractionConfig`
(`@ledare//ledare/toolbox/extraction:config.proto`), written as
`<pdk>_extraction.txtpb` in the PDK's package and compiled to binary with
`binary_proto`, as above:

```textproto
# proto-file: ledare/toolbox/extraction/config.proto
# proto-message: ledare.toolbox.extraction.ExtractionConfig

magicrc: "my_pdk/libs.tech/magic/my_pdk.magicrc"
```

- **`magicrc`**: the rc file that Magic starts both of the extraction's runs
  with, which loads the PDK's Magic tech file. Where the PDK's parasitic
  extraction reads a copy of the tech file patched toward what the PDK
  publishes, it is that copy's rc file.

Its paths are relative to the PDK's root, the directory of the `ledare_pdk`'s
`root` marker, which an extraction needs: a layout's extraction on a PDK without
`root` fails at analysis. Name the PDK's files where they are, and list them in
the tool's `files`; don't copy them into the PDK's package. An extraction
refuses a configuration that names a file by an absolute path or by a path
through `..`, as Bazel tracks only the files that the tool lists, under the
root.

The extraction writes its typed result, `<block>_<pdk>_extraction.binpb`, a
`ledare.Extraction` (`@ledare//ledare/circuit:extraction.proto`), as the
extraction target's file and in its `extraction` output group. The spec check
after layout and the symmetry check read it: an extracted block's module is its
cards, which the simulator writes in its decks. No SPICE text of it is written
beside it.

The typed result gives each device of a PDK resistor's or capacitor's cell (a
capacitor's `extracted_cell` too) its size, `Device.size`: its width and length
in whole nanometres, above 0, read of the parameters that the class's
`SpiceGeometry` names in the netlists' unit of length, and a fixed-width
resistor's width its class's. An extraction tool of your own must write it of
every such device. Ledare reads no unit of length of the simulator's to size an
extracted passive, so a passive without a size, or with one not above 0, is
refused where its size is needed: by a Monte Carlo sample that deals its
mismatch after layout, and by the symmetry check's drops where passives in
parallel share a net. A reading or a meter of a passive's terminal after layout
needs it too: the typed size, with the card's cell and nets, decides which
schematic device's key, its pool, a card is in, and a card without one is in
none, so its device's reading finds fewer cards of its key than its units and is
refused, whatever point `Extraction.passives` gives the card. Within a pool that
several devices share, the point then gives each card its device (below).

It gives each device of a PDK diode's cell its junction, `Device.junction`: its
area in whole square nanometres and its perimeter in whole nanometres, above 0,
of the layout's geometry, which Magic's `.ext` file records exactly, rather than
of the card's parameters, which Magic prints rounded. An extraction tool of your
own must write it of every such device, exact on the layout's grid, as it writes
a passive's size: the block under test tells an extracted diode from another of
its cell on the same nets by it, comparing it with the schematic's `w·l` and
`2(w + l)` exactly, and a diode without one, or with one rounded, is of no
schematic diode's key.

Two more of its fields place what a reading after layout reads
([A terminal's or a pin's voltage](bench_format.md#a-terminals-or-a-pins-voltage)),
and neither is in the netlist's text:

- **`Extraction.pins`**: each pin of each block that the layout places, at any
  depth, by its instance's path, `X1/X3`, and its port's name, with its points.
  Of each of the pin's shapes, in the order of the block's cell, there is a
  point in each tile of the shape's conductor that the shape covers, at the
  point of the tile nearest the shape's lower left corner, where Magic would put
  a port's node (Ledare's Magic records them by `extresist point`). A shape that
  no tile of its net's network covers has one point, at its lower left corner,
  which reads the net's one node where the net is one node in the netlist and is
  unbound otherwise. A point carries its shape's index, its place in nm in the
  top cell's frame, and either the netlist's nodes of the pin's net that it
  reads, each with a weight, the weights at least 0 and summing to 1, or why it
  is unbound. A reading of an instance's pin takes the mean over its points,
  each of equal weight, so a tool that writes another number of points of a
  shape than its tiles can read another voltage. A reading of a pin that the
  extraction records no point of, or of a point that reads no node, is refused,
  naming the pin.
- **`Extraction.passives`**: a point of a PDK resistor's or capacitor's card, by
  the card's name, in nm in the top cell's frame, which the strip or the plate
  that the drawn cell records of each device holds. Passives whose cards fall in
  one pool by their cell, nets and typed sizes, as passives in parallel do, are
  told apart by it: a reading or a meter of a terminal of one of them is refused
  where a card of the pool has no point, or one that no strip or plate of theirs
  holds, naming the card.

### The LVS tool's configuration

The LVS tool's `config` is a `ledare.toolbox.lvs.LvsConfig`
(`@ledare//ledare/toolbox/lvs:config.proto`), written as `<pdk>_lvs.txtpb` in
the PDK's package and compiled to binary with `binary_proto`, as above:

```textproto
# proto-file: ledare/toolbox/lvs/config.proto
# proto-message: ledare.toolbox.lvs.LvsConfig

magicrc: "my_pdk/libs.tech/magic/my_pdk.magicrc"
netgen_setup: "my_pdk/libs.tech/netgen/my_pdk_setup.tcl"
```

- **`magicrc`**: the rc file that Magic starts its LVS extraction with.
- **`netgen_setup`**: netgen's setup Tcl file for the PDK.

Its paths are relative to the PDK's root, the directory of the `ledare_pdk`'s
`root` marker, which LVS needs: a layout's LVS on a PDK without `root` fails at
analysis. Name the PDK's files where they are, and list them in the tool's
`files`; don't copy them into the PDK's package. LVS refuses a configuration
that names a file by an absolute path or by a path through `..`, as Bazel tracks
only the files that the tool lists, under the root.

LVS runs as two build actions on the layout target's drawn circuit: writing the
reference netlist (`<block>_<pdk>.spice`) and comparing the layout against it to
write `<block>_<pdk>_lvs_report.binpb` and `<block>_<pdk>_lvs.report`.

### The fill tool's configuration

The fill tool's `config` is a `ledare.toolbox.fill.FillConfig`
(`@ledare//ledare/toolbox/fill:config.proto`), written as `<pdk>_fill.txtpb` in
the PDK's package and compiled to binary with `binary_proto`, as above:

```textproto
# proto-file: ledare/toolbox/fill/config.proto
# proto-message: ledare.toolbox.fill.FillConfig

klayout {
  script: "my_pdk/libs.tech/klayout/tech/scripts/fill_all.rb"
  variables { name: "no_scribe_line" value: "true" }
}
```

- **`klayout`** or **`magic`**: the PDK's fill generator
  (`ledare.toolbox.fill.KlayoutFill` or `ledare.toolbox.fill.MagicFill`). Its
  paths (`klayout.script` or `magic.tech`) are relative to `PDK_ROOT`; empty,
  absolute, and `..` paths are refused. Name the PDK's generator files by label
  in the tool's `files`; never copy them into the PDK's package.
- Fill policy (`layers`, `marks`, `mirrored`, `reading`) stays in the PDK
  descriptor (`Verification.fill`).

### The DRC tool's configuration

Unlike extraction, LVS, and fill, DRC is a PDK-listed sign-off check tool
(`ledare_check_tool(shape = "drc")`), wrapped by `drc_tool` in
`@ledare//ledare/toolbox/drc:defs.bzl` and referenced by `ledare_check` entries
(such as `drc` and `antenna`) on `ledare_pdk.checks`:

```starlark
load("@ledare//ledare/toolbox/drc:defs.bzl", "drc_tool")

drc_tool(
    name = "drc_tool",
    decks = "//third_party/drc/my_pdk:drc_config",
    judge = "my_pdk_drc_judge.txtpb",
)
```

- **`decks`** (required for `shape = "drc"`): a `drc_config` target
  (`@ledare//third_party/drc:defs.bzl`, returning `DrcConfigInfo`) bundling the
  compiled `drc.Decks` proto, optional output-kinds table, package-owned decks,
  PDK root marker, and only the PDK files the decks read. The PDK-independent
  DRC runner (`@ledare//ledare/toolbox/drc:drc_program`, aliasing
  `@ledare//third_party/drc:check`) reads `decks` via `--config`,
  `--output-kinds`, `--pdk-root`, and `--package-root`.

- **`judge`**: the judge's configuration, the PDK's `ledare.DrcJudgeConfig`
  (`ledare/signoff/drc/judge_config.proto`) as a textproto (or a compiled
  `.binpb`), which `drc_tool` compiles as `<name>_judge` and carries as the
  tool's `config`, read by `<block>_<pdk>_signoff` and the sign-off tables and
  not by the DRC runner, so an edit of it reruns no DRC. It holds each entry
  beside `drc` that the PDK's list answers by the tool, by its key, with the
  deck and the rules of it that report the entry (`hazards`; an `antenna` entry,
  say), and the DRC package's guideline IDs that Ledare's checks judge in the
  guideline deck's place (`package_guidelines`). Omit it where the list answers
  nothing but `drc` by the tool and the package names no such guideline:

  ```textproto
  hazards {
    key: "antenna"
    deck { id: "klayout_drc" rules: ["ANT.1", "ANT.8"] }
    source: "My PDK's design manual, the antenna rules"
  }
  package_guidelines {
    matched_cuts { cut: "contact" layer: "m1" guideline: "CO.6iii" }
  }
  ```

## Simulator

A PDK that runs circuit simulations declares its simulator on `ledare_pdk`
through the optional `simulator` attribute (exposed as `PdkInfo.simulator`). A
PDK that only renders layouts or runs non-simulating checks needs none (its
extraction and LVS take the PDK's cards' facts themselves, as their tools'
`spice_card_format`, [above](#layout-tools)); any active simulation pool
(`spec_pool`, `symmetry_pool`, or a listed layout pool such as
`electromigration_pool` or `channel_pool`) on a PDK that omits `simulator` fails
at analysis, naming the PDK, while unlisted layout pools still declare zero
actions.

A simulator is a `ledare_simulator` target (loaded from
`@ledare//ledare:pdk.bzl`, returning `PdkSimulatorInfo`), closed by `kind`
(`"ngspice"`):

- **`compile`** and **`solve`**: the simulator's compile program, which a pool's
  round runs once a stage on the stage's file of simulations, and its solve
  program, which a solver action runs on one session's request, each in exec
  configuration.
- **`model_sets`**: the simulator's sets of models, each by its name, lower-case
  letters and digits beginning with a letter, to the directory of its models, in
  the simulator's order, which a reader's list of a pool's results follows; the
  ngspice simulator's are `ordinary`, the PDK's own models, and `mismatch`, the
  copy that deals each device's mismatch. A set that a simulator adds later
  comes after its others; `ledare_pdk` refuses a set's name of another form, or
  one that two sets share, and records each set in `PdkInfo.installed`.
- **`cell_devices`**: the PDK's subcircuit cell devices (`ledare.CellDevices`),
  as `.txtpb` (compiled to binary) or `.binpb` (required for
  `kind = "ngspice"`), also exposed as `PdkInfo.cell_devices`. A `.txtpb` is
  compiled under the simulator target's name (`<simulator>_cell_devices.binpb`),
  where `ledare_pdk` compiled it under the PDK's (`<pdk>_cell_devices.binpb`).
  So a PDK that moves an inline textproto from `ledare_pdk` to its simulator
  changes that file's path in its manifest, and its readers rerun once. To keep
  the path, compile it with `binary_proto` in the PDK's package under the old
  name and pass the `.binpb`.
- **`compile_files`**: the compile program's own files, each by the flag that it
  is given as, `<flag>=<path>`, in the order given, each one file, which the
  framework passes on and reads nothing of. `ngspice_simulator` gives its
  configuration (`--simulation`) and the PDK's cards' facts
  (`--spice-card-format`); the manifest lists them for an in-process caller.
- **`facts`**: required for `kind = "ngspice"`; what Ledare's planning reads of
  the simulator, a `ledare.SimulatorFacts`
  (`@ledare//ledare/pdk:simulator_facts.proto`): how many Monte Carlo samples a
  session takes, its corners, the cells whose mismatch its models add with their
  coefficients, and the cells whose mismatch its models draw, add or restore. It
  is exposed as `PdkInfo.simulator.facts` and named by the PDK's manifest.
  `ngspice_simulator` writes it of its configuration (as `<name>_facts`), so
  that each fact is stated once, in the configuration; a `ledare_simulator` of
  your own takes a `.txtpb` (compiled to binary) or a compiled `.binpb`.
- **`spice_card_format`**: the PDK's compiled cards' facts
  (`ledare.toolbox.spice.CardFormat`, `<pdk>_spice_card_format.binpb`), how its
  devices are written as SPICE cards and the netlists' unit of length, which the
  PDK's extraction and LVS tools take too, exposed as
  `PdkInfo.simulator.spice_card_format` and named by the PDK's manifest.
  `ledare_pdk` refuses a PDK whose simulator and tools take two files, and a
  simulator without one beside tools that take one. `ngspice_simulator` requires
  it, and gives it its compile program too.
- **`estimates`**: the PDK's `"mismatch"` and `"stress"` `ledare_estimate`
  targets (`"signoff"` estimates are refused here). `ledare_pdk` gathers them
  alongside `ledare_pdk.estimates` into `PdkInfo.estimates` (ordered by name)
  and `PdkInfo.stress_coefficients`, and refuses any estimate listed on both.

A simulator's executables are built for the simulator target's execution
platform, while the pool actions run them on the pool target's. Leave
`exec_compatible_with` unset on a `ledare_simulator` target, so that both are
the default execution platform; a build on more than one kind of execution
platform isn't supported yet.

Ledare's toolbox provides `ngspice_simulator` in
`@ledare//ledare/toolbox/ngspice:defs.bzl`, wrapping the bundled
`@ledare//ledare/toolbox/ngspice:compile` and `:kernel` executables so a PDK
package passes only its model sets (`models` and `mismatch_models`, its sets
`ordinary` and `mismatch`), cell devices, configuration, cards' facts
(`spice_card_format`, the file that its extraction and LVS take), and
mismatch/stress estimates; it declares `<name>_facts` beside the simulator,
written of the configuration, as its `facts`, and gives its compile program the
configuration and the cards' facts. It declares `<name>_session_deck` too, the
program that writes a session's deck with the PDK's models and runs it by hand
([simulations.md](simulations.md#running-a-sessions-deck-by-hand)).

The configuration, `<pdk>_simulation.txtpb`, is a
`ledare.toolbox.ngspice.Simulation`
(`@ledare//ledare/toolbox/ngspice:simulation.proto`), the ngspice simulator's
own format: how the simulator reads the PDK's models, the model files and their
libraries' sections at each corner, its `spiceinit` lines
(`set ngbehavior=<mode>` and `set sqrnoise`, the startup lines that Ledare
supports), the cells whose mismatch the model copy deals, adds, or restores, the
subcircuits rewritten for diffusion stress, and how many Monte Carlo samples a
session takes. `config` takes it as a `.txtpb`, which the macro compiles
(`<name>_simulation_binpb`), or compiled with `binary_proto`. How the PDK's
devices are written as cards, the parameters that its MOSFET cells take, and the
netlists' unit of length aren't in it: they are the PDK's cards' facts, which
its layout tools take too. The facts about the models that aren't the
simulator's (`nominal_temperature`, `diffusion_stress` and
`diffusion_sheet_resistance`) stay in the descriptor, which the layout and its
checks read, so that an edit of the configuration reruns no drawing, DRC or
fill. Name the PDK's model files by their paths under its root; never copy model
text into the configuration or the PDK's package:

```starlark
load("@ledare//ledare:pdk.bzl", "ledare_pdk")
load("@ledare//ledare/toolbox/ngspice:defs.bzl", "ngspice_simulator")
load("@ledare//tools/proto:binary_proto.bzl", "binary_proto")

binary_proto(
    name = "my_pdk_simulation_binpb",
    src = "my_pdk_simulation.txtpb",
    out = "my_pdk_simulation.binpb",
    message = "ledare.toolbox.ngspice.Simulation",
    proto = "@ledare//ledare/toolbox/ngspice:simulation_proto",
)

ngspice_simulator(
    name = "ngspice",
    cell_devices = ":my_pdk_cell_devices_binpb",
    config = ":my_pdk_simulation_binpb",
    spice_card_format = ":my_pdk_spice_card_format_binpb",
    estimates = [
        ":estimated_diffusion_stress",
        ":estimated_resistor_mismatch",
    ],
    mismatch_models = ":my_pdk_mismatch_models",
    models = ":my_pdk_models",
)

ledare_pdk(
    name = "my_pdk",
    descriptor = ":my_pdk_descriptor_binpb",
    estimates = [":estimated_well_bias"],
    simulator = ":ngspice",
    ...
)
```

Declare `:ngspice`, a public `:root` alias for the PDK's root marker, and any
layout or check tool targets you want to share with public visibility if
downstream projects derive custom `ledare_pdk` targets over your PDK's files and
tools.
