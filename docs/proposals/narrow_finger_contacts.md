<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: flared ("dog-bone") contacts for narrow transistor fingers

Status: proposed on 2026-12-08, with Step 0 DRC, Magic extraction and Netgen LVS
probes completed on `gf180mcuD` (78/78 swept cases clean, plus negative
controls). Implementation has not started. Built on #307 (structured per-row
width diagnostics) and cross-referenced with #317 (pre-layout
`ad`/`as`/`pd`/`ps` vs layout choices).

## Why

A PDK can allow transistor finger widths narrower than a straight column of
contacts fits inside diffusion:

- On `gf180mcuD`, `core` devices allow fingers down to `220 nm` (`DF.2a`), and
  `thick_oxide` devices down to `300 nm`, while a contact (`220 nm`, `CO.1`)
  plus `diff` enclosure (`70 nm` per side, `CO.4`) requires `360 nm` for a
  straight ordinary row and `420 nm` for a straight `butted=True` row
  (`CO.5a`/`CO.5b` = `100 nm` in `mos::butted_dimensions`).
- On `sky130A`, `min_finger_width_nm` (`420 nm`) already matches the straight
  contacted width (`170 + 2 * 125` / `difftap.1`), so the gap does not arise
  there today, though future PDKs (such as IHP SG13G2 at `150 nm`) have the same
  gap as `gf180mcuD`.

Today a block can size a weak MOSFET at `220–355 nm` per finger (for example a
`0.22 / 10 um` PMOS keeper or bias device in a downstream ADC), simulate and
qualify its schematic, and only fail when placing rows in layout. Refusing
`220–355 nm` in schematics would take away legitimate narrow transistors;
raising `min_finger_width_nm` in the PDK descriptor would also distort rules
derived from it (such as `MP.9`).

Instead, layout should draw narrow contacted regions with flared ("dog-bone")
diffusion pads around the contacts—for both ordinary and `butted=True`
rows—driven purely from generic `Tech` rules, while keeping every straight row
(`>= 360 nm` ordinary, `>= 420 nm` butted on `gf180mcuD`) bit-for-bit unchanged.

## What

When a contacted source/drain region has finger width `w` narrower than the
contact-column height `pad_h` required by its run's dimensions (`dims`):

- **Ordinary run:** `pad_h = contact + 2 * dims.diff_ends` (`360 nm` on
  `gf180mcuD`).
- **Butted run:** `pad_h = max(limits.run, limits.edge, limits.tap_contacts)`
  (`420 nm` on `gf180mcuD`, matching `mos::butted_width_limits` so straight
  butted rows at `>= 420 nm` do not move).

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
   the gate heads at `y < 0`). Step 0 verified that upward-only and centered
   flares produce identical DRC (0 violations), identical LVS, and identical
   Magic-extracted `W`, `L`, `ad`, `as`, `pd`, and `ps` to the last digit, while
   keeping gate-head clearance and `pplus_cuts` untouched.
2. **Rule-driven across device classes and PDKs.** Zero PDK-name branches:
   flaring triggers whenever `w < pad_h` using `Tech` rules (`contact`,
   `diff_sides`, `diff_ends`, `contact_to_gate`, `drawn_space("poly", "diff")`,
   and `butted`). Rows currently draw core devices only
   ([rows.md](../internal/decisions/rows.md#rows)); once thick-oxide rows are
   added, the same rule-driven path covers them automatically.
3. **Neck length follows `tech.drawn_space("poly", Some("diff"), least)`.** On
   `gf180mcuD`, this gives `110 nm` by default (satisfying `DFM.8` with zero
   sign-off warnings) and tightens to `100 nm` (`PL.5b`) when a block states
   `least_spaces(layers="poly")`, matching `step_room(...)`.
4. **Gate-to-contact clearance
   `g_to_c = max(contact_to_gate, neck + diff_sides)`.** Because the flared
   diffusion starts at `neck` from the gate, placing the contact at
   `contact_to_gate` (`150 nm`) alone leaves only `40 nm` from the step corner
   to the contact edge and violates `CO.4` (`70 nm`), confirmed by Step 0
   negative control `NEG_n_220_f2_g150`. Requiring
   `g_to_c = max(contact_to_gate, neck + dims.diff_sides)` gives:
   - **Ordinary (`gf180mcuD`, `diff_sides = 70 nm`):**
     - Default (`neck = 110 nm`): `g_to_c = 180 nm`, `end = 470 nm` (vs `440 nm`
       straight), `shared = 580 nm` (vs `520 nm` straight).
     - `least_spaces(layers="poly")` (`neck = 100 nm`): `g_to_c = 170 nm`,
       `end = 460 nm`, `shared = 560 nm`.
   - **Butted run (`gf180mcuD`, `butted_dimensions` has
     `diff_sides = 100 nm`):**
     - Default (`neck = 110 nm`): `g_to_c = 210 nm`, `butt.region = 555 nm` (vs
       `495 nm` straight), `shared = 640 nm` (vs `520 nm` straight).
     - `least_spaces(layers="poly")` (`neck = 100 nm`): `g_to_c = 200 nm`,
       `butt.region = 545 nm`, `shared = 620 nm`.
     - *Alternative measured in Step 0:* using `d.diff_sides` (`70 nm`, `CO.4`)
       instead of `bd.diff_sides` (`100 nm`) on the gate-facing step also passes
       DRC and LVS on `gf180mcuD` (`g_to_c = 180 nm`, `butt.region = 525 nm`,
       `shared = 580 nm`), because `CO.5a`/`CO.5b` governs implant overlap at
       the butting edge. Using `dims.diff_sides` uniformly is slightly wider
       (`+30 nm` per outer end, `+60 nm` per internal shared region) but needs
       no PDK-specific assumption about whether a deck checks `contact_space_nm`
       against diffusion on all four sides.
5. **Include `butted=True` from the start.** Both ordinary (`220–355 nm`) and
   butted (`220–415 nm`) narrow fingers are supported in one implementation so
   no width gap remains in any row mode.
6. **Pre-layout `ad`/`as`/`pd`/`ps` uses default geometry.** Pre-layout
   `source_drain(...)` in
   `ledare/toolbox/ngspice/compile/writer/spice_writer.rs` stays independent of
   layout statements (tracked separately in #317) and computes the exact
   default-neck dog-bone area and perimeter for
   `finger_width_nm < flared_width_nm`.

## Step 0 probe results (`gf180mcuD`)

Measured on `gf180mcuD` with Ledare's full sign-off DRC decks (Magic DRC +
KLayout), Magic extraction (`ext2spice lvs` and parasitic extraction with
`cthresh 0`), and Netgen LVS (`//scratch/dogbone_probe:probe` and
`//scratch/dogbone_probe:sweep`):

### Targeted cases and negative controls

| Case | Kind | `W` (nm) | `L` (nm) | `F` | Neck (nm) | Mode | DRC violations | LVS | Magic extracted `W` / `L` |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
| `n_220_f1_n110` | nmos | 220 | 280 | 1 | 110 | ordinary, upward | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_n110` | nmos | 220 | 280 | 2 | 110 | ordinary, upward | 0 | Match | `0.22u / 0.28u` |
| `n_220_f3_n110` | nmos | 220 | 280 | 3 | 110 | ordinary, upward | 0 | Match | `0.22u / 0.28u` |
| `n_220_l1000_f2_n110` | nmos | 220 | 1000 | 2 | 110 | ordinary, upward | 0 | Match | `0.22u / 1u` |
| `n_220_f2_n100` | nmos | 220 | 280 | 2 | 100 | ordinary, tight | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_n110_ctr` | nmos | 220 | 280 | 2 | 110 | ordinary, centered | 0 | Match | `0.22u / 0.28u` |
| `n_355_f2_n110` | nmos | 355 | 280 | 2 | 110 | ordinary (5 nm step) | 0 | Match | `0.355u / 0.28u` |
| `p_220_f2_n110` | pmos | 220 | 280 | 2 | 110 | ordinary, upward | 0 | Match | `0.22u / 0.28u` |
| `p_355_f2_n110` | pmos | 355 | 280 | 2 | 110 | ordinary (5 nm step) | 0 | Match | `0.355u / 0.28u` |
| `p_220_f2_n100` | pmos | 220 | 280 | 2 | 100 | ordinary, tight | 0 | Match | `0.22u / 0.28u` |
| `n_220_f1_butt_n110` | nmos | 220 | 280 | 1 | 110 | `butted`, `pad_h=420` | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_butt_n110` | nmos | 220 | 280 | 2 | 110 | `butted`, `pad_h=420` | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_butt_n100` | nmos | 220 | 280 | 2 | 100 | `butted`, tight | 0 | Match | `0.22u / 0.28u` |
| `n_220_f2_butt_g180` | nmos | 220 | 280 | 2 | 110 | `butted`, `g_to_c=180` | 0 | Match | `0.22u / 0.28u` |
| `n_360_f2_butt_n110` | nmos | 360 | 280 | 2 | 110 | `butted`, `pad_h=420` | 0 | Match | `0.36u / 0.28u` |
| `n_415_f2_butt_n110` | nmos | 415 | 280 | 2 | 110 | `butted` (5 nm step) | 0 | Match | `0.415u / 0.28u` |
| `p_220_f2_butt_n110` | pmos | 220 | 280 | 2 | 110 | `butted`, `pad_h=420` | 0 | Match | `0.22u / 0.28u` |
| `p_415_f2_butt_n110` | pmos | 415 | 280 | 2 | 110 | `butted` (5 nm step) | 0 | Match | `0.415u / 0.28u` |
| `NEG_n_220_f2_g150` | nmos | 220 | 280 | 2 | 110 | `g_to_c=150` (control) | **4 (`CO.4`)** | Match | `0.22u / 0.28u` |
| `NEG_n_220_f2_n95` | nmos | 220 | 280 | 2 | 95 | `neck=95` (control) | **8 (`PL.5a_LV`, `PL.5b_LV`)** | Match | `0.22u / 0.28u` |

### Exhaustive 5 nm grid sweep

- **Ordinary NMOS (`220–355 nm` every 5 nm, 28 widths):** 28/28 passed DRC (0
  violations) and Netgen LVS (`Circuits match uniquely.`).
- **Butted NMOS (`220–415 nm` every 5 nm, 40 widths):** 40/40 passed DRC (0
  violations) and Netgen LVS.
- **PMOS boundary checks (`220, 225, 300, 355 nm` ordinary;
  `220, 225, 300, 355, 360, 415 nm` butted, 10 cases):** 10/10 passed DRC and
  LVS.
- **Total swept:** 78/78 clean, 0 failures—including `5 nm` steps (`355 -> 360`
  and `415 -> 420`).
- **Parasitic extraction (`parasitics=True`, `cthresh 0`):** Clean on both
  `n_220_f2_n110` and `n_220_f2_butt_n110`, with exact `W`, `L`, `ad`, `as`,
  `pd`, and `ps` and well-behaved coupling capacitances.

### Exact Magic `ad`/`as`/`pd`/`ps` agreement

For an unbutted dog-bone region of finger width `w < pad_h`, neck `n`, and total
length `L_end` (outer end) or `L_shared` (between two gates):

- **End region:**
  - `area = L_end * pad_h - n * (pad_h - w)`
  - `perimeter = 2 * (L_end + pad_h)` (including gate edge, matching Magic's
    `ext2spice lvs` and `spice_writer.rs`'s existing straight-row formula)
- **Shared region:**
  - `area = L_shared * pad_h - 2 * n * (pad_h - w)`
  - `perimeter = 2 * (L_shared + pad_h)`

Every probed case matched Magic's extracted `ad`/`as`/`pd`/`ps` to the exact nm²
and nm (for example `n_220_f2_n110`: analytical `end = 153,800 nm² / 1660 nm`,
`shared/2 = 89,000 nm² / 940 nm` vs Magic
`ad=0.1538p pd=1.66u as=88.99999f ps=0.94u`; `n_355_f2_n110`: analytical
`end = 168,650 nm² / 1660 nm`, `shared/2 = 103,850 nm² / 940 nm` vs Magic
`ad=0.16865p pd=1.66u as=0.10385p ps=0.94u`). Upward-only and centered flares
extracted identically.

## Detailed design

### 1. Row geometry (`ledare/layout/devices/mos.rs`)

Add a small flared-region helper in `mos.rs` parameterized by
`(tech, least, dims, width)`:

- **Pad height:** `pad_h = contact_column_width(dims.contact, dims.diff_ends)`
  (and at outer butted ends, `max(pad_h, limits.edge, limits.tap_contacts)`).
  When `width >= pad_h`, every dimension and shape is identical to today.
- **When `width < pad_h`:**
  - `neck = tech.drawn_space("poly", Some("diff"), least)`
  - `g_to_c = dims.contact_to_gate.max(neck + dims.diff_sides)`
  - `end_len = tech.snap_up(g_to_c + dims.contact + dims.diff_sides)`
  - `shared_len = dims.shared.max(tech.snap_up(2 * g_to_c + dims.contact))`
  - For an outer butted end:
    `butt_region = butt.region.max(tech.snap_up(g_to_c + dims.contact + butt.space))`,
    and `butted_tap(...)` is called with `pad_h` instead of `group.width`.
- **Interactions in `mos_row` to update together:**
  - **Diffusion net assignment (`regions_diff`):** Do not rely on the narrow
    neck rectangle overlapping the contact vertically (true on `gf180mcuD` where
    `220 > 70` and `220 > 100`, but not guaranteed on future PDKs with narrower
    `min_finger_width_nm <= diff_ends`). Emit the flared region's `diff` shapes
    with their region net directly (or tag both `narrow` and `pad` pieces
    explicitly).
  - **Symmetric shared axis (`axis == Some("shared")`):** When the last group is
    narrow, widen `axis_region` to at least `flared_shared` and emit the
    symmetric flared pad centered on the axis.
  - **Group head span (`GroupHead.x1` / `span`):** Record actual drawn
    `last_gate_x1` (rather than recomputing
    `fingers * length + (fingers - 1) * d.shared`) so heads align with the wider
    `flared_shared` pitch.
  - **Gate-head clearance (`head_contact_top`):** Evaluate `contact_column` at
    `width.max(pad_h)` so narrow widths in `options.widths` succeed and place
    the gate head identically to a `pad_h`-wide straight row.
  - **Stepped (`~`) joins between unequal widths (`stepped`):**
    - If `max(left, right) >= pad_h`: unchanged (the wider side holds the
      contact column).
    - If `max(left, right) < pad_h` (e.g. `220 nm ~ 300 nm`): left neck at
      `left`, center flared pad at `pad_h`, right neck at `right`, with
      `flared_shared` spacing.
  - **Uncontacted joins (`.` / series nodes):** No contact in the region, so no
    flare; diffusion stays straight at `width` (`uncontacted_nm`).
  - **Matched groups (`matched=True`):** Flaring reads `dims` (`&m` / `&bm`),
    automatically inheriting matched contact enclosures and strap spacing.
  - **`mos::narrow_fingers`:** Update the pre-check so widths drawable via
    dog-bones are accepted (keeping `FrameProblems` / `narrow_fingers` intact
    for any future un-drawable rule).

### 2. Implants, stacking, and `finish` checks

- `ledare/layout/rows/stacking.rs`: No structural changes expected. `row.active`
  is the bounding box of `diff` (`0..pad_h`), so `run_band`, `implants`,
  `pplus_cuts`, and `drawn_reach` automatically enclose both the flared pads and
  the `pad_h`-tall `butts`. Verify in tests (including flipped `sd="down"`,
  mirrored rows, and `butted=True` beside adjacent rows).
- `ledare/layout/finish/techniques.rs`: `unbutted` checks abutting outer `diff`
  and `tap` edges with overlapping `y`, which holds unchanged for flared butted
  ends.

### 3. PDK descriptor & pre-layout netlister (`SourceDrain` + `spice_writer.rs`)

Add optional fields to `SourceDrain` in `ledare/pdk/pdk.proto`:

```protobuf
message SourceDrain {
  int64 shared_nm = 1;
  int64 end_nm = 2;
  int64 uncontacted_nm = 3;
  int64 widest_uncontacted_nm = 4;
  // Default flared ("dog-bone") geometry for fingers narrower than
  // `flared_width_nm` (0 on PDKs whose minimum finger width already holds a
  // straight contact column).
  int64 flared_width_nm = 5;
  int64 flared_neck_nm = 6;
  int64 flared_end_nm = 7;
  int64 flared_shared_nm = 8;
}
```

- Set on `gf180mcuD`: `flared_width_nm: 360`, `flared_neck_nm: 110`,
  `flared_end_nm: 470`, `flared_shared_nm: 580`.
- Left `0` on `sky130A`.
- In `ledare/toolbox/ngspice/compile/writer/spice_writer.rs`, when
  `geometry.flared_width_nm > 0 && width < geometry.flared_width_nm`, compute
  `ad`/`as`/`pd`/`ps` with the exact flared formulas above.
- Extend `ledare/layout/source_drain_test.py` to verify all four `flared_*`
  fields against `mos.rs`'s drawn dog-bone geometry on every PDK.

## Steps

1. **Step 1 — Row drawing (`mos.rs` + `rows`):** Implement upward-only dog-bone
   flaring for ordinary and `butted=True` rows, `axis="shared"`, `~`
   narrow-to-narrow steps, `head_contact_top`, `GroupHead.x1`, and
   `narrow_fingers`. Verify zero changes to any existing straight-row golden.
   Add unit tests in `devices_tests.rs` and `native_tests.rs`.
2. **Step 2 — Pre-layout `SourceDrain` & `spice_writer.rs`:** Add the four
   optional `flared_*` fields to `pdk.proto` and `gf180mcuD.txtpb`, update
   `spice_writer.rs`, and extend `spice_writer_tests.rs` and
   `source_drain_test.py` (including an extracted-vs-schematic
   `ad`/`as`/`pd`/`ps` check in `check_test.py`).
3. **Step 3 — Qualification & sign-off tests:** Extend `rows_check_test.py` and
   `check_test.py` on `gf180mcuD` to cover ordinary and `butted=True` narrow
   fingers (220 nm, 300 nm, 355 nm, 360 nm butted, 415 nm butted,
   `least_spaces`, `dummies`, mirrored `gap` and `shared`, `~` steps, matched
   groups, NMOS and PMOS) with full DRC, Magic extraction, and Netgen LVS, plus
   an exhaustive 5 nm width sweep test.
4. **Step 4 — Docs and decisions:** Record the durable rules in
   `docs/internal/decisions/rows.md` and
   `docs/internal/decisions/pdks_and_tools.md`, and update any user-facing
   row/width notes in `docs/`.
