<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: flared ("dog-bone") contacts for narrow transistor fingers

Status: done on 2026-12-08 (Steps 1–4 landed). Proposed on 2026-12-08 (#334),
with Step 0 mandatory-DRC and Netgen LVS probes completed on isolated hand-drawn
`gf180mcuD` geometries (78/78 swept cases passing mandatory DRC and Netgen LVS,
plus negative controls). Step 1 landed single-source flared native row geometry,
`finish::unbutted`, zero-direct-cut `matched_cuts` and `matching` fallbacks, and
unit tests (#342); Step 2 added class-scoped `DeviceClass.flared_source_drain`
on `gf180mcuD` `core` and flared pre-layout junctions in `spice_writer.rs`
(#348); Step 3 qualified routed DRC, Netgen LVS, parasitic extraction, and all
sign-off checks (#357), with
`//ledare/layout:narrow_finger_sweep_test_gf180mcuD` passing 136/136 routed
cells DRC + LVS clean in 50.6 s; Step 4 recorded the durable decisions in
`docs/internal/decisions/`, updated user-facing docs in `docs/`, and moved this
proposal to `docs/proposals/done/`. Built on #307 (structured per-row width
diagnostics) and cross-referenced with #317 (pre-layout `ad`/`as`/`pd`/`ps` vs
layout choices). Sections below preserve the original proposal text as written
before implementation (historical framing and pre-implementation line citations
unless noted).

## Why

A PDK can allow transistor finger widths narrower than a straight column of
contacts fits inside diffusion:

- On `gf180mcuD`, `core` devices allow fingers down to `220 nm` (`DF.2a`), while
  a contact (`220 nm`, `CO.1`) plus `diff` enclosure (`70 nm` per side, `CO.4`)
  requires `360 nm` for a straight ordinary row and `420 nm` for a straight
  `butted=True` row (`CO.5a`/`CO.5b` = `100 nm` in `mos::butted_dimensions`).
  `thick_oxide` devices allow fingers down to `300 nm`, though rows currently
  draw core devices only ([rows.md](../../internal/decisions/rows.md#rows));
  thick-oxide support is qualified separately when thick-oxide rows land.
- On `sky130A`, the supported minimum finger width is `420 nm`, while the
  current ordinary contact-column limit is `170 + 2 * 60 = 290 nm` (`licon.1` +
  `licon.5c`, `pdks/sky130A/sky130A.txtpb:528-551`) and the butted tap column
  limit is `170 + 2 * 120 = 410 nm` (`licon.1` + `licon.7`,
  `sky130A.txtpb:553`). No supported `sky130A` finger width needs flaring today.
- Future PDKs whose minimum finger width is narrower than their contacted
  diffusion width (for example IHP SG13G2 LV MOSFETs at `150 nm` minimum width
  against its contact size plus active enclosure) share the same gap as
  `gf180mcuD`.

Before this change, a block could size a weak MOSFET at `220–355 nm` per finger
(for example a `0.22 / 10 um` PMOS keeper or bias device in a downstream ADC),
simulate and qualify its schematic, and only fail when placing rows in layout.
Refusing `220–355 nm` in schematics would take away legitimate narrow
transistors; raising `min_finger_width_nm` in the PDK descriptor would also
distort rules derived from it (such as `MP.9`).

Instead, layout should draw narrow contacted regions with flared ("dog-bone")
diffusion pads around the contacts—for both ordinary and `butted=True`
rows—driven purely from generic `Tech` rules, while keeping every straight row
(`>= 360 nm` ordinary, `>= 420 nm` butted on `gf180mcuD`; all supported
`sky130A` rows) bit-for-bit unchanged.

## What

When a contacted source/drain region has finger width `w` narrower than the
contact-column height `pad_h` required by **that region's** run and end role:

- **Ordinary run:** `pad_h = contact_column_width(dims.contact, dims.diff_ends)`
  (`360 nm` on `gf180mcuD`, `290 nm` on `sky130A`).
- **Non-tap-butting region in a butted run** (internal finger-to-finger, shared
  between groups, shared-axis, or non-bulk outer end):
  `run_pad_h = max(ordinary, limits.run)` (`420 nm` on `gf180mcuD`, `290 nm` on
  `sky130A`).
- **Outer end physically butting a tap:**
  `tap_pad_h = max(ordinary, limits.run, limits.edge, limits.tap_contacts)`
  (`420 nm` on `gf180mcuD`, `410 nm` on `sky130A`).

Each contacted region keeps a short neck of width `w` next to each adjacent
gate, then flares upward from `y = 0` to `y = pad_h` around the contact column:

```
  Upward-only flare (y = 0 flush with gate-head side)

       outer end              gate             shared region              gate
  ┌─────────────────┐        ┌────┐        ┌───────────────────┐         ┌────┐
  │   pad (pad_h)   │  neck  │poly│  neck  │    pad (pad_h)    │  neck   │poly│
  │    ┌──────┐     ├────────┤    ├────────┤     ┌──────┐      ├─────────┤    │
  │    │ cut  │     │  w     │chan│   w    │     │ cut  │      │   w     │chan│
  └────┴──────┴─────┴────────┴────┴────────┴─────┴──────┴──────┴─────────┴────┘ y = 0
                             │    │                                      │    │
                             │head│ (gate contacts at y < 0, unchanged)  │head│
```

For an outer source on bulk in a `butted=True` row, the flared pad reaches the
butting edge at height `pad_h` (`420 nm`), and `butted_tap(...)` draws the
abutted tap at height `pad_h` instead of `w`. That satisfies both the minimum
butting edge (`DF.11`, `300 nm`) and the tap contact column (`420 nm`).

### Settled design choices

1. **Upward-only flare (`y = 0` flush).** Diffusion stays anchored at `y = 0`
   (as `mos.rs` and `stepped(...)` already do), flaring only in `+y` (away from
   the gate heads at `y < 0`). On the scripted `n_220_f2_n110` vs
   `n_220_f2_n110_ctr` comparison in Step 0, upward-only and centered flares
   produced identical mandatory DRC (`0` violations), identical Netgen LVS, and
   identical Magic-extracted `W`, `L`, `ad`, `as`, `pd`, and `ps`, while keeping
   gate-head clearance and `pplus_cuts` untouched.
2. **Rule-driven across device classes and PDKs.** Zero PDK-name branches:
   flaring triggers whenever `w < pad_h` using `Tech` rules (`contact`,
   `diff_sides`, `diff_ends`, `contact_to_gate`, `drawn_space("poly", "diff")`,
   and `butted`). Rows draw core devices today; thick-oxide rows are qualified
   separately once thick-oxide row support lands.
3. **Neck length follows `tech.drawn_space("poly", Some("diff"), least)`.** On
   `gf180mcuD`, this gives `110 nm` by default (satisfying `DFM.8` by
   construction via `relaxed_poly_to_diffusion_percent`, as `gf180mcuD` has no
   configured KLayout deck rule for `DFM.8`,
   `third_party/drc/gf180mcuD/coverage.md:38570`) and tightens to `100 nm`
   (`PL.5b`) when a block states `least_spaces(layers="poly")`, matching
   `step_room(...)`.
4. **Gate-to-contact clearance
   `g_to_c = max(dims.contact_to_gate, neck + dims.diff_sides)`.** Because the
   flared diffusion starts at `neck` from the gate, placing the contact at
   `contact_to_gate` (`150 nm`) alone leaves only `40 nm` from the step corner
   to the contact edge and violates `CO.4` (`70 nm`), confirmed by Step 0
   negative control `NEG_n_220_f2_g150`. Preserving `dims.end` and rounding
   shared lengths up to `even = 2 * tech.grid()` gives:
   - **Ordinary unmatched (`gf180mcuD`, `diff_sides = 70 nm`):**
     - Default (`neck = 110 nm`): `g_to_c = 180 nm`, `end = 470 nm` (vs `440 nm`
       straight), `shared = 580 nm` (vs `520 nm` straight).
     - `least_spaces(layers="poly")` (`neck = 100 nm`): `g_to_c = 170 nm`,
       `end = 460 nm`, `shared = 560 nm`.
   - **Butted run unmatched (`gf180mcuD`, `butted_dimensions` has
     `diff_sides = 100 nm`):**
     - Default (`neck = 110 nm`): `g_to_c = 210 nm`, `butt.region = 555 nm` (vs
       `495 nm` straight), `shared = 640 nm` (vs `520 nm` straight).
     - `least_spaces(layers="poly")` (`neck = 100 nm`): `g_to_c = 200 nm`,
       `butt.region = 545 nm`, `shared = 620 nm`.
     - *Alternative measured in Step 0:* using `d.diff_sides` (`70 nm`, `CO.4`)
       instead of `bd.diff_sides` (`100 nm`) on the gate-facing step also passes
       mandatory DRC and Netgen LVS on `gf180mcuD` (`g_to_c = 180 nm`,
       `butt.region = 525 nm`, `shared = 580 nm`), because on `gf180mcuD`
       `CO.5a`/`CO.5b` governs implant overlap (`nplus`/`pplus`) while the COMP
       edge remains `CO.4` (`third_party/drc/gf180mcuD/rules.txtpb:7686`). Using
       `dims.diff_sides` uniformly is slightly wider (`+30 nm` per outer end,
       `+60 nm` per internal shared region) and requires no PDK-specific
       assumption about whether a deck checks `contact_space_nm` against
       diffusion on all four sides.
5. **Include `butted=True` from the start.** Both ordinary (`220–355 nm`) and
   butted (`220–415 nm`) narrow fingers are supported in one implementation so
   no width gap remains in any row mode.
6. **Retain the existing `SH.6` (`u_shaped_diffusion`) sign-off policy.** Every
   gate between two taller flared pads creates a genuine U-shaped COMP outline
   with floor `L + 2 * neck` and walls `pad_h - w` (at `W = 220 nm`,
   `L = 280 nm`, `neck = 110 nm`: a `500 nm` floor and `140 nm` walls, directly
   inside GF180MCU SH.6's `X < 1.0 um` and `Y < 0.5 um` warning region).
   Ledare's `u_shaped_diffusion` check
   (`ledare/signoff/u_shaped_diffusion/u_shaped_diffusion.rs`) intentionally
   reports every U regardless of depth and rejects depth-based exemptions
   ([signoff.md](../../internal/decisions/signoff.md#the-u-shaped-diffusion)).
   Therefore:
   - We do **not** carve out a dog-bone exemption in `u_shaped_diffusion`.
   - Blocks that intentionally use narrow dog-bone fingers on `gf180mcuD`
     decline `u_shaped_diffusion` in their exceptions file by exact U count
     (`at_most`) with their design reason (just as StrongARM declines `SH.6` for
     its narrow dummy switches).
   - Expected finding counts on `gf180mcuD` (while `sky130A` answers
     `u_shaped_diffusion` unchecked):
     - A standalone schematic device `M1` with `F` contacted flared fingers (no
       bare joins): item `"M1"`, `value = F`, floor midpoint on the first
       finger's channel top (`y = w`), mouth `L + 2 * neck`, walls `pad_h - w`.
     - Adjacent narrow fingers joined by an uncontacted (bare) join between
       flared outer pads: one combined U spanning those gates (item `"M1"` or
       `"M1/M2"`, `value = 1`, mouth `sum(L) + sum(bare) + 2 * neck`).
     - Generated row dummies (`dummies > 0`) on a narrow flared row: `finish`
       records each generated dummy finger as a named dummy device (`dummy1`,
       `dummy2`, ..., `ledare/layout/draw/finishing_records.rs:883`), so
       `u_shaped_diffusion` (`u_shaped_diffusion.rs:426-442`) keys each dummy's
       U floor by its generated name (`item = "dummy1"`, etc.) with
       `devices = []` (omitting generated dummies from schematic `devices`) and
       `value` equal to the exact U count on that dummy (e.g., `1` per
       single-finger generated dummy between two flared pads). A net-based item
       (such as `"vss"`) is used only when no recognized finger occupies the
       floor. A block declining a generated dummy's U names its generated item
       (e.g., `item: "dummy1"`, `at_most: 1`).
7. **Pre-layout `ad`/`as`/`pd`/`ps` uses class-scoped canonical default unbutted
   estimates.** Pre-layout `source_drain(...)` in
   `ledare/toolbox/ngspice/compile/writer/spice_writer.rs` stays independent of
   layout statements (tracked separately in #317) and applies the default-neck
   dog-bone area and perimeter only for device classes that declare qualified
   flared geometry (`DeviceClass.flared_source_drain`, when
   `finger_width_nm < width_nm`). Unqualified classes (such as `gf180mcuD`
   `thick_oxide` `nfet_06v0`/`pfet_06v0`, whose `PL.5a_MV`/`PL.5b_MV` minimum is
   `300 nm` and whose row qualification is deferred) omit `flared_source_drain`
   and remain on the straight `SourceDrain` formula.

## Step 0 probe results (`gf180mcuD`)

Step 0 ran isolated hand-drawn geometries (`scratch/dogbone_probe/probe.py` and
`sweep.py`, gitignored exploration scripts) through `gf180mcuD`'s configured
KLayout sign-off DRC decks (`third_party/drc/gf180mcuD/decks.txtpb`, all
configured DRC decks on `gf180mcuD` are KLayout) and Magic extraction + Netgen
LVS.

**Scope of Step 0:** These scripts bypass production `mos_row`, `stacking`,
`finish`, guideline assertions, and production parasitic extraction
(`nrd`/`nrs`, `sa`/`sb`). `sweep.py` checked only `drc.violations == 0`
(mandatory KLayout rules) and Netgen `netlists_match && properties_match` on
2-finger isolated cells. Full production-path qualification (guidelines,
`finish`, sign-off checks, `nrd`/`nrs`, `sa`/`sb`, odd multi-finger and
right-only butts) belongs to Steps 1–3 below.

### Targeted cases and negative controls

| Case | Kind | `W` (nm) | `L` (nm) | `F` | Neck (nm) | Mode | Mandatory DRC | Netgen LVS | Magic `W / L` |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
| `n_220_f1_n110` | nmos | 220 | 280 | 1 | 110 | ordinary, upward | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_n110` | nmos | 220 | 280 | 2 | 110 | ordinary, upward | 0 | Match | `0.22u / 0.28u` |
| `n_220_f3_n110` | nmos | 220 | 280 | 3 | 110 | ordinary, upward | 0 | Match | `0.22u / 0.28u` |
| `n_220_l1000_f2_n110` | nmos | 220 | 1000 | 2 | 110 | ordinary, upward | 0 | Match | `0.22u / 1u` |
| `n_220_f2_n100` | nmos | 220 | 280 | 2 | 100 | ordinary, tight | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_n110_ctr` | nmos | 220 | 280 | 2 | 110 | ordinary, centered | 0 | Match | `0.22u / 0.28u` |
| `n_355_f2_n110` | nmos | 355 | 280 | 2 | 110 | ordinary (5 nm step) | 0 | Match | `0.355u / 0.28u` |
| `n_360_f2_straight` | nmos | 360 | 280 | 2 | 110 | ordinary, straight baseline | 0 | Match | `0.36u / 0.28u` |
| `p_220_f2_n110` | pmos | 220 | 280 | 2 | 110 | ordinary, upward | 0 | Match | `0.22u / 0.28u` |
| `p_355_f2_n110` | pmos | 355 | 280 | 2 | 110 | ordinary (5 nm step) | 0 | Match | `0.355u / 0.28u` |
| `p_220_f2_n100` | pmos | 220 | 280 | 2 | 100 | ordinary, tight | 0 | Match | `0.22u / 0.28u` |
| `n_220_f1_butt_n110` | nmos | 220 | 280 | 1 | 110 | `butted` (left-only), `pad_h=420` | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_butt_n110` | nmos | 220 | 280 | 2 | 110 | `butted`, `pad_h=420` | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_butt_n100` | nmos | 220 | 280 | 2 | 100 | `butted`, tight | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_butt_g180` | nmos | 220 | 280 | 2 | 110 | `butted`, `g_to_c=180` | 0 | Match | `0.22u / 0.28u` |
| `p_220_f2_butt_g180` | pmos | 220 | 280 | 2 | 110 | `butted`, `g_to_c=180` | 0 | Match | `0.22u / 0.28u` |
| `n_360_f2_butt_n110` | nmos | 360 | 280 | 2 | 110 | `butted`, `pad_h=420` | 0 | Match | `0.36u / 0.28u` |
| `n_415_f2_butt_n110` | nmos | 415 | 280 | 2 | 110 | `butted` (5 nm step) | 0 | Match | `0.415u / 0.28u` |
| `n_420_f2_butt_straight` | nmos | 420 | 280 | 2 | 110 | `butted`, straight baseline | 0 | Match | `0.42u / 0.28u` |
| `p_220_f2_butt_n110` | pmos | 220 | 280 | 2 | 110 | `butted`, `pad_h=420` | 0 | Match | `0.22u / 0.28u` |
| `p_415_f2_butt_n110` | pmos | 415 | 280 | 2 | 110 | `butted` (5 nm step) | 0 | Match | `0.415u / 0.28u` |
| `NEG_n_220_f2_g150` | nmos | 220 | 280 | 2 | 110 | `g_to_c=150` (control) | **4 (`CO.4`)** | Match | `0.22u / 0.28u` |
| `NEG_n_220_f2_n95` | nmos | 220 | 280 | 2 | 95 | `neck=95` (control) | **8 (`PL.5a_LV`, `PL.5b_LV`)** | Match | `0.22u / 0.28u` |
| `NEG_n_220_f2_butt_h360` | nmos | 220 | 280 | 2 | 110 | `butted`, `pad_h=360` (rule check) | 0 (`CO.5a` checks implant, not COMP) | Match | `0.22u / 0.28u` |

Note on `NEG_n_220_f2_butt_h360`: on `gf180mcuD`, `CO.5a`/`CO.5b` (`100 nm`)
checks `nplus`/`pplus` implant overlap of contacts on butted COMP while COMP
enclosure remains `CO.4` (`70 nm`,
`third_party/drc/gf180mcuD/rules.txtpb:7686`), and the row's implant already
extends `160 nm` (`NP.5a`/`PP.5a`) vertically past COMP. We still flare butted
runs to `420 nm` (`mos::butted_width_limits`) so flared and straight butted rows
obey one uniform rule across PDKs, and Step 3 qualifies both NMOS and PMOS
polarities explicitly.

### Exhaustive 5 nm mandatory-DRC and Netgen LVS sweep

- **Ordinary NMOS (`220–355 nm` every 5 nm, 28 widths, `F=2`):** 28/28 passed
  mandatory KLayout DRC (`0` violations) and Netgen LVS
  (`Circuits match uniquely.`).
- **Butted NMOS (`220–415 nm` every 5 nm, 40 widths, `F=2`):** 40/40 passed
  mandatory KLayout DRC and Netgen LVS.
- **PMOS boundary checks (`220, 225, 300, 355 nm` ordinary;
  `220, 225, 300, 355, 360, 415 nm` butted, 10 cases, `F=2`):** 10/10 passed
  mandatory KLayout DRC and Netgen LVS.
- **Total swept:** 78/78 flared widths clean on mandatory DRC and Netgen
  LVS—including the `5 nm` flare-step heights at `W = 355 nm` (flaring `5 nm` to
  `pad_h = 360 nm`) and `W = 415 nm` (flaring `5 nm` to `pad_h = 420 nm`). The
  sweep omits the straight endpoints (`360 nm` ordinary and `420 nm` butted),
  which were checked as targeted baselines (`n_360_f2_straight` and
  `n_420_f2_butt_straight`) above.

### Measured per-net `ad`/`as`/`pd`/`ps` comparison

For an unbutted dog-bone region of finger width `w < pad_h`, neck `n`, and total
length `L_end` (outer end) or `L_shared` (between two gates):

- **End region:** `area = L_end * pad_h - n * (pad_h - w)`,
  `perimeter = 2 * (L_end + pad_h)` (including gate edge, matching Magic's
  `ext2spice lvs` and `spice_writer.rs`'s existing straight-row formula).
- **Shared region:** `area = L_shared * pad_h - 2 * n * (pad_h - w)`,
  `perimeter = 2 * (L_shared + pad_h)`.

Summed across fingers by net (matching `check_test.py`'s `_junctions` oracle,
since Magic can swap drain and source on individual cards), the probed unbutted
cases agreed within `1e-8 um²` (`0.01 nm²`, floating-point formatting noise in
Magic's `88.99999f`) and `0 nm` on perimeter:

| Case | Analytical `d` (`A` / `P`) | Magic summed `d` (`A` / `P`) | Analytical `s` (`A` / `P`) | Magic summed `s` (`A` / `P`) |
| -- | -- | -- | -- | -- |
| `n_220_f1_n110` | `0.1538p / 1.66u` | `0.1538p / 1.66u` | `0.1538p / 1.66u` | `0.1538p / 1.66u` |
| `n_220_f2_n110` | `0.1780p / 1.88u` | `0.1780p / 1.88u` | `0.3076p / 3.32u` | `0.3076p / 3.32u` |
| `n_220_f2_n110_ctr` | `0.1780p / 1.88u` | `0.1780p / 1.88u` | `0.3076p / 3.32u` | `0.3076p / 3.32u` |
| `n_220_f3_n110` | `0.3318p / 3.54u` | `0.3318p / 3.54u` | `0.3318p / 3.54u` | `0.3318p / 3.54u` |
| `n_220_f2_n100` | `0.1736p / 1.84u` | `0.1736p / 1.84u` | `0.3032p / 3.28u` | `0.3032p / 3.28u` |
| `n_355_f2_n110` | `0.2077p / 1.88u` | `0.2077p / 1.88u` | `0.3373p / 3.32u` | `0.3373p / 3.32u` |
| `p_220_f2_n110` | `0.1780p / 1.88u` | `0.1780p / 1.88u` | `0.3076p / 3.32u` | `0.3076p / 3.32u` |

## Detailed design

### 1. Single source of truth for region geometry (`ledare/layout/devices/mos.rs`)

Compute effective per-group and per-region dimensions **once** after dummy
insertion and diffusion-run classification (`diffusion_runs`), and pass that
same geometry to **both** `sketched(...)` and `drawn(...)`:

- **Per-region pad height (`region_pad_height`) vs per-group admission minimum
  (`group_min_width`):**
  - `region_pad_height(tech, dims, butted_limits, is_butted_run, is_tap_butting_end)`:
    - Start from `least = contact_column_width(dims.contact, dims.diff_ends)`
      (`360 nm` on `gf180mcuD`, `290 nm` on `sky130A`).
    - If `is_butted_run`: `least = least.max(limits.run)` (`420 nm` on
      `gf180mcuD`, `290 nm` on `sky130A`).
    - If `is_tap_butting_end` (the specific outer end region on bulk that
      physically butts a tap):
      `least = least.max(limits.tap_contacts).max(limits.edge)` (`420 nm` on
      `gf180mcuD`, `410 nm` on `sky130A`).
  - Let `run_pad_h = region_pad_height(..., is_tap_butting_end = false)` and
    `tap_pad_h = region_pad_height(..., is_tap_butting_end = true)`.
    - **Non-tap-butting regions** (internal finger-to-finger `shared`, shared
      between groups, shared-axis `axis_region`, and non-bulk outer `end`) draw
      and flare using **`run_pad_h`** (`effective_dimensions(..., run_pad_h)`).
    - **Tap-butting outer ends (`Butt`)** draw and flare using **`tap_pad_h`**
      (`width < tap_pad_h` flares that outer end and its abutted tap to
      `tap_pad_h`).
    - **Per-group admission threshold (`group_min_widths`):** Matches the
      pre-flare `mos::narrow_fingers` straight-width minimum identically
      (driving `building::newly_admitted`, while post-Step-1
      `mos::narrow_fingers` enforces `w < tech.width("diff")`):
      `group_min_width(k) = region_pad_height(..., is_butted_run, is_butted_end)`
      where
      `is_butted_end = (k == 0 && left_butted) || (k == last && right_butted)`.
  - Consequently, on any PDK where `limits.tap_contacts` or `limits.edge`
    exceeds `limits.run` (such as `sky130A`, `410 nm > 290 nm`):
    - In a direct `sky130A` `500 ~ 350 nm` mirrored butted row (bulk-facing
      `500 nm` outer ends, shared `350 nm` axis), every group satisfies
      `group_min_width` (`500 >= 410`, `350 >= 290`), so `newly_admitted` is
      `false` and zero regions flare.
    - In a direct `sky130A` single-group `350 nm` mirrored butted row
      (bulk-facing outer ends, shared `350 nm` axis), the group owns both a
      tap-butting outer end (`tap_pad_h = 410 nm > 350 nm`, so the outer end and
      tap flare to `410 nm` and `newly_admitted` is `true`) and internal /
      shared-axis regions (`run_pad_h = 290 nm <= 350 nm`, so internal regions
      and the shared `350 nm` axis stay straight at `350 nm` without leaking
      `410 nm` into them).
- **Effective `Dimensions` for non-tap-butting regions
  (`effective_dimensions(tech, least, dims, width, run_pad_h)`):**
  - When `width >= run_pad_h`: returns `dims` unchanged (guaranteeing
    bit-for-bit preservation of every straight region, including
    `matched_dimensions`'s larger `end` and `room` values, and keeping the
    shared `350 nm` axis straight in a direct `sky130A` single-group `350 nm`
    mirrored butted row).
  - When `width < run_pad_h`:
    - `neck = tech.drawn_space("poly", Some("diff"), least)?`
    - `g_to_c = dims.contact_to_gate.max(neck + dims.diff_sides)`
    - `end = dims.end.max(tech.snap_up(g_to_c + dims.contact + dims.diff_sides)?)`
      (never shrinks a larger `dims.end` reserved by `matched_dimensions` for
      matched straps or via room).
    - `even = 2 * tech.grid()`
    - `shared = ceil(dims.shared.max(2 * g_to_c + dims.contact), even)? * even`
      (rounded to `2 * grid` so centered contact columns stay on-grid).
    - Preserves `dims.strap_widths`, `dims.room`, `dims.diff_sides`, and
      `dims.diff_ends`.
- **Outer butted end (`Butt`):**
  - For a narrow outer end physically butting a tap (`width < tap_pad_h`):
    compute `neck` and `g_to_c` from `dims`
    (`dims.contact_to_gate.max(neck + dims.diff_sides)`),
    `butt_region = butt.region.max(tech.snap_up(g_to_c + dims.contact + butt.space)?)`
    (also preserving `butt_matched`'s `b.space + m.end - m.diff_sides` floor),
    flare the outer end's pad to `tap_pad_h`, and pass `tap_pad_h` to
    `butted_tap(...)` instead of `group.width`.
- **Consumers fed from effective dimensions (in both `sketched` and `drawn`):**
  - **`span`, `head_spacing`, `overhang`, `strap_overhang`, `GroupHead.x1`:**
    All read each group's non-tap-butting effective `Dimensions`
    (`effective_dimensions(..., run_pad_h).shared`) so head placement, head
    spacing, overhang, and final draw use the exact same internal gate-to-gate
    pitch.
  - **`head_contact_top` (`mos.rs:1371, 2608-2663`):** Preserve the exact
    existing calculation on all straight rows (sampling `&d` and `&m` without
    moving any straight row—including the `830 nm` `gf180mcuD` unmatched butted
    row where `70 nm` enclosure fits two contacts while `100 nm` fits one
    centered contact). Because `Widths::of` (`building.rs:99`) passes every
    group's finger width to `head_contact_top` even on a Case A-only row that
    emits zero flared pads (e.g., ordinary `gf180mcuD` `500 ~ 220 ~ 500 nm` with
    one finger per group, where calling `contact_column(..., 220, d)` would fail
    below `360 nm`), `head_contact_top` **always** clamps each sampled width to
    `width.max(ordinary_pad_h)`
    (`ordinary_pad_h = contact_column_width(d.contact, d.diff_ends)`, `360 nm`
    on `gf180mcuD`, `290 nm` on `sky130A`) before calling
    `contact_column(tech, 0, sample_w, d, "")`—a no-op on every previously valid
    straight row, where every width is already `>= ordinary_pad_h`—and
    additionally takes the max clearance (`below = below.max(...)`, which can
    only keep or lower the head, never move a straight row's head up) against
    each actually flared region's `(region_pad_h, strap_dims)`.
  - **`row.top` and S/D terminal edge:** Define S/D terminal `top` as
    `max(max(g.width) + endcap, max_active_y1, max_sd_strap_y1)`. For straight
    rows (and on `gf180mcuD` where `220 + 220 = 440 >= 420`),
    `max(g.width) + endcap` already dominates so straight rows do not move; on
    any future PDK where `pad_h` or its strap exceeds `w + endcap`, `row.top`
    clears the flared pad and strap cleanly.
  - **`/` breaks (`apart`) and `axis="gap"` clearance:** Because an outer flared
    end keeps its contact column at the exact same
    `dims.diff_sides + floor(contact, 2)` offset from the outer diffusion edge,
    `past(dims, layer)` and `apart(...)` preserve their edge-to-strap clearances
    unchanged (using each end group's effective `Dimensions`).
  - **`axis="shared"` mirrored assembly and joined gate heads
    (`building.rs:285-415`, `mos.rs:1613-1634, 1764-1771`):** Because
    `build_halves` draws the left and right halves independently, an unmarked
    boundary whose facing nets match on one half and differ on the other can put
    the axis-touching diffusion run in a butted run on only one half (even when
    both halves have bulk-facing outer ends as required by `check_butted_row`).
    On a newly supported flared row, this can cause two kinds of shared-axis
    collisions:
    - When the axis-facing group is narrow enough to flare in a butted run
      (`last.width < run_pad_h`, e.g., `385 nm < 420 nm` on `gf180mcuD`), the
      two halves would disagree on the central region (`640 nm` flared vs
      `520 nm` straight) and on internal pitches (`640 nm` vs `520 nm`, causing
      `mos.rs:1764-1771`'s joined head reflection to draw two misaligned cut
      arrays `15 nm` apart).
    - Even when the axis-facing group is straight (`last.width >= limits.run`,
      e.g., `830 nm` on `gf180mcuD`), a mixed-run mirrored butted row with
      bulk-facing outer ends and an unmarked first boundary sharing diffusion on
      only one half produces the same shared-axis collision—both when an
      off-axis group emits a flared pad (e.g., `385 385 ~ 830 nm`, whose
      `385 nm` bulk-facing outer end flares to `420 nm`) and when **no flared
      pad is emitted anywhere in the row** because the narrow finger sits
      between two Case A steps (e.g., `500 500 ~ 385 ~ 830 nm`, whose `500 nm`
      outer ends are straight and both `500 ~ 385` and `385 ~ 830` are Case A).
      In both rows, the ordinary half would emit `830 nm` shared-axis cuts at
      `y = 70–290` and `540–760 nm` while the butted half emits one centered cut
      at `y = 305–525 nm`. All three survive `unique(shapes)` at `x = 0`,
      leaving `15 nm` gaps against the `250 nm` minimum (`CO.2a`), and splitting
      gate heads does not resolve those source/drain cuts.
    - Moreover, even with equal horizontal spans, if the two halves compute
      different vertical clearances before unification (for example, when one
      half contains a matched non-axis group—e.g.,
      `left = [385 (matched), 385, 385]` vs
      `right = [385 (unmatched), 385, 385]` with a joined unmatched `385 nm`
      axis head—so the matched half's `120 nm` `m1` contact enclosure puts
      `left_head_contact_top` well below `right_head_contact_top` from `&d`'s
      `5`/`60 nm` `m1` enclosure, or on any future PDK where a flared region's
      contact sits lower than the ordinary sample), the two halves would emit
      vertically offset joined-head cut arrays that `unique` cannot deduplicate.
      Therefore, before calling `placed_halves` or `mos_row`, define
      `newly_admitted` using the exact per-group minimum `group_min_width`
      matching `mos::narrow_fingers` (`mos.rs:570-605`): whether **either half
      contains any group `k` with `g.width < group_min_width(k)`** (i.e., any
      row that would have been refused by the pre-proposal straight-width checks
      at `mos.rs:570-605` and `mos.rs:1323-1336`—covering flared-axis rows,
      flared-off-axis rows such as `385 385 ~ 830 nm`, Case A-only rows such as
      `500 500 ~ 385 ~ 830 nm`, and direct `sky130A` single-group `350 nm`
      tap-butting rows, while remaining `false` for every previously valid
      straight row, including mixed-run `830 830 ~ 500 nm` on `gf180mcuD`
      \[bulk-facing outer ends, unmarked first boundary sharing on only one
      half\] and direct `500 ~ 350 nm` on `sky130A` where the `500 nm`
      tap-butting outer end satisfies `410 nm` and the `350 nm` shared-axis
      group satisfies the `290 nm` run minimum):
    1. **Scoped `axis_butted` and `axis_matched` propagation:** Whenever
       `axis == "shared"` AND `newly_admitted` is true (preserving every
       previously valid all-straight mirrored row such as mixed-run
       `830 830 ~ 500 nm` bit-for-bit, keeping the ordinary half's middle
       `830 nm` 2-contact column untouched), `build_halves` computes
       `axis_butted = left_last_in_butted_run || right_last_in_butted_run` and
       `axis_matched = last.matched || image_last.matched`, propagates
       `axis_butted` to **both** halves' entire axis-touching diffusion run (via
       `RowOptions`), and uses the agreed `axis_matched` and `axis_butted` for
       the central shared-axis region (`axis_region`, `head_spacing` when
       `!options.join`, and `sd(...)` at `mos.rs:1613-1634`). Both halves'
       axis-touching runs then share the same butted classification (`pad_h`,
       internal pitches, and `CO.5a`/`CO.5b` enclosure across the shared active
       island), and both halves emit identical symmetric central `base`,
       optional `pad`, `contact`, and `strap` shapes centered at `x = 0` after
       shifting by `-half.end` (including straight axis groups such as `830 nm`
       in `385 385 ~ 830 nm` and `500 500 ~ 385 ~ 830 nm`, where both halves
       emit the single centered `y = 305–525 nm` cut and `unique(shapes)`
       deduplicates it cleanly).
    2. **Unified joined-head geometry (horizontal and vertical):** When
       `options.join` is true and `newly_admitted` is true, `build_halves`
       computes one shared
       `head_contact_top = left_head_contact_top.min(right_head_contact_top)`
       (the stricter/lower clearance of the two halves) and passes it to both
       halves via `RowOptions`, AND verifies that the **full** reflected
       joined-head geometry (horizontal span to axis, `head_contact_top`,
       `head.matched`, and `head_cuts`) agrees on both halves. When it agrees
       (both on equal-height mixed-run 3-group `385 nm` rows and on
       unequal-height rows unified to `min(left, right)` such as an
       asymmetric-matched `385 nm` row), both halves emit the exact same joined
       head and `unique(shapes)` deduplicates it cleanly; if any property still
       disagrees (e.g., asymmetric partner widths or matchedness inside a
       multi-group head run), `build_halves` sets `join = false` so each half
       draws its own separate head spaced by `head_spacing` across the axis.
    3. Update `building.rs:385` to `left.active.y1.max(right.active.y1)` so
       `Row.active` is symmetric even if halves differ in height.

### 2. Emitted diffusion representation and `finish` / sign-off contracts

Emit flared diffusion rectangles with their explicit `net` directly (rather than
relying on `regions_diff` inferring nets from contact overlap, which would fail
on disjoint outer necks or on a future PDK with `w <= diff_ends`), while
recording their bounding rectangles in `active` for `Row.active`:

1. **Equal-width contacted shared region (`x0..x1`, width `w < pad_h`):**
   - Continuous base `Rect(x0, 0, x1, w)` touching **both** adjacent gates,
   - Plus flared pad `Rect(x0 + neck, 0, x1 - neck, pad_h)` centered over the
     contact column.
   - **Checker contract:** `finish::undummied` (`techniques.rs:419`) requires a
     single `diff` rectangle touching both the innermost dummy channel and the
     live end channel; the continuous base satisfies this directly without
     weakening `undummied`.
2. **Unequal-width contacted shared region (`x0..x1`, `left != right`, marked
   `~` or `.`):**
   - Let `w_min = min(left, right)`, `w_max = max(left, right)`, and let
     `base_dims` be the region's **pre-flare** `Dimensions` from
     `dims(region_matched, Some(index))` (`&d`, `&m`, `&bd`, or `&bm` before
     applying `effective_dimensions`).
   - **Case A (`w_max >= pad_h`, e.g. `220 ~ 500 nm`, `220 ~ 700 nm`,
     `220 ~ 830 nm`, or `385 ~ 830 nm`):** Existing `stepped(...)` with
     `base_dims` computes the exact same `[wide, narrow]` geometry
     (`length = spacing.max(step_room(tech, least, base_dims))`; the wider side
     holds the contact column) so straight stepped rows do not move.
     - **Direct net assignment when the cut misses `narrow` (`mos.rs:2864`):**
       When `w_min` lies entirely below `wide`'s centered cut (e.g.,
       `220 ~ 830 nm` butted where the single cut is `y = 305–525 nm`, or
       `220 ~ 700 nm` ordinary where the single cut is `y = 240–460 nm`),
       `narrow` (`y = 0..220 nm`) overlaps no contact and is not a bare join, so
       sending it through `regions_diff` would fail with
       `diffusion region … has nets {}`. Whenever `w_min < pad_h` (or `narrow`
       misses the cut), emit both Case A rectangles (`wide` and `narrow`) with
       their known shared `net` directly (while keeping their bounds in `active`
       for `Row.active`), preserving the exact `[wide, narrow]` geometry.
     - **`contact_coverage` note (`contact_coverage.rs:291-303`):** Because
       `stepped(...)` and `contact_coverage.rs` are kept unchanged, Case A steps
       inherit the exact same `contact_coverage` guideline behavior
       (`estimated_contact_coverage`, `305 nm` limit on `gf180mcuD`) as existing
       straight steps:
       - On `220 ~ 830 nm` (butted), `narrow` (`0–220 nm`) misses the single
         centered cut (`305–525 nm`) and joins `wide` (`0–305 nm` below the cut)
         at their overlap midpoint `y = 110 nm`, splitting `wide`'s `0–305 nm`
         stretch into `110 nm` and `195 nm`; the longest path in that component
         is
         `(wide, 305) -> (wide, 110) [195 nm] -> (narrow, 110) -> (narrow, 0)`
         (`110 nm`) = `305 nm` (`ratio = 1.0`, within the `305 nm` limit).
       - On `385 ~ 830 nm` (butted), the single cut starts at `y = 305 nm`,
         above the `y = 192.5 nm` overlap midpoint, so the coverage graph joins
         the two rectangles at `y = 192.5 nm` and reports `385 nm > 305 nm`
         (`ratio > 1.0`) between their `y = 0` endpoints (just as existing
         straight `420 ~ 830 nm` butted reports `420 nm`).
       - Stepping into a 2-cut wide finger (`385 ~ 890 nm` butted, bottom cut at
         `y = 100–320 nm` containing `y = 192.5 nm`) stays within the limit
         (`ratio <= 1.0`).
       - Existing straight-step geometry and `contact_coverage` goldens are
         preserved; blocks encountering an over-limit guideline on a single-cut
         wide partner either widen the partner to a 2-cut width (`>= 890 nm`
         butted) or decline the guideline.
     - **`matched_cuts` and `matching` traversal:** When the narrow finger is
       matched and its wider Case A neighbor is unmatched (so `narrow` misses
       `wide`'s cut, as on `220 ~ 700 nm` ordinary or `220 ~ 830 nm` butted),
       both `matched_cuts::finger_lands` and `matching_measures::contact_places`
       reach `wide`'s contact through same-net `"diff"` connectivity as detailed
       in the checker contracts below.
   - **Case B (`w_max < pad_h`, e.g. `220 ~ 300 nm` or `300 ~ 220 nm`):**
     Combine all four constraints explicitly using `base_dims` for the step
     extension and `flared_shared` (from
     `effective_dimensions(..., base_dims, ...)`) for the flared contact pitch:
     - `even = 2 * tech.grid()`
     - `step_len = ceil(tech.relaxed_step_end(base_dims.end, least)? + neck, even)? * even`
       (using pre-flare `base_dims.end`: for ordinary unmatched `gf180mcuD`,
       `base_dims.end = 440 nm`, giving `relaxed_step_end = 485 nm` default /
       `440 nm` under `least_spaces(layers="diff")`, so `step_len = 600 nm`
       default, `590 nm` under `least_spaces(layers="poly")`, `550 nm` under
       `least_spaces(layers="diff")`, and `540 nm` under both; for butted
       unmatched, `base_dims = &bd` with `bd.end = 470 nm`; for matched,
       `base_dims = &m` or `&bm`),
     - `length = spacing.max(flared_shared).max(step_len)` (retains
       `head_spacing`, symmetric flare contact clearance `g_to_c` on both sides,
       and `step_len`),
     - Contact column centered at `x0 + length / 2` (on-grid because `length` is
       a multiple of `2 * grid`),
     - Emit three rectangles with the region's `net`:
       1. `base = Rect(x0, 0, x0 + length, w_min)` (continuous gate-to-gate),
       2. `wide_step`: `Rect(x0, 0, x0 + length - neck, w_max)` if
          `left > right`, else `Rect(x0 + neck, 0, x0 + length, w_max)`,
       3. `pad = Rect(x0 + neck, 0, x0 + length - neck, pad_h)`.
     - **Checker contract:** In `finish::unmarked_sharing`
       (`techniques.rs:775-802`), the `(w_min..w_max)` strip runs continuously
       from the wider gate for
       `reach = length - neck >= relaxed_step_end >= base_dims.end`, and stops
       `width(&beyond) - reach = neck >= space("poly", "diff")` from the
       narrower gate, in both orientations (`left < right` and `left > right`),
       for both `~` and `.`, and under default, `least_spaces(layers="poly")`,
       and `least_spaces(layers="diff")`.
3. **Outer end region (left end `x0..x1` with gate at `x1`, or right end
   `x0..x1` with gate at `x0`, width `w < pad_h`):**
   - Emit two **overlapping** rectangles with the region's `net` (matching the
     equal-width shared region representation):
     - Continuous base `base = Rect(x0, 0, x1, w)` spanning from the outer edge
       to the gate (touching the gate channel AND overlapping the contact on
       `gf180mcuD`, where `w >= 220 nm > diff_ends`),
     - Plus flared pad `pad = Rect(x0, 0, x1 - neck, pad_h)` (left end) or
       `pad = Rect(x0 + neck, 0, x1, pad_h)` (right end).
   - **Checker and placement contracts:**
     - **`finish::unbutted` (`techniques.rs:537-581`):** Because both `base` and
       `pad` share the outer `x` coordinate (`left_x0` on the left end,
       `right_x1` on the right end), update `unbutted` from checking a single
       shape identity (`region.id == end.id`) to identifying outer-end shapes by
       the band's outermost edges (`left_x0 = min(r.x0)` and
       `right_x1 = max(r.x1)`): all `diff` shapes on that outer edge belong to
       the outer end (and a tap touching any edge strictly inside,
       `r.x0 > left_x0` or `r.x1 < right_x1`, is still refused). Straight rows
       have one rectangle per outer end and behave identically.
     - **`devices/fingers.rs:1580` (`run`) and `signoff/butted_taps`
       (`butted_taps.rs:1214`):** `base` spans `x0..x1` at `0..w` directly, so
       `Finger.diffusion` reaches the outer edge and `butted_taps` attributes
       the outer butted tap to the live device, including across `dummies > 0`.
     - **`signoff/contact_coverage` (`contact_coverage.rs:156-303`):** On
       equal-width flared regions, Case B flared steps (`w_max < pad_h`), and
       2-cut Case A steps (e.g., `385 ~ 890 nm` butted), `base` touches the gate
       (`along_y = true`) AND overlaps the contact (on `gf180mcuD`,
       `220 nm > 100 nm >= 70 nm`), so `spans_of` marks
       `[diff_ends, min(w, diff_ends + contact)]` covered on `base` (leaving
       uncovered tails of at most `100 nm` at `y = 0` and `95 nm` at `y = w`,
       well below `gf180mcuD`'s `305 nm` estimate—including at the `355 nm`
       ordinary and `415 nm` butted boundaries!) and marks the overlap midpoint
       reached on both `base` and `pad`, producing **zero over-limit findings**
       (`ratio <= 1.0` on every diffusion item; note that `gf180mcuD`'s
       `estimated_contact_coverage` report emits findings for passing nets too,
       see `contact_coverage_fixtures_test.rs:300-312`). On Case A butted steps
       into a single-cut wide finger (`220 ~ 830 nm` -> `305 nm`, `ratio = 1.0`;
       `385 ~ 830 nm` -> `385 nm`, `ratio > 1.0`, matching straight
       `420 ~ 830 nm` butted), `stepped(...)` and `contact_coverage.rs` remain
       unchanged so straight-step behavior and existing goldens are preserved.
       *(Note: on any future PDK where `min_finger_width_nm <= diff_ends` so
       `base` would not overlap the contact, contact coverage, matching, and
       matched-cuts would need explicit multi-rect traversal; assert
       `w > diff_ends` where relied upon or extend those readers when onboarding
       such a PDK.)*
     - **`signoff/matching` (`matching_measures.rs:364, 987-1033`,
       `cell.rs:495`) and `signoff/matched_cuts` (`matched_cuts.rs:143-248`):**
       On equal-width flared regions, outer ends, and Case B flared steps,
       `base` both touches the channel (`on_side` /
       `r.touches(c) && !r.overlaps(c)`) AND overlaps the contact on `gf180mcuD`
       (`w >= 220 nm > diff_ends`). However, on a Case A step where a
       **matched** narrow finger shares diffusion with an **unmatched** wider
       neighbor whose cut sits entirely above `w_min` (e.g., `220 ~ 700 nm`
       ordinary with cut at `y = 240–460 nm`, or `220 ~ 830 nm` butted with cut
       at `y = 305–525 nm`), the matched finger's channel touches only `narrow`,
       so both checks must reach `wide`'s contact through same-net diffusion:
       - In `matched_cuts.rs` (`finger_lands:143-194`, `cuts:244-255`), for each
         channel-adjacent non-empty-net `"diff"` rectangle `r`
         (`r.touches(c) && !r.overlaps(c)`), first check whether `r` directly
         overlaps any **same-net** cut on a `cut_layer` whose `below` contains
         `"diff"` (using the exact same `nets.of(layers, &cut_layer.name, net)`
         and `c.overlaps(rect)` predicate as `cuts` at lines `248–254`). **Only
         when `r` directly overlaps zero same-net cuts**, expand `r` to its
         connected same-net `"diff"` piece via
         `cut_connections::pieces(&diff_rects, &diff_nets)`—mirroring `"poly"`
         at lines `146–154`. Because channels carry `net == ""` and butted taps
         are drawn on `"tap"` (`mos.rs:992`), same-net `"diff"` pieces stay
         strictly inside each source/drain diffusion island (never crossing a
         gate channel or pulling in a tap). Every existing straight row—
         including `420 ~ 1500 nm`, whether only the narrow finger is matched or
         both fingers are matched with narrow sorting first (where `narrow`
         already overlaps the bottom cut)—retains its exact cut sets, owners,
         and per-cut judgements bit-for-bit, genuinely uncontacted bare
         diffusion still finds zero cuts, and matched narrow Case A fingers
         (`220 ~ 700 nm` ordinary, `220 ~ 830 nm` butted—plus any future PDK
         with `w <= diff_ends`) reach `wide`'s shared cut and check its matched
         enclosure.
       - In `matching` (`cell.rs:495`, `matching_measures.rs:364, 987-1033`),
         carry each non-empty-net `"diff"` shape's net ID on
         `Measured.diffusion` (channels with `net == ""` and taps on `"tap"` are
         already excluded). In `contact_places`, first collect contacts
         overlapping channel-adjacent `regions` as today; **only when
         `on.is_empty()`**, expand `regions` to their connected same-net
         diffusion components before collecting overlapping contacts. Existing
         straight stepped rows (such as `420 ~ 1500 nm`, where `narrow` already
         overlaps the bottom cut) are preserved bit-for-bit, genuinely
         uncontacted bare regions stay at `0` contacts, and matched narrow Case
         A fingers (`220 ~ 700 nm` ordinary, `220 ~ 830 nm` butted—as well as
         any future PDK with `w <= diff_ends`) find the shared contact
         (`count = 1`, exact `offset`, `widest`, and `gaps`).
     - **Unrouted (untaken) outer contact `M1` minimum area (`untaken_pads`,
       `mos.rs:2449-2475`):** On `gf180mcuD`, `M1.3` minimum area is
       `144,400 nm²`, while neither `base` (`470 * 220 = 103,400 nm²`) nor `pad`
       (`360 * 360 = 129,600 nm²`) alone holds `144,400 nm²`. To preserve the
       existing straight-step contract
       ([rows.md](../../internal/decisions/rows.md#rows), where a straight `~`
       step's search stays strictly inside the wide-side rectangle alone), keep
       `untaken_pads`'s single-rectangle lookup unchanged for all straight
       regions (including straight `~` steps), and **only for flared regions**
       pass the flared region's explicit bounding box `Rect(x0, 0, x1, pad_h)`
       from `mos_row` (`470 * 360 = 169,200 nm²` default,
       `460 * 360 = 165,600 nm²` tight, `580 * 360 = 208,800 nm²` shared). That
       satisfies `M1.3` within the row's own diffusion span while keeping
       `clear(&candidate)` enforcing `M1.2a` and leaving every straight row and
       straight `~` step untouched.
     - `signoff/electromigration` (`network.rs:419`) joins overlapping same-net
       `base`, `pad`, and `tap` rectangles into one connected region so current
       from both necks routes through the contacted pad.

### 3. `.` (`KEEP`), bare uncontacted joins, and width diagnostics

- **`.` (`KEEP`) forces a contact** (`mos.rs:1163-1198`), including at a series
  node that planning would otherwise leave uncontacted. A region marked `.` is
  therefore contacted and flares when `w < pad_h` (using the equal-width or
  unequal-width rules above).
- **Bare (uncontacted) joins** are chosen by planning (`joins`) for eligible
  same-width, non-dummy boundaries not marked `.` or `/`, retaining the
  head-placement solved length (`placed.lengths`, at least
  `source_drain.uncontacted_nm`, and longer if heads need room). Because a bare
  join has no contact, it does **not** flare—it stays straight at `width` and
  preserves its `bare` record for contact-coverage sign-off
  (`ledare/signoff/cells/cells.rs:1079`).
- **Actionable width-diagnostic rule (placement and direct `mos_row`):**
  - Schematic construction (`ledare/pdk/pdk_classes.rs:247`) continues to
    enforce each device class's `min_finger_width_nm` (`220 nm` core and
    `300 nm` thick-oxide on `gf180mcuD`; `420 nm` on `sky130A`). At the row
    drawer layer (`mos::narrow_fingers` and `mos_row`, including direct callers
    that bypass schematic class validation), a finger of width `w` is accepted
    for flaring whenever `w >= tech.width("diff")?` (`220 nm` `DF.1a` on
    `gf180mcuD`, `150 nm` on `sky130A`) and the PDK provides the contact,
    `diff`-over-`contact`, and `poly`-to-`diff` rules (plus `butted` rules when
    `butted=True`). Thus direct `mos_row` calls can never emit a neck narrower
    than the PDK's minimum `diff` width (e.g., `215 nm` on `gf180mcuD` is
    refused), while device-class minima above `tech.width("diff")` remain the
    caller's / schematic layer's responsibility (`pdk_classes.rs:247`).
  - Both `mos::narrow_fingers` (called by `native.rs:3213`) and the draw-time
    width checks in `mos_row` (`mos.rs:1323-1336`) and `butted_tap`
    (`mos.rs:940-954`) stop refusing narrow widths that flare to `pad_h`
    (`220–355 nm` ordinary and `220–415 nm` butted on `gf180mcuD`).
  - `mos::check_butted_row` (refusing `butted=True` on PDKs without `butted`
    rules or rows with no outer end on bulk), below-`min_diff_width` /
    non-positive width refusal (`w < tech.width("diff")`), and the
    `FrameProblems` structured multi-frame diagnostic plumbing from #307 stay
    intact.
  - Existing width-refusal fixtures (`native_tests.rs`, `frames_tests.rs`,
    `devices_tests.rs`) are updated to test flaring at `220–355 nm` /
    `220–415 nm` and keep `FrameProblems` / `narrow_fingers` coverage using
    widths below `tech.width("diff")` (e.g. `215 nm` on `gf180mcuD` or
    non-positive width) or missing contact rules. Both StrongARM size-variant
    goldens (`strongarm_size_variants_golden.txtpb` and
    `strongarm_four_tracks_size_variants_golden.txtpb`, entry
    `gf180mcuD reset fingers+1` where `MD7`/`MD8` have `250 nm` fingers) will
    intentionally update in Step 1 because row placement now accepts those
    narrow fingers; no existing repo block's GDS moves.

### 4. Stacking, tap distance, and sign-off consumers

- **`stacking.rs`:** `drawn_reach` and wells read `Row.extent()`
  (`active ∪ butts`); `run_band`, `active_gap`, and `pplus_spans`/`pplus_cuts`
  read `Row.active` (`0..pad_h`) and actual `head_contacts`. Existing adjacency
  rules (`checking.rs:812`) already forbid neighboring butted rows and
  same-implant neighbors beside a butted row.
- **`taps.rs`:** Tap-distance placement measures `Row.active` (the bounding box
  `0..pad_h`), which is conservative by at most `pad_h - w` at the neck corners.
  Keep that conservative bound explicit and test a guard ring near the
  tap-distance limit, a flipped (`sd="down"`) row, and a legal opposite-implant
  neighbor.
- **`signoff/matching` and `signoff/electromigration`:** Qualify matched contact
  positions and diffusion lengths on narrow matched rows, and verify EM merges
  touching/overlapping flared rectangles into one region carrying current from
  both necks.

### 5. PDK descriptor & pre-layout netlister (`DeviceClass.flared_source_drain` + `spice_writer.rs`)

`SourceDrain` in `ledare/pdk/pdk.proto` is already the deliberate descriptor
bridge (`shared_nm`, `end_nm` in `gf180mcuD.txtpb:154-162` and
`sky130A.txtpb:131-144`) that keeps `ledare/toolbox/ngspice` independent of
`ledare/layout` while `ledare/layout/source_drain_test.py` holds those fields
equal to `mos.dimensions(Tech(pdk), length)` (an explicit, test-enforced
exception to the general derived-figure rule in
[pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md#pdks)). Because
different device classes on the same PDK have different poly-to-diffusion
clearance rules (`PL.5a` for unrelated COMP/guard rings and `PL.5b` for related
COMP both require `100 nm` for LV `core` vs `300 nm` for MV `thick_oxide` on
`gf180mcuD`, where thick-oxide flared row qualification is deferred), attach the
optional default unbutted flared geometry **per `DeviceClass`** rather than
globally on `SourceDrain`:

```protobuf
message DeviceClass {
  string name = 1;
  string description = 2;
  ledare.Quantity nominal_supply = 3 [(ledare.dimension) = "V"];

  MosfetCell nmos = 4;
  MosfetCell pmos = 5;
  // Default unbutted flared ("dog-bone") geometry for fingers narrower than
  // `width_nm` in this device class. Omitted (or all-zero) when the class has
  // no qualified flared-contact row geometry (e.g., sky130A, or gf180mcuD
  // thick_oxide while PL.5a_MV/PL.5b_MV row qualification is deferred).
  FlaredSourceDrain flared_source_drain = 6;
}

message FlaredSourceDrain {
  // Either all four are 0 (no flare) or all four are positive with
  // `end_nm > neck_nm` and `shared_nm > 2 * neck_nm`.
  int64 width_nm = 1;
  int64 neck_nm = 2;
  int64 end_nm = 3;
  int64 shared_nm = 4;
}
```

- **Values:**
  - `gf180mcuD`: `device_classes` `"core"` (`nfet_03v3`, `pfet_03v3`) sets
    `flared_source_drain { width_nm: 360 neck_nm: 110 end_nm: 470 shared_nm: 580 }`.
    `device_classes` `"thick_oxide"` (`nfet_06v0`, `pfet_06v0`) omits
    `flared_source_drain` so a legal `300 nm` `nfet_06v0` or `pfet_06v0` stays
    on the straight `SourceDrain` formula instead of inheriting core's `110 nm`
    neck while `PL.5a_MV`/`PL.5b_MV` thick-oxide row qualification is deferred.
    When `thick_oxide` is later qualified, it populates its own
    `flared_source_drain` on `device_classes` `"thick_oxide"` without a schema
    change.
  - `sky130A`: omitted on all device classes.
- **Validation:** `source_drain(m, geometry, flared)` in `spice_writer.rs` (and
  `source_drain_test.py` / `pdk_files_test.py`) accepts `None` / all-zero or a
  complete, geometrically consistent positive set (`width_nm > 0`,
  `neck_nm > 0`, `end_nm > neck_nm`, `shared_nm > 2 * neck_nm`), and rejects
  partial or inconsistent sets.
- **Pre-layout calculation (`spice_writer.rs`):**
  - `mosfet_line` (`spice_writer.rs:326`, also called by `finger_lines` at
    `:427`) resolves `m.cell` against `pdk.device_classes`
    (`c.nmos.cell == m.cell || c.pmos.cell == m.cell`) and passes that class's
    optional `flared_source_drain` to
    `source_drain(m, &pdk.source_drain, flared)`.
  - Applies the canonical default unbutted flared formula only when `flared` is
    present/non-zero AND `width < flared.width_nm`. Devices whose class omits
    `flared_source_drain` (e.g., `nfet_06v0`/`pfet_06v0` at `300 nm`) stay on
    the straight `SourceDrain` formula.
  - Preserves `gates = m.fingers * m.multiplier`, the existing odd/even region
    allocation (including `gates == 0 -> (0, 0, 0, 1)` and
    `gates < 0 -> zeros`), and `mosfet_line`'s existing `share` normalization,
    non-positive `share` rejection, and half-to-even rounding.
  - Leaves `nrd`/`nrs` and `sa`/`sb` on the extracted path (qualified separately
    in Step 3).
- **Test oracle:** `source_drain_test.py` checks `core.flared_source_drain`
  against `mos.rs`'s default unbutted dog-bone geometry on every PDK and asserts
  that `thick_oxide.flared_source_drain` is unset on `gf180mcuD` (and all
  classes unset on `sky130A`). `spice_writer_tests.rs` adds a narrow `300 nm`
  `nfet_06v0`/`pfet_06v0` thick-oxide regression verifying it uses straight
  `SourceDrain` geometry alongside core `220–355 nm` flared and `sky130A`
  straight `420 nm` checks. `check_test.py` compares summed junctions **by net**
  using the existing `_junctions` helper (deltas `1e-4` area, `5e-3`
  perimeter)—because Magic can swap source and drain on individual cards and
  both PDKs' Netgen setups discard `ad`/`as`/`pd`/`ps`
  ([rows.md](../../internal/decisions/rows.md#rows))—and limits parity
  assertions to canonical unbutted default-spacing single-device core layouts
  (butted, split, stepped, dummy-adjacent, and `least_spaces` layouts can
  legitimately differ from the pre-layout default estimate, tracked in #317).

## Steps

1. **Step 1 — Native geometry, `finish`, and unit tests:** Implement
   single-source effective flared dimensions in `mos.rs` and `rows` (ordinary
   and `butted=True`, matched groups, `dummies > 0` with `butted=True` and odd
   single-side butts, `axis="shared"` propagating `axis_butted` and
   `axis_matched` across any newly admitted mirrored row's axis-touching run
   (including Case A-only rows) with unified joined-head geometry and
   `axis="gap"`, flipped `sd="down"`, unequal-width `~` and `.` joins in both
   orientations under default / `least_spaces(layers="poly")` /
   `least_spaces(layers="diff")`, bare uncontacted joins, `head_contact_top`
   preserving straight rows, `head_spacing`, `row.top`, flared-only
   `untaken_pads` growth box preserving straight stepped rows,
   `finish::unbutted` outer-edge `x0`/`x1` check, `matched_cuts::finger_lands`
   zero-direct-cut same-net `"diff"` fallback,
   `matching_measures::contact_places` `on.is_empty()` same-net diffusion
   fallback, and `mos::narrow_fingers` enforcing `w >= tech.width("diff")`).
   Update width-refusal fixtures and the two StrongARM size-variant goldens;
   verify zero existing repo block GDS changes. Add unit tests in
   `devices_tests.rs`, `native_tests.rs`, `building_tests.rs`,
   `frames_tests.rs`, `techniques_tests.rs`, `matched_cuts_tests.rs`, and
   `matching_measures_tests.rs` (covering `undummied`, `unbutted`,
   `unmarked_sharing`, Case A steps where `narrow` misses the wide cut
   (`220 ~ 830 nm` butted and `220 ~ 700 nm` ordinary, verifying direct net
   assignment on both `[wide, narrow]` rectangles without `regions_diff`
   failing, shared-cut ownership and deliberate under-enclosure detection in
   `matched_cuts`, and exact `matching` values on default-spacing fixtures with
   one `280 nm`-long finger per group and shared gate net (no added
   `head_spacing` constraint)—`count = 1`, `offset = 240 nm` ordinary / `305 nm`
   butted, `widest = 220 nm`, and nearest = farthest gate-to-cut distance
   `225 nm` ordinary / `260 nm` butted—when the `220 nm` device is matched and
   the wider neighbor is unmatched), an untaken outer contact on `220 nm`
   `gf180mcuD`, a straight `420 ~ 1500 nm` `untaken_pads`, `matching`, and
   `matched_cuts` preservation regression (both narrow-only matched and
   both-matched with narrow sorting first), an equal-height mixed-run 3-finger
   `385 nm` `axis="shared"` row with joined gate head (including an isolated
   ordinary `385 nm` middle group on one half, built via an unmarked asymmetric
   net boundary and bulk-facing outer ends on both halves, where both halves
   already share the ordinary `385 nm` `y = 80 nm` clearance sample), a separate
   unequal-height `head_contact_top` unification test
   (`left = [385 (matched), 385, 385]` vs `right = [385 (unmatched), 385, 385]`
   with joined unmatched `385 nm` axis head, asserting
   `left_head_contact_top < right_head_contact_top` before unification and a
   single deduplicated joined head at `left_head_contact_top` after
   unification), mixed-run newly admitted rows with a straight shared axis (both
   `385 385 ~ 830 nm` and the Case A-only `500 500 ~ 385 ~ 830 nm` with
   bulk-facing outer ends and an unmarked first boundary sharing on only one
   half, verifying a single deduplicated centered `830 nm` shared-axis cut at
   `y = 305–525 nm`), a straight mirrored `830 830 ~ 500 nm` mixed-run
   regression (bulk-facing outer ends, unmarked first boundary sharing diffusion
   on only one half, asserting `newly_admitted == false` and that the ordinary
   half's middle `830 nm` group keeps its 2-contact column unchanged), an
   ordinary Case A-only `500 ~ 220 ~ 500 nm` row (one finger per group, zero
   flared pads emitted, verifying `head_contact_top` clamps `220 nm` to `360 nm`
   and draws cleanly without rejecting `220 < 360`), two direct `sky130A` Rust
   geometry regressions (`devices_tests.rs` / `building_tests.rs`, kept in Step
   1 only because `350 nm` is below `sky130A`'s `420 nm` `difftap.2` channel
   minimum) where `limits.tap_contacts = 410 nm` exceeds `limits.run = 290 nm`
   (`500 ~ 350 nm` asserting `newly_admitted == false` and zero flaring; and
   single-group `350 nm` with bulk-facing outer ends asserting the tap-butting
   outer end flares to `410 nm` while internal/shared-axis regions stay straight
   at `350 nm`), and the `830 nm` `gf180mcuD` straight butted `head_contact_top`
   boundary).
2. **Step 2 — Descriptor `DeviceClass.flared_source_drain` and pre-layout
   `spice_writer.rs`:** Add `FlaredSourceDrain` on `DeviceClass` in `pdk.proto`
   and populate it on `gf180mcuD.txtpb`'s `core` class only (leaving
   `thick_oxide` and all `sky130A` classes unset); implement class-scoped flared
   area/perimeter and partial/inconsistent field rejection in `spice_writer.rs`;
   and extend `spice_writer_tests.rs` and `source_drain_test.py` (including a
   narrow `300 nm` `nfet_06v0`/`pfet_06v0` `thick_oxide` straight-estimate
   regression alongside core `220–355 nm` flared and `sky130A` straight `420 nm`
   checks).
3. **Step 3 — Routed DRC, extraction, LVS, and sign-off qualification:** Extend
   `rows_check_test.py`, `check_test.py`, and sign-off fixture tests on
   `gf180mcuD` (plus legal straight `420 nm` NMOS/PMOS ordinary and butted
   guards on `sky130A`—the sub-`420 nm` direct `sky130A` `350 nm` cases stay in
   Step 1 Rust geometry tests since `350 nm` violates `sky130A` `difftap.2`—and
   straight `420 ~ 1500 nm` stepped `matching` and `matched_cuts` preservation
   regressions) covering:
   - Boundary widths (`220, 225, 300, 355, 360, 415, 420 nm`), NMOS and PMOS,
     ordinary and `butted=True`, odd multi-finger and left-only/right-only
     butts, `dummies > 0` + `butted=True` + `matched=True`, mixed-run 3-finger
     `385 nm` `axis="shared"` with joined gate head, mixed-run newly admitted
     straight-axis rows (`385 385 ~ 830 nm` and Case A-only
     `500 500 ~ 385 ~ 830 nm`, mandatory DRC clean in `rows_check_test.py` with
     the deduplicated centered `830 nm` shared-axis cut at `y = 305–525 nm`),
     untaken outer contact (`M1.3`), `~` and `.` stepped joins (including
     `220 ~ 830 nm` butted, `220 ~ 700 nm` ordinary, and `385 ~ 890 nm` butted),
     bare uncontacted joins, `least_spaces`, `sd="down"`, opposite-implant
     neighbors, and a guard ring near the tap-distance limit.
   - Explicit mandatory DRC + guideline checks, `finish`, Netgen LVS,
     `_junctions` schematic-vs-extracted parity on canonical unbutted layouts,
     extracted `nrd`/`nrs` and `sa`/`sb` sanity checks, and finished-cell
     sign-off fixtures for `u_shaped_diffusion` (`SH.6` exact item/count,
     including generated dummy items `"dummy1"`, etc. with `devices = []`),
     `butted_taps` (including dummy-bridged attribution to the live device),
     `contact_coverage` (explicitly asserting zero over-limit findings,
     `ratio <= 1.0`, at the `355 nm` ordinary and `415 nm` butted equal-width
     boundaries, on Case B flared steps such as `220 ~ 300 nm`, on 2-cut Case A
     steps such as `385 ~ 890 nm` butted, and on `220 ~ 830 nm` butted at
     `305 nm` / `ratio = 1.0`, while explicitly asserting the expected
     `385 nm > 305 nm` / `ratio > 1.0` `estimated_contact_coverage` guideline
     finding at the off-axis `385 ~ 830 nm` butted step of the
     `385 385 ~ 830 nm` mixed-run fixture, matching unchanged straight
     `420 ~ 830 nm` butted step behavior), `matching` (asserting exact contact
     counts, offsets, uncovered gate spans, and gate-to-cut distances on flared
     outer ends and on default-spacing fixtures with one `280 nm`-long finger
     per group and shared gate net—no added `head_spacing` constraint—for a
     matched `220 nm` device sharing a Case A step with an unmatched `700 nm`
     ordinary \[`count = 1`, `offset = 240 nm`, `widest = 220 nm`, nearest =
     farthest gate-to-cut gap `225 nm`\] or `830 nm` butted \[`count = 1`,
     `offset = 305 nm`, `widest = 220 nm`, nearest = farthest gate-to-cut gap
     `260 nm`\] neighbor, plus unchanged straight `420 ~ 1500 nm` stepped
     behavior), `matched_cuts` (asserting outer contact ownership and shared-cut
     ownership on matched `220 ~ 700 nm` ordinary / `220 ~ 830 nm` butted steps
     where the wider neighbor is unmatched, negative fixtures with deliberate
     under-enclosure at both the outer contact and that shared Case A cut, and
     unchanged cut sets and owners on straight `420 ~ 1500 nm`—both when only
     `420 nm` is matched and when both are matched with `420 nm` sorting first),
     and `electromigration`.
   - A `manual` qualification target running the exhaustive 5 nm grid sweep
     (`220–355 nm` ordinary, `220–415 nm` butted) through production rows +
     sign-off DRC/LVS.
4. **Step 4 — Decisions and user docs:** Record the durable rules in
   `docs/internal/decisions/rows.md`,
   `docs/internal/decisions/pdks_and_tools.md`, and
   `docs/internal/decisions/signoff.md`, and update user-facing row/width
   documentation in `docs/`.
