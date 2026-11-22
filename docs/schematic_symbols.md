# Schematic symbols and visual conventions

This guide defines Ledare's built-in device symbols, how blocks declare their
own symbols, the reusable artwork marks that keep symbols visually consistent
across blocks, and the visual conventions that `schematic_svg` renders.

## Visual style

- **Monochrome base layer.** Wires, junctions, device artwork, port flags,
  supply bars, ground forks, and primary identifiers render in neutral dark ink
  on white (`#111827` on `#ffffff`). Color is intentionally reserved for future
  interactive overlays (operating-point annotations, hover net highlighting, and
  waveform probes).
- **Clear typographic hierarchy.** Part names, net labels, port flags, and
  interior block labels (`BUF`, `MUX`, `A`) are bold; device sizes, specialty
  device classes, and child module names are smaller muted gray; pin labels are
  smaller regular gray.
- **Default MOSFET class omitted on canvas.** Standard thin-oxide `"core"`
  MOSFETs omit `"core"` from canvas text (keeping it in SVG `<title>` tooltips)
  so transistor stacks stay uncluttered. Specialty device classes
  (`thick_oxide`, `poly_high`, `mim`, `ndiode`, BJT classes) remain visible.
- **Upward crossing bridges.** Where a horizontal wire crosses an unconnected
  vertical wire of a different net, `schematic_svg` draws an upward semicircle
  hop (radius `0.24` grid steps). Connected 3-way and 4-way intersections carry
  a solid junction dot.
- **Compact packing.** Keep wires short and pack stages tightly (while
  respecting part text rooms and keeping zero `TEXT_OVER_WIRE` notes) so
  transistors read prominently in full-sheet views.

## Built-in device symbols

All coordinates are in integer grid steps relative to the symbol's origin `at`,
with `x` increasing right and `y` increasing down. Every device starts in its
canonical downward-current orientation (`flip = False`, `turn = 0`):

| Kind | Pins `(dx, dy)` & outward direction | Box `(min)..(max)` | Text room | Notes |
| -- | -- | -- | -- | -- |
| `nmos` | `d` `(0, -2)` up, `g` `(-2, 0)` left, `s` `(0, 2)` down, `b` `(1, 0)` right | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Outward source arrow on lower arm |
| `pmos` | `s` `(0, -2)` up, `g` `(-2, 0)` left, `d` `(0, 2)` down, `b` `(1, 0)` right | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Inward source arrow on upper arm |
| `npn` | `c` `(0, -2)` up, `b` `(-2, 0)` left, `e` `(0, 2)` down | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Circle-free analog IC style; outward lower emitter arrow |
| `pnp` | `e` `(0, -2)` up, `b` `(-2, 0)` left, `c` `(0, 2)` down | `(-2, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Circle-free analog IC style; inward upper emitter arrow |
| `resistor` | `a` `(0, -2)` up, `b` `(0, 2)` down, `body` `(1, 0)` right | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | 3-terminal PDK zigzag resistor |
| `capacitor` | `a` `(0, -2)` up, `b` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Parallel-plate capacitor, `a` upper plate |
| `diode` | `a` `(0, -2)` up, `c` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Conducts downward (`a -> c`) |
| `vsource` | `p` `(0, -2)` up, `n` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Ideal voltage source; upright `+`/`−` across all orientations |
| `isource` | `p` `(0, -2)` up, `n` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Ideal current source; arrow points `p -> n` (SPICE convention) |
| `inductor` | `a` `(0, -2)` up, `b` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | Ideal 4-turn coil |
| `ideal_resistor` | `a` `(0, -2)` up, `b` `(0, 2)` down | `(-1, -2)..(1, 2)` | `(1, -2)..(5, 2)` | 2-terminal ideal zigzag resistor (no body pin) |

All four transistor symbols (`nmos`, `pmos`, `npn`, `pnp`) share the exact same
box `(-2, -2)..(1, 2)`, column alignment (`x = 0` for drain/source and
collector/emitter), and text room `(1, -2)..(5, 2)`, so stacked CMOS and BiCMOS
stages line up cleanly without horizontal jogs.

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
- **`drawn(box, pins, art)`** — compact iconic cells whose pins sit on slanted
  sides or that carry custom proportions (for example, an inverter triangle with
  its output bubble and supply pins directly on the sloped sides, or a
  transmission-gate switch).

### Pin placement conventions

- **Signal flow left to right:** signal inputs on `left`, outputs on `right`.
  For differential amplifiers and comparators, put the non-inverting input
  (`inp`) above the inverting input (`inn`) and label them `+` and `−`
  (`U+2212`) via `names = {"inp": "+", "inn": "−"}`.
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
signs stay upright and anchored cleanly in all 8 flip × turn orientations:

```python
symbol = triangle(
    left = ["inp", "inn"],
    right = ["out"],
    top = ["vdd"],
    bottom = ["ibias", "vss"],
    names = {"inp": "+", "inn": "\u2212"},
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

```python
symbol = drawn(
    box = ((-3, -2), (3, 2)),
    pins = {
        "a": pin((-3, 0), "left"),
        "y": pin((3, 0), "right"),
        "vdd": pin((0, -1), "up"),
        "vss": pin((0, 1), "down"),
    },
    art = r"""
        <polygon points="-2,-2 -2,2 2,0" class="outline"/>
        <circle cx="2.32" cy="0" r="0.32" class="mark"/>
        <line x1="-3" y1="0" x2="-2" y2="0" class="pin"/>
        <line x1="2.64" y1="0" x2="3" y2="0" class="pin"/>
    """,
)
```

## Ports, labels, and layout hygiene

- **Current runs down the page.** Keep NMOS, PMOS, NPN, and PNP upright
  (`turn = 0`, never `turn = 180`), supply labels on upward or sideways pins
  (never downward), and ground labels on downward or sideways pins (never
  upward).
- **Mirrored pairs share a row and symmetry axis.** Declared `mirrored` and
  `symmetric` pairs stand on the same `y` row with opposite `flip`, and
  vertically stacked pairs share one vertical symmetry axis.
- **Keep wires outside symbol boxes.** Every wire terminates on a pin's outer
  side and never crosses through a transistor or block box (4-terminal MOSFETs
  place the bulk pin `b` directly opposite the gate `g` on the center row).
