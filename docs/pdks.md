<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# PDK packages and sign-off check lists

A PDK in Ledare is a Bazel package containing a `ledare_pdk` target (loaded from
`@ledare//ledare:pdk.bzl`). Each block receives its project's PDK table via
`pdks = {"<short_name>": "<label>"}` on `ledare_block`
([writing_a_block.md](writing_a_block.md#build)), and the framework reads the
PDK's compiled files, check list and simulation pools from its `PdkInfo`
provider at analysis time.

Ledare's own invariants—shorts, opens and floating conductors (`Layout.finish`),
LVS (`lvs`), geometric matching (`matching`), electrical symmetry and matched
drops (`symmetry`, `drops`), and the post-layout specification
(`postlayout`)—apply to every PDK and are not listed by a PDK. Every other
sign-off check belongs to the PDK's list.

## Declaring a PDK's check list

Load the list rules from `@ledare//ledare:pdk.bzl` and the preconfigured toolbox
macros from `@ledare//ledare/toolbox/signoff:tools.bzl`:

```starlark
load("@ledare//ledare:pdk.bzl", "ledare_check", "ledare_pdk")
load(
    "@ledare//ledare/toolbox/signoff:tools.bzl",
    "channel_pool",
    "drc_tool",
    "electromigration_pool",
    "electromigration_tool",
    "signoff_tool",
    "voltages_tool",
)

drc_tool(
    name = "drc_tool",
    config = [":my_pdk_signoff_binpb"],
)

signoff_tool(
    name = "signoff_tool",
    config = [":my_pdk_signoff_answers"],
)

electromigration_tool(
    name = "electromigration_tool",
    config = [":my_pdk_electromigration_answers"],
)

voltages_tool(
    name = "voltages_tool",
    config = [":my_pdk_voltages_answers"],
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
    name = "drc",
    left_out = {
        "Density": "isn't checked: its rules are a die's, which fill brings up to their coverage",
    },
    title = "DRC",
    tool = ":drc_tool",
    unfinished = True,
)

ledare_check(
    name = "antenna",
    title = "Antenna",
    tool = ":drc_tool",
    unfinished = True,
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
    name = "aging",
    title = "Aging",
    unimplemented_reason = "The foundry publishes no aging model",
)

ledare_pdk(
    name = "my_pdk",
    descriptor = ":my_pdk_descriptor_binpb",
    checks = [
        ":drc",
        ":antenna",
        ":voltages",
        ":aging",
    ],
    pools = [
        ":electromigration_pool",
        ":channel_pool",
    ],
    ...
)
```

`ledare_pdk` preserves the declaration order of `checks` (the sign-off table's
line order) and compiles the list metadata into a path-free binary protobuf
(`<name>_list.binpb`), exposed on `PdkInfo.list` and the `list` output group.

## Check entries (`ledare_check`)

Each `ledare_check` target states one entry in the PDK's list:

- **Key and title.** `key` defaults to the target's name (`name`) and is the key
  blocks use in their exceptions files. Keys must match `[a-z][a-z0-9_]*` (so
  they work in `--test_filter` and as Bazel output groups) and must not collide
  with Ledare's reserved keys (`symmetry`, `drops`, `matching`, `postlayout`,
  `lvs`, `extraction`, `Layout.finish`, `spec`, `signoff`, `default`,
  `pdk_names`, `gate_artifacts`) or begin with `_`. `title` is the single-line
  human-readable name shown in the sign-off table.
- **Basis.** `basis` is `"rule"` (default) or `"guideline"`. Checks whose items
  mix rules and guidelines override specific items with `item_basis`.
- **Exceptions and mode traits.**
  - `shortfall_uses_figure`: whether an accepted shortfall states `at_most`, a
    ratio to a PDK figure.
  - `reads_layout`: whether the check reads a layout (default `True`).
  - `reads_spec`: whether the check reads spec reports (default `False`).
  - `opt_out` and `opt_out_follows`: whether a block may opt out of the check in
    `unchecked`, and the check or pool opt-out key it follows.
  - `unfinished`: whether a listed shortfall marks the block unfinished.
  - `circuit_mode`: whether the check also runs in circuit-only mode (for
    no-layout sweeps); requires its `tool` to support `circuit_mode = True`.
- **Omissions.** `left_out` and `left_out_guidelines` map a subject (`what`) to
  the rest of its sentence (`reason`) for omissions shown on the check's
  sign-off table line, ordered naturally by subject (so `MP.6` precedes
  `MP.12`).

Every `ledare_check` sets **exactly one** of three entry kinds:

1. **Implemented (`tool`)**: references a `ledare_check_tool` target. Multiple
   entries that name the same configured tool target share one run (for example
   `drc` and `antenna` share `drc_tool`, and the geometric/circuit checks share
   `signoff_tool`).
2. **Unimplemented (`unimplemented_reason`)**: records a hazard that matters on
   the PDK with nothing checking it yet. Unimplemented entries have no tool, no
   exceptions, and cannot set `unfinished = True`.
3. **Spec-held guideline (`spec_held`)**: records a foundry guideline held by a
   limit of the block's spec (`"SUPPLY_WIRING"` or `"RESISTOR_SIZE"`), with
   `basis = "guideline"`, `source`, optional `ledger_key`, and purpose
   attributions (`spec_held_stated_purposes` and `spec_held_reading_purposes`).

## Toolbox tools and pools

`@ledare//ledare/toolbox/signoff:tools.bzl` provides macros over
`ledare_check_tool` and `ledare_pool` for Ledare's built-in sign-off programs so
a PDK passes only its configuration files and declared estimates:

| Macro | Shape / kind | Purpose |
| -- | -- | -- |
| `drc_tool` | `drc` | Runs the DRC decks and adapts the report |
| `signoff_tool` | `signoff` | Runs the geometric and circuit sign-off checks |
| `electromigration_tool` | `pool_check` | Measures wire and cut currents; plans the electromigration pool |
| `voltages_tool` | `pool_check` | Checks terminal voltages against PDK limits |
| `resistor_currents_tool` | `pool_check` | Checks DC current density in resistors |
| `preferred_resistor_currents_tool` | `pool_check` | Checks preferred DC current density in resistors |
| `high_voltage_wells_tool` | `pool_check` | Checks high-voltage well markers against DC well voltages |
| `poly_currents_tool` | `pool_check` | Checks DC current density in non-resistor poly |
| `narrow_poly_tool` | `pool_check` | Checks narrow poly runs whose DC drop is critical |
| `hot_carriers_tool` | `pool_check` | Checks least-length MOSFETs using the electromigration and channel pools |
| `diode_bias_tool` | `pool_check` | Checks antenna and junction diodes remain reverse-biased |
| `electromigration_pool` | `electromigration` | Declares the electromigration layout simulation pool and its opt-out key |
| `channel_pool` | `channel` | Declares the channel-current simulation pool read by `hot_carriers_tool` |

Any `pool_check` tool that names a pool kind in `reads_pools` requires that pool
kind to be listed in `ledare_pdk.pools`. Every estimate named on a pool must be
declared on the PDK, and a pool's `opt_out_key` may only be used as a check's
key when that check's tool plans that pool.

## Invariant omissions

Ledare's own invariants cannot be declared as `ledare_check` targets. Omissions
a PDK records on Ledare's `matching` invariant go on `ledare_pdk` through
`matching_left_out` (rule-level) and `matching_left_out_guidelines`
(guideline-level), and are compiled into `PdkList.invariant_left_out` in natural
subject order.
