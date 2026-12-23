<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Schematic symbols and visual conventions

This guide defines Ledare's built-in device symbols, how blocks declare their
own symbols, the reusable artwork marks that keep symbols visually consistent
across blocks, the visual conventions that `schematic_svg` renders, and the
layout hygiene rules, picture checks, and style notes for authoring clean
geometry `.schi` files.

## Visual style

- **Monochrome base layer.** Wires, junctions, device artwork, port flags,
  supply bars, ground forks, and primary identifiers render in neutral dark ink
  on white (`#111827` on `#ffffff`). Color is intentionally reserved for future
  interactive overlays (operating-point annotations, hover net highlighting, and
  waveform probes).
- **Hollow bodies.** A block's outline, a port flag and an inversion bubble fill
  with nothing, so that what is behind the drawing shows through them: a file's
  white, or the page or panel that the interactive view stands on. Don't count
  on a body to hide anything: a wire to a pin that a custom symbol puts inside
  its outline shows across the outline's inside (the
  [picture checks](#picture-checks-fatal-build-errors) keep wires out of a
  part's box but for the way to a pin).
- **Clear typographic hierarchy and compact part text.** Part names, net labels,
  port flags, and interior block labels (`BUF`, `MUX`, `A`) are bold; device
  sizes, specialty device classes, and child module names are smaller muted
  gray; pin labels are smaller regular gray. Stacked part text lines step by
  `0.58` grid steps (`0.56` when sharing a side room with a bulk elbow), with
  `0.28` grid-step padding from the symbol edge in standard side rooms and
  `0.48` grid-step target clearance in standard above/below rooms (or a uniform
  `0.35` grid-step default clearance for the provisional text box from the
  artwork extent on the 7 built-in 2-terminal passive and ideal-source symbols
  with no side pin, where obstacle avoidance may move text either further away
  or closer — down to `0.20` grid steps on inset narrow passives — when clearing
  wires, crossing bridges, or nearby labels) and a deterministic `0.27`
  grid-step width per character for overflow checks.
- **Centered bold MOSFET and BJT arrows.** Both `nmos` and `pmos` place their
  filled source arrowhead symmetrically centered on the horizontal source arm
  (`x = -0.86..-0.24` on the `[-1.1, 0]` arm, equal `0.24` gap to channel bar
  and vertical elbow, `0.62 × 0.50` grid steps), and `npn` and `pnp` use the
  same `0.62 × 0.50` filled arrowhead positioned along their emitter diagonals
  with balanced clearance from both the base bar and emitter elbow so transistor
  polarity reads unmistakably even in zoomed-out full-sheet views.
- **Implicit default-rail MOSFET bulks and PDK resistor bodies + quiet corner
  legend.** When a module declares **exactly one** `supply` port (for PMOS) or
  **exactly one** `ground` port (for NMOS and PDK resistors, or a single bench
  `ground_net`), every MOSFET whose `b` pin — and every PDK `resistor` whose
  `body` pin — has no attached wire or port flag and is labeled with that
  default rail (`label(net("vdd"), at = term("M3.b"))`,
  `label(net("vss"), at = term("M1.b"))`,
  `label(net("vss"), at = term("R1.body"))`) automatically renders without its
  substrate terminal (`device:pmos_3t` / `device:nmos_3t` /
  `device:resistor_2t`) and suppresses the repetitive substrate label.
  Connectivity, pin tables, and interactive SVG pin tooltips still preserve
  `"b"` / `"body"` and its net, and a quiet bottom-left legend records the
  convention (`Bulk: PMOS = vdd, NMOS = vss`,
  `Bulk: PMOS = vdd, NMOS = vss, R = vss`, or `Body: R = vss` when only
  resistors are implicit; appending `(unless drawn)` only when at least one
  device of a listed kind draws its bulk/body explicitly). Any MOSFET or
  resistor with a non-default substrate net (isolated well, body-to-source tie,
  n-well shield, wired or flagged bulk/body, or a multi-supply/multi-ground
  block) automatically keeps its explicit substrate terminal drawn.
- **Bare-µm MOSFET sizing + legend.** `.schi` MOSFET sizes display in bare
  micrometres without repetitive `µ` suffixes (`2/0.5`, `4/0.5 ×2`, `2/1 ×4`)
  paired with `W/L in µm` in the bottom-left legend, while SVG `<title>` hover
  tooltips still show explicit units (`2/0.5 µm ×4`). Passives and diodes
  (`resistor`, `capacitor`, `diode`) always keep explicit `µ`/`n` unit suffixes
  (`L=10µ`, `2µ×2µ`).
- **Default MOSFET class omitted on canvas.** Standard thin-oxide `"core"`
  MOSFETs omit `"core"` from canvas text (keeping it in SVG `<title>` tooltips)
  so transistor stacks stay uncluttered. Specialty device classes
  (`thick_oxide`, `poly_high`, `mim`, `ndiode`, BJT classes) remain visible.
- **Upward crossing bridges.** Where a horizontal wire crosses an unconnected
  vertical wire of a different net, `schematic_svg` draws an upward semicircle
  hop (radius `0.24` grid steps). Connected 3-way and 4-way intersections carry
  a solid junction dot, including pins where two or more wires of one net meet a
  device terminal.

## Built-in device symbols

All coordinates are in integer grid steps relative to the symbol's origin `at`,
with `x` increasing right and `y` increasing down. Every device starts in its
canonical downward-current orientation (`flip = False`, `turn = 0`):

| Kind | Pins `(dx, dy)` & outward direction | Box `(min)..(max)` | Text room | Notes |
| -- | -- | -- | -- | -- |
| `nmos` (4-terminal) | `d` `(0, -2)` up, `g` `(-2, 0)` left, `s` `(0, 2)` down, `b` `(1, 0)` right | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Centered outward source arrow; used when bulk is explicit |
| `pmos` (4-terminal) | `s` `(0, -2)` up, `g` `(-2, 0)` left, `d` `(0, 2)` down, `b` `(1, 0)` right | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Centered inward source arrow; used when bulk is explicit |
| `nmos` (implicit bulk, `device:nmos_3t`) | `d` `(0, -2)` up, `g` `(-2, 0)` left, `s` `(0, 2)` down, `b` `(0, 0)` right | `(-2, -2)..(0, 2)` | `(0, -2)..(3, 2)` | Default-rail bulk omitted from drawing; 3-step text room holds up to 10 chars |
| `pmos` (implicit bulk, `device:pmos_3t`) | `s` `(0, -2)` up, `g` `(-2, 0)` left, `d` `(0, 2)` down, `b` `(0, 0)` right | `(-2, -2)..(0, 2)` | `(0, -2)..(3, 2)` | Default-rail bulk omitted from drawing; 3-step text room holds up to 10 chars |
| `npn` | `c` `(0, -2)` up, `b` `(-2, 0)` left, `e` `(0, 2)` down | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Circle-free analog IC style; outward lower emitter arrow |
| `pnp` | `e` `(0, -2)` up, `b` `(-2, 0)` left, `c` `(0, 2)` down | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Circle-free analog IC style; inward upper emitter arrow |
| `resistor` (3-terminal) | `a` `(0, -2)` up, `b` `(0, 2)` down, `body` `(1, 0)` right | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | 3-terminal PDK zigzag resistor; used when `body` is explicit |
| `resistor` (implicit body, `device:resistor_2t`) | `a` `(0, -2)` up, `b` `(0, 2)` down, `body` `(0, 0)` right | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Default-ground `body` omitted from drawing; pin kept for tooltips |
| `capacitor` | `a` `(0, -2)` up, `b` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Parallel-plate capacitor, `a` upper plate |
| `diode` | `a` `(0, -2)` up, `c` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Conducts downward (`a -> c`) |
| `vsource` | `p` `(0, -2)` up, `n` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Ideal voltage source; upright `+`/`−` across all orientations |
| `isource` | `p` `(0, -2)` up, `n` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Ideal current source; arrow points `p -> n` (SPICE convention) |
| `inductor` | `a` `(0, -2)` up, `b` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Ideal 4-turn coil |
| `ideal_resistor` | `a` `(0, -2)` up, `b` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | 2-terminal ideal zigzag resistor (no body pin) |
| `switch` | `a` `(0, -2)` up, `b` `(0, 2)` down, `cp` `(-2, -1)` left, `cn` `(-2, 1)` left | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Ideal voltage-controlled switch: an open blade from `b`'s contact, a dashed linkage to its control, upright `+`/`−` between `cp` and `cn` |
| `vcvs` | `p` `(0, -2)` up, `n` `(0, 2)` down, `cp` `(-2, -1)` left, `cn` `(-2, 1)` left | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Ideal voltage-controlled voltage source: a dependent source's diamond holding its output's `+`/`−`, its control signed as `switch`'s |
| `vccs` | `p` `(0, -2)` up, `n` `(0, 2)` down, `cp` `(-2, -1)` left, `cn` `(-2, 1)` left | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Ideal voltage-controlled current source: a diamond whose arrow points `p -> n`, its control signed as `switch`'s |

All transistor symbols (`nmos`, `pmos`, `npn`, `pnp`, both 4-terminal and
implicit-bulk 3-terminal) share column alignment at `x = 0` for drain/source and
collector/emitter and `x = -2` for gate/base, so stacked CMOS and BiCMOS stages
line up cleanly without horizontal jogs. The controlled elements' control pins
stand where a MOSFET's gate would, either side of its row, so a switch's control
lines up with a transistor's gate.

## Block symbols

A block declares how parents and testbenches draw it using either an outline of
Ledare's (`box`, `triangle`, `trapezoid`) or custom artwork (`drawn`).

### Choosing an outline

- **`triangle(...)`** — amplifiers, OTAs, comparators, single-ended or
  differential buffers. Flat edge on the left, apex on the right.
- **`trapezoid(...)`** — multiplexers, DACs, ADCs, decoders, and converters
  whose inputs and outputs differ in count or fan-in/fan-out. Long edge on the
  left, short edge on the right.
- **`box(...)`** — general hierarchical subcircuits (bias generators, digital
  controllers, switch arrays, clock generators) and the default when a block
  declares no `symbol`.
- **`drawn(box, pins, art)`** — compact iconic cells whose proportions or marks
  go beyond the standard outlines (for example, an inverter triangle with an
  output bubble, a compact buffer triangle, or a transmission-gate switch).

### Pin placement conventions

- **Signal flow left to right:** signal inputs on `left`, outputs on `right`.
  For differential amplifiers and comparators, put the non-inverting input
  (`inp`) above the inverting input (`inn`) and label them `+` and `−`
  (`U+2212`) via `names = {port("inp"): "+", port("inn"): "−"}`. Suppress
  redundant single-output apex labels with `port("out"): ""`.
- **Supplies above, grounds below:** place `supply` ports on `top` and `ground`
  ports on `bottom`.
- **Biases and clocks out of the signal path:** place `bias` on `bottom` (next
  to ground) or in a lower slot on `left` separated by `None`; place `clock` in
  its own left or bottom slot (with a clock wedge mark on clocked comparators
  and latches).
- **Even dimensions and 2-step pin pitch:** outlines place pins `2` steps apart,
  centered on each side, with `None` leaving an empty slot. Explicit
  `size = (w, h)` must be even in both dimensions so the origin `(0, 0)` stays
  on the integer grid.

## Allowed SVG artwork subset and classes

Custom artwork in `drawn(..., art = ...)` and overlays on outlines (`art = ...`)
are a bare sequence of SVG elements (no `<svg>` root) in symbol-local grid
coordinates (fractions allowed).

- **Allowed elements:** `path` (`M/L/H/V/C/Q/A/Z` and relative forms), `line`,
  `polyline`, `polygon`, `rect`, `circle`, `ellipse`, and `text` (with `x`, `y`,
  and `text-anchor`).
- **Forbidden:** inline colors, `stroke`, `fill`, `font-*`, `style`,
  `transform`, `id`, `<script>`, `<image>`, links, comments, or nested elements.
- **Allowed semantic classes:**

| Class | Meaning |
| -- | -- |
| `outline` | Primary symbol body boundary (default if omitted) |
| `pin` | Pin leads and stubs |
| `thin` | Secondary interior detail strokes |
| `fill` | Solid filled arrowheads or indicators |
| `mark` | Functional marks (clock wedge, hysteresis curve, bubble, `+`/`−` text) |
| `label` | Bold interior block name (`BUF`, `MUX`, `A`) |

## Reusable artwork marks

Copy these exact snippets so block symbols stay visually uniform across the
repository (coordinates are relative to the symbol's origin `(0, 0)`):

### Amplifier differential inputs (`triangle`)

Use `names` on `triangle(...)` rather than hand-placed `<text>` elements so
signs stay upright and anchored cleanly in all 8 flip × turn orientations, and
hide redundant single-ended output labels with `""`:

```python
symbol = triangle(
    left = [port("inp"), port("inn")],
    right = [port("out")],
    top = [port("vdd")],
    bottom = [port("ibias"), port("vss")],
    names = {port("inp"): "+", port("inn"): "−", port("out"): ""},
)
```

### Clock wedge + hysteresis mark (clocked comparator on 8×8 `triangle`)

For a `triangle` of height `8` (left edge at `x = -3`, `clk` pin at `(-4, 0)`):

```xml
<polyline points="-3,-0.45 -2.2,0 -3,0.45" class="mark"/>
<polyline points="-1.1,0.5 -0.45,0.5 -0.15,-0.5 0.55,-0.5" class="thin"/>
<polyline points="-0.75,0.5 -0.1,0.5 0.2,-0.5 0.9,-0.5" class="thin"/>
```

### Inverter with output bubble (`drawn`)

Place `vdd` and `vss` on the outer box perimeter `(0, -2)` and `(0, 2)` and draw
short `class="pin"` stubs into the sloped sides `(0, -1)` and `(0, 1)` so parent
wires and supply/ground labels connect cleanly on the box edge:

```python
symbol = drawn(
    box = ((-3, -2), (3, 2)),
    pins = {
        port("a"): symbol_pin((-3, 0), "left"),
        port("y"): symbol_pin((3, 0), "right"),
        port("vdd"): symbol_pin((0, -2), "up"),
        port("vss"): symbol_pin((0, 2), "down"),
    },
    art = r"""
        <polygon points="-2,-2 -2,2 2,0" class="outline"/>
        <circle cx="2.32" cy="0" r="0.32" class="mark"/>
        <line x1="-3" y1="0" x2="-2" y2="0" class="pin"/>
        <line x1="2.64" y1="0" x2="3" y2="0" class="pin"/>
        <line x1="0" y1="-2" x2="0" y2="-1" class="pin"/>
        <line x1="0" y1="1" x2="0" y2="2" class="pin"/>
    """,
)
```

### Buffer without bubble (`drawn`)

```python
symbol = drawn(
    box = ((-3, -2), (3, 2)),
    pins = {
        port("a"): symbol_pin((-3, 0), "left"),
        port("y"): symbol_pin((3, 0), "right"),
        port("vdd"): symbol_pin((0, -2), "up"),
        port("vss"): symbol_pin((0, 2), "down"),
    },
    art = r"""
        <polygon points="-2,-2 -2,2 2,0" class="outline"/>
        <line x1="-3" y1="0" x2="-2" y2="0" class="pin"/>
        <line x1="2" y1="0" x2="3" y2="0" class="pin"/>
        <line x1="0" y1="-2" x2="0" y2="-1" class="pin"/>
        <line x1="0" y1="1" x2="0" y2="2" class="pin"/>
    """,
)
```

## Drawing and layout conventions

Follow these conventions when laying out or porting a geometry `.schi` file so
schematics pack compactly, read like textbook analog drawings, and pass every
picture check and style note cleanly.

### Power rails and bulk connections

- **Shared horizontal `vdd`/`vss` rails.** When multiple top devices share `vdd`
  or multiple bottom devices share `vss`, join their sources with one horizontal
  rail wire (e.g. `wire(net("vdd"), [term("M3.s"), y(4), term("M4.s")])`) and
  attach a single centered upright `label(net("vdd"), at = (18, 4))` /
  `label(net("vss"), at = (14, 24))` instead of repeating a separate
  supply/ground bar on every transistor.
- **Let default-rail MOSFET bulks hide automatically.** Keep the electrical
  `label(net("vdd"), at = term("M3.b"))` and
  `label(net("vss"), at = term("M1.b"))` statements in `labels`; on
  single-supply/single-ground blocks, Ledare hides them into compact 3-terminal
  symbols and adds the corner legend automatically.
- **Tight same-part bulk-to-source/drain ties.** When a MOSFET's bulk ties to
  its own source or drain (for example, an isolated-well body tie), write the
  direct 2-step wire `wire(net("tail"), [term("M1.b"), term("M1.s")])` with no
  tracks. Ledare keeps the 4-terminal MOSFET symbol, routes a tight 1-step outer
  box-perimeter L-hook automatically, and places a junction dot on `M1.s`
  whenever another wire of `"tail"` joins it.
- **No label-driven detours.** Never route a signal wire out of its way to dodge
  a default-rail bulk or label; implicit bulks keep the channel clear, and net
  labels belong on unobstructed wire segments.

### Quantified spacing

- **Vertical stack pitch (`Δy`).** Place directly stacked or cascoded MOSFETs
  `Δy = 6` apart (`box` height is `4`, leaving `2` full grid steps between drain
  and source for a clean tap or diode bend). Use `Δy = 7–8` when a horizontal
  bus, tail rail, or cross-coupled pair routes between rows.
- **Horizontal pair pitch (`Δx`).** Facing-back implicit-bulk MOSFET pairs
  (`flip = False` left, `flip = True` right, text rooms facing inward) pack
  cleanly at `Δx = 8` (`text_room` width `3` each leaves `2` clear grid steps
  around the center axis for a vertical diode wire). Use `Δx = 12` (minimum
  `11`) for facing-back 4-terminal MOSFET pairs (`text_room` width `4` each,
  leaving a clear center column at `Δx = 12`). Facing-gate pairs (gates inward,
  text rooms outward) can pack as close as `Δx = 6–8` depending on central
  routing tracks.
- **Port flag leads and clearance.** A port flag (`inp`, `out`, `inout`, `bias`,
  `clock`) occupies a `2×2` box (`(0, -1)..(2, 1)` rotated to face away from its
  connecting wire) with its name printed outside (`2.1` steps horizontally or
  `2.25` vertically from its attachment point). Keep flag leads short (`2–3`
  grid steps from a pin, or `3–4` when clearing an adjacent side text room) and
  separate stacked flags on the same column by at least `Δy = 3` so their
  `2`-tall boxes never touch.
- **Current runs down, symmetry shares one axis.** Keep MOSFETs and BJTs upright
  (`turn = 0`, never `turn = 180`), place `mirrored` and `symmetric` pairs on
  one horizontal row with opposite `flip`, and align vertically stacked pairs
  onto one vertical symmetry axis.

### Picture checks (fatal build errors)

Every geometry `.schi` build enforces these picture invariants:

| Check | Rule |
| -- | -- |
| Connectivity & nets' rule | Every present connection has exactly one net; non-port nets join ≥ 2 connections; non-`no_connect` ports join ≥ 1; `no_connect` ports join none. |
| Valid coordinates & transforms | All page coordinates are non-negative integers; `turn` is `0`, `90`, `180`, or `270`. |
| Symbol & flag clearance | No two parts' `box` or `text_room` rectangles touch or overlap; no port flag overlaps another flag (parallel flags on adjacent rows/columns may touch along their perpendicular boundary, edge or corner; any other flag-to-flag touch is refused) or touches or overlaps any unattached part's `box`/`text_room` (nor its attached part's `text_room` or box interior). |
| Wire step grammar & chaining | Wires start at an anchor, use only alternating `x(n)`/`y(n)` tracks in the middle, leave pins along their outward direction, and never enter or touch any symbol or flag box (except the tight 2-step MOSFET `b`↔`s`/`d` outer-perimeter hook). |
| Cross-net isolation | Different nets never touch at vertices, pins, labels, or flags; only clean perpendicular interior wire crossings are allowed (drawn with a bridge). |
| No collinear overlap | Two wires of the same net never overlap collinearly along a shared segment. |
| No loose ends | Every wire endpoint lands on a pin, port flag, same-net wire/junction, or same-net label. |
| Connected net pieces | Every disconnected wired piece of a multi-piece net carries a label or port flag (implicit bulk pin labels count as marking their pin). |
| Supply/ground label orientation | Supply and ground labels cannot set an explicit `side`; they always draw upright. |

### Style notes (non-fatal warnings)

Non-fatal style notes print to stderr during build and rendering; aim for zero
style notes on every schematic:

| Note | Trigger | Remedy |
| -- | -- | -- |
| `CURRENT_FLOW` | MOSFET or BJT with `turn = 180`, supply label on a downward pin, or ground label on an upward pin. | Keep transistors upright (`turn = 0`) and put supplies above, grounds below. |
| `PAIR_ALIGNMENT` | A `mirrored` or `symmetric` pair is not on one `y` row with opposite `flip` and mirror turn, or vertically stacked pairs do not share one vertical axis. | Align pair members to the same `y`, flip one member, and center stacked pairs on one `x` axis. |
| `SIGNAL_LABEL` | A signal pin connects only by label when a clear orthogonal route of `≤ 12` steps reaches another piece of the same net. | Connect nearby signal pins with a `wire(...)` instead of floating labels. |
| `REDUNDANT_TRACK` | One or more intermediate `x(n)`/`y(n)` tracks on a wire can be dropped while still passing every check. | Remove unnecessary jog tracks (let 2-step wires auto-bend). |
| `FOUR_WAY_JUNCTION` | Four incident branches of one net meet at a single junction dot (`degree >= 4`, including three wire branches meeting a pin stem). | Offset one branch by ≥ 1 grid step into two clean 3-way T-junctions. |
| `TEXT_OVER_WIRE` | Any part annotation line or visible net/supply/ground label overlaps a wire segment or an upward wire crossing bridge. | Shift the wire, flip the label `side`, or widen row/column spacing. |
| `TEXT_OVERFLOW` | A part annotation line's placed bounds (from its resolved anchor at `0.27` grid steps per character) extend outside its effective `text_room` (for example: `> 10` chars in a 3-step implicit-bulk side room, `> 13` in a standard 4-step side room, `> 14` in a centered 4-step above/below room or beside a vertical capacitor / ideal source, and `> 15` beside a vertical 2-terminal resistor where the default anchor at `+0.80` leaves `4.20` steps to the outer edge at `+5.00`, even though total effective width is `4.35`). | Shorten part names, rely on bare-µm sizing, or adjust instance box size. |
