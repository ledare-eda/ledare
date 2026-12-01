<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Routing pictures

Status: done. Implemented and adopted, then replaced by stick diagrams
([stick_blocks.md](stick_blocks.md)): every block that drew a picture draws from
its diagram since that proposal's step 5, and its step 7 deleted the pictures'
package, `ledare/layout/routing/pictures/`, with its tools and tests, and their
guide, pictures.md, which this page names as history. The decisions that outlive
the pictures are in
[decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams),
under "The lowering", "Routing statements" and "Stick diagrams";
[What remains](#next) names the gaps below that still stand for a diagram, and
where each is tracked now. The paper drawings and prototype comparisons kept
here explain the design's development. Their measurements describe the
implementations at the time, rather than the blocks' current geometry,
qualification or solve time.

## Current status

Completed:

- **Parser and expansion:** ASCII and Unicode input, kept Unicode formatting,
  stacks and overlays, expansion into the routing IR, point correspondences,
  symmetry reports and checks against each PDK's native contacts.
- **Lowering:** layer-aware orders, completion and turning of orders from the
  separation proof, rows standing for their own layers, conflict reports and
  room estimates, and derived `auto` / `at_least` gaps between rows and frames.
- **Routing features:** edge pins and whole-column exports, rail extensions and
  landings, collector-track landings, shared tracks for facing rows, ends held
  by their images, widths with optional layers, spacing, shields and rows kept
  clear. The numbered audit records the remaining limits of these features.
- **Tools and evaluation:** `bazel run //:format`, picture checks, rulers,
  column and line insertion/deletion, column moves/swaps, explain with PDK
  comparisons and overlays, and agent read/edit/write tests. Framework tests
  check the edits on the blocks' composed pictures and symmetry declarations.
- **Composition and migration:** passive rows and frames side by side are
  [agreed and built](composition.md), including the Miller OTA's pictures
  (commit 1104ded4f). The rows engine's routing was deleted in commit 6e86266a7;
  native row placement remains in `//ledare/layout/rows:placement`.

The layouts using pictures are in `blocks/<block>/<block>_layout.py` for
`current_mirror`, `inverter`, `ota`, `mirror_bank`, `strongarm`, `double_tail`,
`preamp`, `power_switch`, `folded_cascode`, `current_dac`, `resistor_preamp`,
`voltage_divider`, `miller_ota` and `buck_stage`; the low-offset OTA's are in
`blocks/ota/ota_low_offset_layout.py`. The double tail and voltage divider also
keep authored constructions as examples and alternative techniques.

The [gap audit](#what-the-rows-engine-draws-that-a-picture-cant) keeps its
original numbers so references remain valid:

| Gaps | Current status |
| -- | -- |
| 3–7, 9–10, 13–16 | Addressed. The audit keeps the implementation evidence. |
| 1, 2, 12, 19, 21 | Built in part, with remaining limitations: ports, direct m1 rail joins, local spacing, frame-gap reporting/semantics and repeated lowering. |
| 8, 17, 18, 20, 22 | Open: shared vias for offset contacts, parameter-dependent routes, same-net proofs, half-row collectors and orders against a row's own accesses/tracks. |
| 11 | Supported limitation: a block may choose different picture text per PDK. No new notation is proposed. |

Structural picture editing and fragment repetition for sweeps are superseded by
[the move to Stick](stick_blocks.md). A separate cold-reading test that predicts
rendered layouts has no completion recorded here; the agent reading tests are
complete. [Next](#next) lists only outstanding work.

## Why

A layout file written against the routing API can't be read as a layout. Its
geometry lives in references between named objects (bundles, counterparts,
orders), and a reader has to assemble those mentally. A picture should let a
reader see how the block will be drawn.

The picture is a front end to the routing IR: `parse` reads it, `expand` makes
`Design` calls and point correspondences on placed rows, and `draw` lowers the
result. The IR and lowering have gained features as pictures needed them,
including layer-aware orders, boundaries, whole-run exports and derived gaps.

The original prototype used each adopted block's `Routing.python()` listing as
its oracle, seeking the same construction up to naming. Exact reproduction is no
longer a goal: layered orders compact some layouts. The blocks' golden,
physical, matching and post-layout spec checks judge the layouts they now draw.

The prototype investigated these questions:

- Can a whole block be drawn at a comfortable size, and how should larger blocks
  be split?
- What has to stay in Python?
- Where does ASCII strain, especially on layers?
- Can a human read the pictures, and can agents read, edit and write them?

## Notation v0

This and the sections through "Findings from the paper prototype" keep the
original paper design. They include superseded notation; notes marked
**Implemented** explain departures, and pictures.md specifies the current
language.

The picture shows the vertical order of rows and tracks, and the left-to-right
order of things that face each other on a line. Positions mean nothing else:
there are no distances and no alignment. Sizes, layers and other attributes come
from Python, as they do for `@schematic`.

| Element | Written | Means |
| -- | -- | -- |
| Row band | `load [ ... ]`, one or more lines | A native row. Content inside the brackets is on the row. The row's device picture may follow as a comment. |
| Rail | `vdd [==== rail ====]` | A tap row's rail. |
| Track line | A line outside brackets | One track level in the channel between the bands above and below. Lines are ordered bottom to top as drawn. |
| Wires | `=` horizontal m2, `\|` vertical m3, `:` vertical m1, `-` horizontal m1 | Defaults that Python sets. A digit inside a run overrides the layer, as in `==4==`. |
| Junction | `*` | Runs meet here. It's a via where their layers differ. |
| Crossing | `+` | Runs cross without connecting. They must be on different layers. |
| Bundle | `net.sd`, `net.g` | All of the row's contacts of that net and kind. Inside a band it means that band's row. On a track line it means the row that the arrow points away from. |
| Escape | `^`, `v` after a bundle | Direction of the m1 escapes from the contacts: the IR's `side`. |
| Collector | A bundle touching an `=` run | `collect` the bundle onto the run. Escapes are implied and never drawn. |
| Column | A capital letter on a run | A vertical wire's end. The same letter on several lines is the same wire, and pictures join by name. |
| Spine | A column on a collector | Which contact it lands on depends on where the bundle label sits. Label only to the left: `last`. Only to the right: `first`. On both sides: middle (the middle contact for an odd count, the gap between the middle two for an even count). A run continuing past the spine on the unlabelled side is a separate wire. |
| Access | A gate or contact label, `:` down or up to a `*` | `access` the terminal, landing at the `*`. |
| Rail straps | `net.sd v` or `net.sd ^` with no run, in the band next to a rail | Strap every contact to the rail on m1. An annotation, with no position. |
| Diode connection | `net.sd:g` | Strap every sd contact to the gate bar and join the bars. An annotation, with no position. |
| Port | `@net` touching a wire | `export` that wire. On an annotation, it exports the first strap. |

**Line kinds.** A line is one of three kinds, and which kind matters:

- **Band lines**, inside brackets, are on a row. A track drawn there lies over
  the row's contacts and gets no order relative to that row. Bracketed lines
  without a name continue the band above them. Inside a band, routed tracks on
  different lines are ordered as drawn. Native labels follow the row's layout
  and are checked against it rather than solved.
- **Track lines** are outside brackets and contain a horizontal run. Each one is
  its own track level in the channel. It is ordered above the band below it,
  below the band above it, and relative to the other track lines as drawn,
  wherever the items face each other and share a layer.
- **Spacer lines** are outside brackets and contain only vertical wires or
  ports. They mean nothing on their own and are there for readability.

So moving a track across a bracket changes the layout. The OTA's `load_x` is
drawn on the load band. Drawn on a track line below the band, it would be
ordered below the load row and pushed off the contacts into the channel.

**Symmetry.** Python declares a renaming, for example
`mirror_x(x="out", inp="inn", X="O")`. The axis is where the row pictures put
their `|`. The parser pairs each element with its mirror image under the
renaming:

- Each pair becomes a `group` and a `transform`, with attach maps taken from
  bundle correspondence.
- Elements on the axis are their own images.
- Elements without an image are reported as asymmetric. That list is useful in
  review.

**Implemented:** pairs of points become point correspondences, which the
lowering enforces, rather than groups and transforms. The axis comes from a
renamed pair of columns (`X` and `O` here) or rows, or from a declared `center`
column, not from the row pictures' `|`. See
[The symmetry check](#the-symmetry-check).

**Orders.** The parser generates an order only between neighbours that face each
other and share a layer:

- Vertically, from line order. Horizontally, from left-to-right order on a line.
- A via counts on both of its layers. Rows and rails count as m1 obstacles.
- Items on a row get no order relative to that row.

## Current mirror

```text
mirror [ vss.sd v @vss             iin.sd:g @iin             ]  M2 M1 M2
           iout.sd v ============@iout============ iout.sd v
ground [======================== rail =======================]
```

| Listing (`current_mirror_layout.py`, GF180 nominal) | Picture |
| -- | -- |
| `bundle` drains, diode, sources, gates | `iout.sd`, `iin.sd:g`, `vss.sd` |
| `wire diode.strap0` m1 up to the gate, `export iin` | `iin.sd:g @iin` |
| `collect output` (drains, m2, `side="down"`), `export iout` on its bus | `iout.sd v ====@iout==== iout.sd v` |
| `pin supply.rail0..3`, `wire supply.strap0..3` m1 down, `export vss` | `vss.sd v @vss` |
| `order output_channel` [ground rail, output, mirror row] | Line order: the track line between the ground band and the mirror band |

The picture reproduces every statement in the listing. It's also count-generic
where the Python isn't quite. For odd finger groups, `draw_mirror` joins
separate gate bars and diode contacts by reading `native.pins[...].rect.cx`. In
the picture, `sd:g` is a pattern, and its expansion does that joining once in
the framework.

## OTA

```text
vdd    [=========================== rail =============================]
load   [ vdd.sd ^ @vdd                                                ]  M3 | M4
       [   x.sd ^ =========X                     O========= out.sd ^  ]
       [                   |         x.g         |                    ]
                           |          :          |@out
           x.sd ^ =========X==========*          O========= out.sd ^

pair   [ tail.sd ^ ===================T=================== tail.sd ^  ]  M1 | M2
       [                 inp.g        |        inn.g                  ]
                           :          |          :
             @inp =========*          |          *========= @inn
                                      |
bias   [ ibias.sd:g @ibias            |                               ]  M5 M6 | M6 M5
       [ tail.sd v ===================T=================== tail.sd v  ]
       [ vss.sd v @vss                                                ]
vss    [=========================== rail =============================]
```

Python supplies `mirror_x(x="out", inp="inn", X="O")`.

| Listing (`ota_routing_layout.py`, `build_routing`, GF180 nominal; both since removed) | Picture |
| -- | -- |
| 12 `bundle`s | The bundle labels in their bands. |
| `wire vss.strap0..3` and `vdd.strap0..4` with their rail pins, `export` vss and vdd | `vss.sd v @vss`, `vdd.sd ^ @vdd` |
| `collect pair_x` (m2, up, `spine=last`, m3) | Channel line `x.sd ^ =========X`. The label is on the left only, so the spine is at the last contact. |
| `collect load_x` (m2, up, `spine=last`, m3) | Load band `x.sd ^ =========X` |
| `wire drain` m3 up | Column `X` |
| `group drain_side`, `transform output_side` (mirror_x, attach x contacts reversed to out contacts, about first/last) | The `O` side, paired with the `X` side by the declared renaming |
| `access load_gate` (m2, down) | `x.g` `:` `*` |
| `wire diode_connection` m2 right | `X==========*`, which continues past the spine |
| `collect bias_tail` (m2, down, spine in the gap between contacts 0 and 1) | Bias band `tail.sd v ===T=== tail.sd v`. Labels on both sides and an even count give the gap. |
| `collect pair_tail` (m2, up, spine at contact 3 of 7) | Pair band `tail.sd ^ ===T=== tail.sd ^`. Labels on both sides and an odd count give the middle contact. |
| `wire tail` m3 up | Column `T` |
| `wire bias_diode`, `export ibias` | `ibias.sd:g @ibias` |
| `collect input_left`, `junction input_tip`, `wire input_wire`, `group`, `transform input_right`, `export` inp and inn | `inp.g` `:` `*`, `@inp ====*`, and its mirror image |
| `export out` on the `O` column | `@out` |
| `order bias_tracks`, `load_tracks`, `input_channel`, `pair_tracks` | Generated from line order |
| `order columns` [X, T, O] | Not reproduced. See finding 5. |

## Notation v1: written in ASCII, reviewed in Unicode

The pictures exist mainly to be reviewed, so git keeps them in Unicode.

- Authors, agents included, write ASCII, or edit the Unicode with ASCII
  characters.
- A formatter rewrites each picture column for column.
- The parser accepts both forms.
- A throwaway script prototyped the formatter and produced the pictures below.

**Implemented:** the formatter is `Picture.formatted()`, integrated into
`bazel run //:format`. The blocks also check that their pictures are kept
formatted, since `bazel test` doesn't run `//:format.check`.

The semantics are those of v0. Only the glyphs change.

**Layers.** Each layer has one line style in both directions, so m3 can run
horizontally and m2 vertically:

| Layer | Horizontal | Vertical | Bends and branches |
| -- | -- | -- | -- |
| m1 | `─` | `│` | `┌ ┐ └ ┘ ├ ┤ ┬ ┴ ┼` |
| m2 | `━` | `┃` | `┏ ┓ ┗ ┛ ┣ ┫ ┳ ┻ ╋` |
| m3 | `═` | `║` | `╔ ╗ ╚ ╝ ╠ ╣ ╦ ╩ ╬` |
| m4 | `┅` | `┇` | as m2 |
| m5 | `┄` | `┆` | as m1 |

**Connections.**

- `•` is a via, and it is the only place where layers connect. Stacked vias are
  drawn the same way.
- A via connects to the runs that touch it, so two vias never touch. Vias on
  adjacent lines or columns are separated by a run if they connect and by a
  space if they don't. The parser rejects vias that touch.
- Bends and branches within one layer use that layer's corners and tees, so the
  line visibly joins and `•` counts exactly the vias. **Implemented:** every `•`
  is a via, but not every via is drawn. A collector's label stands for its
  contacts, each with its escape and its via; a `•` on a collector is the
  contact that something else connects to.
- Lines that meet any other way don't connect. In a crossing, the upper layer's
  line continues and the lower one's is interrupted.
- Column names go in a header line above the picture, never in the picture.

**Implemented:** a crossing shows both lines where box drawing has a glyph for
the pair, as `┿` does for m1 across m2. Elsewhere it shows the upper line, and
the lower one must show on both sides of it. A run that ended out of sight would
look like a tee, which reads as a junction (see
[Notation added while implementing](#notation-added-while-implementing)).

**Other glyphs.**

- Bands: `name [ ... ]`
- Rails: a tap's rail is m1 metal, drawn as an m1 line labelled with its net:
  `[──── vdd ────]`
- Escapes: `↑ ↓`
- Diode connection: `sd↕g`. **Implemented:** written `sd+g` in both forms,
  because `↕` also joins facing rows (see the bank).
- Ports: `@net`
- Row comments: the row's device picture after `#`, as in `]  # M3 | M4`.

**Writing.**

- Runs are `-` and `|`. A digit in a run sets its layer; otherwise Python's
  default for that direction applies.
- `*` joins runs. The formatter turns it into a corner, a tee or `•`.
- `+` crosses two runs. Two runs on the same layer can't cross, and the
  formatter rejects it. **Implemented:** right after `net.sd`, `+g` is a diode
  connection instead.
- A rail is drawn with `=`, which is native m1, and labelled with its net:
  `ground [==== vss ====]`. A feed may continue from its end.
- `^` and `v` give escape directions, and `sd:g` is a diode connection.
  **Implemented:** the diode connection is `sd+g`, and `sd:g` is refused.

```text
mirror [ vss.sd ↓ @vss             iin.sd↕g @iin             ]  # M2 M1 M2
           iout.sd ↓ ━━━━━━━━━━━━@iout━━━━━━━━━━━━ iout.sd ↓
ground [───────────────────────── vss ─────────────────────────]
```

```text
                           X          T          O
vdd    [──────────────────────────── vdd ─────────────────────────────]
load   [ vdd.sd ↑ @vdd                                                ]  # M3 | M4
       [   x.sd ↑ ━━━━━━━━━•                     •━━━━━━━━━ out.sd ↑  ]
       [                   ║         x.g         ║                    ]
                           ║          │          ║@out
           x.sd ↑ ━━━━━━━━━•━━━━━━━━━━•          •━━━━━━━━━ out.sd ↑

pair   [ tail.sd ↑ ━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━ tail.sd ↑  ]  # M1 | M2
       [                 inp.g        ║        inn.g                  ]
                           │          ║          │
             @inp ━━━━━━━━━•          ║          •━━━━━━━━━ @inn
                                      ║
bias   [ ibias.sd↕g @ibias            ║                               ]  # M5 M6 | M6 M5
       [ tail.sd ↓ ━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━ tail.sd ↓  ]
       [ vss.sd ↓ @vss                                                ]
vss    [──────────────────────────── vss ─────────────────────────────]
```

**Implemented:** `ota_layout.py` draws this picture with one change. The pair
row's `x.sd` collector is drawn on the pair band, above a blank bracketed spacer
line, rather than on a channel line. Drawn on a channel line, as here, it is
ordered above the pair row and off the row's contacts, and 36 shapes differ from
the authored layout.

The crossover, with m2 tracks and m3 columns (left), and the same picture with
the layers swapped (right):

```text
    a               b           a               b
    ║               ║           ┃               ┃
    ║       •━━━━━━━•           ┃       •═══════•
    ║       ║                   ┃       ┃
    •━━━━━━━║━━━━━━━•           •═══════════════•
            ║       ║                   ┃       ┃
    •━━━━━━━•       ║           •═══════•       ┃
    ║               ║           ┃               ┃
    b               a           b               a
```

**Rendering check.** Every line below must end in the same column as the ASCII
reference. If one doesn't, that glyph isn't single width in the font, as `■`
wasn't in Chrome and Zed.

```text
|..........|  ASCII reference
|─│┌┐└┘├┤┬┴|  m1
|━┃┏┓┗┛┣┫┳┻|  m2
|═║╔╗╚╝╠╣╦╩|  m3
|┅┇┅┇┅┇┅┇┅┇|  m4
|┄┆┄┆┄┆┄┆┄┆|  m5
|┼╋╬•••••••|  joints and vias
|┿╂╪╫┿╂╪╫┿╂|  crossings
|↑↓↕↑↓↕↑↓↕↑|  arrows
```

ASCII fallbacks, if a set fails: `*` for vias, and `^ v` for escapes.

## Mirror bank (v1)

The six rows are three facing pairs, with a tap row below and above each pair.
Every row's gate, vss and output contacts are collected on m2 and fed right to
six m3 columns: a vss shield (`S`), ibias (`I`), another shield (`T`), vss
(`V`), outc (`C`) and outd (`D`). The middle pair crosses outa and outb between
its rows.

```text
                                                               S  I  T  V  C  D
tap3   [──────────────────── vss ───────────────────────────•━━•━━━━━•━━•        ]
                          ibias.g ↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║
r5     [ vss.sd ↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━•        ]  # M4 M4 M4 | M4 M4 M4
         outd.sd ↓ ━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━║━━━━━•
         vss.sd ↕                   │                          ║  ║  ║  ║     ║
         outc.sd ↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━║━━•  ║
r4     [ vss.sd ↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━•  ║  ║  ]  # M3 M3 M4 | M4 M3 M3
       [                         outd.sd                       ║  ║  ║  ║  ║  ║  ]
                          ibias.g ↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║
tap2   [──────────────────── vss ───────────────────────────•━━•━━║━━•━━•  ║  ║  ]
                          ibias.g ↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║
r3     [ vss.sd ↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━•  ║  ║  ]  # M1 M1 M0 | M0 M2 M2
       [                 ibias.sd ↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║  ]
       [           outa.sd          │          outb.sd         ║  ║  ║  ║  ║  ║  ]
                      │             │             │            ║  ║  ║  ║  ║  ║
                      •━•           │           •━•            ║  ║  ║  ║  ║  ║
                        ║           │           ║              ║  ║  ║  ║  ║  ║
                    •━━━║━━━━━━━━━━━━━━@outb━━━━•              ║  ║  ║  ║  ║  ║
         vss.sd ↕   ║   ║           │                          ║  ║  ║  ║  ║  ║
                    ║   •━━━━━━━━━━━━━━@outa━━━━━━━━•          ║  ║  ║  ║  ║  ║
                    ║               │               ║          ║  ║  ║  ║  ║  ║
                    •━•             │             •━•          ║  ║  ║  ║  ║  ║
                      │             │             │            ║  ║  ║  ║  ║  ║
r2     [           outb.sd          │          outa.sd         ║  ║  ║  ║  ║  ║  ]  # M2 M2 M0 | M0 M1 M1
       [                 ibias.sd ↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║  ]
       [ vss.sd ↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━•  ║  ║  ]
                          ibias.g ↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║
tap1   [──────────────────── vss ───────────────────────────•━━•━━║━━•━━•  ║@ ║@ ]
                          ibias.g ↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║
r1     [                         outd.sd                       ║  ║  ║  ║  ║  ║  ]  # M3 M3 M4 | M4 M3 M3
       [ vss.sd ↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━•  ║  ║  ]
         outc.sd ↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━║━━•  ║
         vss.sd ↕                   │                          ║  ║@ ║  ║     ║
         outd.sd ↑ ━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━║━━━━━•
r0     [ vss.sd ↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━║━━║━━•        ]  # M4 M4 M4 | M4 M4 M4
                          ibias.g ↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║@
tap0   [──────────────────── vss ───────────────────────────•━━•━━━━━•━━•        ]
```

Python supplies `half_turn(outa="outb")` and `mirror_x(outa="outb")` for the
crossing, and `mirror_y()` for the middle pair's collectors.

**Implemented:** `mirror_bank_picture.py` (later in `mirror_bank_layout.py`,
which the bank's stick diagram replaced, proposals/done/stick_blocks.md, step 4)
declares four symmetries, each limited to the lines from `r3` to `r2`, including
the local half turn of finding 1.

| Listing (`bank_authored_layout.py`, removed in commit 815ed4e94; GF180 nominal, about 200 statements) | Picture |
| -- | -- |
| Per tap: `pin` on the rail, landing `via`, m2 feeds through the `S`, `T` and `V` vias | `─── vss ───•━━•━━║━━•━━•` on each tap band. The feed passes under `I` at the inner taps. |
| Per row: `collect` the ibias gate, feed to `I`, `order r*.gate_channel` | `ibias.g ↑`/`↓` on the gap lines between rows and taps |
| Per row: `collect` vss, feed to `V`. The upper middle row's collector is a `mirror_y` `transform`. | `vss.sd ↑`/`↓` on the row bands |
| Outer pairs: `collect` outd and outc, feed to `D` and `C`, `order pair*.channel` | The two channel lines in each outer pair |
| Middle pair: `collect` the reference drain, feed to `I`; its `mirror_y` in the upper row; `order reference_inside_row` | `ibias.sd ↓`/`↑` on the middle rows' bands |
| Crossing: one `access` with lift and feed, three derived copies (`mirror_x`, `half_turn`, `mirror_x`), two tracks (`half_turn`), four m3 risers, `order crossing_risers`, `order crossing_tracks`, `export` outa and outb | The 11 lines between `r3` and `r2` |
| `wire pair*.vss.join0..3` (m1, contact to contact) | `vss.sd ↕` in each pair channel |
| `wire pair0.outd.join`, `pair2.outd.join`, `pair1.ibias.join` (m1) | The `│` on the axis |
| `wire *.trunk*` chains for ibias, vss, outc, outd and both shields | The six `║` columns, with a `•` wherever a chain links |
| `export` ibias, vss, outc, outd on each chain's first segment | The `@` beside a column |
| `order column_order` | Left-to-right order on the tap lines |

**Findings from the bank:**

1. **Everything in the listing could be drawn,** except for two points:
   - A *local* symmetry. The lower-left access is a `half_turn` of the
     upper-left one about a point on the left access column, not about the
     block's centre. A global declaration can't say that, so the picture loses
     the guarantee that the two accesses have equal dimensions. **Implemented:**
     `half_turn(outa="outb", center="P", within=("r3", "r2"), about=("r3.outa.sd", "r2.outb.sd"))`
     says it (see
     [Notation added while implementing](#notation-added-while-implementing)).
   - The *intent* of the shield. The old rows API stated
     `core.shield("ibias", by="vss")` and `finish` checked the shield metal's
     continuity and its ties to every rail. The picture shows `S I T`, and the
     listing has nothing more than extra rail names. A declaration in Python
     along the lines of `shield("I", by=("S", "T"))` would bring that check
     back.
2. **The crossing is balanced, not symmetric.**
   - The tracks are a `half_turn` pair and the accesses are mirror pairs.
   - The risers are not images of one another under any transform. `a`'s upper
     riser is long and its lower one short; `b`'s are the reverse.
   - The totals per net are equal (1980 nm of riser and 34080 nm of track each),
     but only a computation shows that.
   - The picture makes the imbalance visible at a glance. The parser would
     report the risers as unpaired. **Implemented:** it reports the vias where
     the crossover's two feeds meet their risers, and the two ports on the
     feeds.
3. **Two notations were added:**
   - `net.sd ↕` on a channel line joins every contact of that net to the facing
     row's matching contact (written `net.sd :`).
   - `@` alone beside a column exports that column's net on that segment. Both
     are count-generic, where the listing writes four separate straps per pair.
4. **Band lines need ordering after all.** The middle row needs its vss
   collector below its ibias collector (`reference_inside_row`). So inside a
   band, routed tracks on different lines are ordered as drawn. Only the native
   labels' line order is merely checked.
5. **Upper-layer-through hides lower runs at crossings.** The m1 joins on the
   axis vanish under each m2 track they pass. Continuity is still clear from the
   `│` above and below, but it has to be inferred. **Implemented:** m1 across m2
   is drawn `┿`, so the joins stay visible. In the implemented picture they end
   at their row's label just below two tracks, where the upper line alone looked
   like a tee onto the track.
6. **Size.** The picture is 37 lines by 82 columns, not counting the column
   header, plus the row comments. The column region and its repeated `║━━║━━║`
   crossings carry about half the visual weight. Every feed really does cross
   the shield and ibias columns, so that is the true structure, not clutter. The
   picture replaces about 200 lines of Python and is still comfortable to read
   top to bottom.
7. **Authoring went through a throwaway script.**
   - The picture was generated by a scratch script that places runs, vias and
     columns by character position.
   - That is fine: coordinates are harmful when they're checked in, because they
     don't survive changes to parameters or the PDK. The checked-in picture is
     ordinal.
   - A small drawing helper for agents, kept out of block code, may be worth
     having.
   - Diff noise from shifting columns is a cost worth accepting for the
     readability.

## Double tail (v1, three pictures)

The double tail is drawn as three pictures. They are composed in Python, along
these lines:

```python
latch = picture(LATCH)                      # vss tap up to vdd_top
inputs = picture(INPUT)                     # input row down to vdd_bottom
feedback = picture(FEEDBACK_BALANCED, horizontal="m4", vertical="m3")
d.stack(latch, inputs)                      # top to bottom, columns joined by name
d.overlay(feedback, on=latch)               # shares the lines `high`, `low` and columns O N P Q
d.symmetry(mirror_x(fn="fp", inp="inn", outp="outn",
                    V="W", O="Q", F="G", K="L", N="P", T="U"))
```

**Implemented:** `double_tail_layout.py` composes them as
`overlay(parse(stack(LATCH, INPUT)), parse(FEEDBACK, horizontal="m4", vertical="m3"))`
and passes the symmetry to `expand()`. `T` and `U` aren't paired. The crossing
isn't mirror symmetric, and the check reports it (finding 6). **Since:** each
output also runs on the other line, past its turn to an end at nothing, which
the crossing's half turn holds
(`half_turn(outp="outn", O="Q", N="P", within=("high", "low"))`), so that `T`
and `U`, both tees, pair, and each output's `m4` passes under its own side's
clkb riser on both lines, as the authored construction's `turn_clock_lane` had
it (finding 4). The picture is the block's layout, and the authored construction
stays beside it.

The pictures split the block three ways:

- **By stage.** The two stages are stacked. Columns that cross the boundary
  (`V F G W`) are joined by name, not by character position.
- **By layer.** The m4 feedback crossing lies directly over the m2 feedback
  feeds, at the same heights, so the two can't share character cells. The
  overlay shares the latch picture's named lines (`high`, `low`) and columns. A
  point drawn as `•` in both pictures is one stacked via. For example, `P` on
  `low` is the feedback lift (m2–m3) in the latch picture and `gate_p_cross`
  (m3–m4) in the overlay.
- **By alternative.** The four constructions differ only in the overlay
  (balanced, direct, reversed) and in whether the paired supply column `V`
  exists. **Since:** only the balanced one, with the paired supply, is kept.

Latch stage:

```text
             V  O  F            K      N                         P      L            G  Q  W
vdd_top    [ •━━━━━━━━•─────────────────────────── vdd ───────────────────────────•━━━━━━━━•  ]
             ║                  ╔═════════════════@clkb═════════════════╗                  ║
latch_p    [ ║         vdd.sd ↑ ║                                       ║                  ║  ]  # M11 M9 | M10 M11
           [ ║  •━━━━━━━━━━━━━━━║━━━━━━━━ outp.sd ↑   outn.sd ↑ ━━━━━━━━║━━━━━━━━━━━━━━━•  ║  ]
           [ ║  ║ tail2.sd ↑ ━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━ tail2.sd ↑ ║  ║  ]
           [ ║  ║               ║      outn.g               outp.g      ║               ║  ║  ]
             ║  ║      clkb.g ↓ •         │                   │         • clkb.g ↓      ║  ║
high         ║  ║                      •━━•                   •━━•                      ║  ║
             ║  ║                      ║                         ║                      ║  ║
low          ║  ║          outn.g ↑ •━━•                         •━━• outp.g ↑          ║  ║
             ║  ║@ •━━━━━━━━━━━━━━━━━━━━━━━ fn.g ↑     fp.g ↑ ━━━━━━━━━━━━━━━━━━━━━━━• @║  ║
latch_n    [ ║  •━━║━━━━━━━━━━━━━━━━━━━━ outp.sd ↓     outn.sd ↓ ━━━━━━━━━━━━━━━━━━━━║━━•  ║  ]  # M7 M5 | M6 M8
           [ ║     ║   vss.sd ↓                                                      ║     ║  ]
vss        [ ║     ║   ─────────────────────────── vss ───────────────────────────   ║     ║  ]
```

Input stage:

```text
             V     F                                                                 G     W
             ║     ║                                                                 ║     ║
input      [ ║     •━━━━━━━━━━━━━━━ fn.sd ↑   vss.sd ↑ @vss   fp.sd ↑ ━━━━━━━━━━━━━━━•     ║  ]  # M1 M0 | M0 M2
           [ ║     ║   tail1.sd ↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ tail1.sd ↑   ║     ║@ ]
           [ ║     ║                              clk.g                              ║     ║  ]
             ║     ║ @inp━━━━━━━• inp.g ↓           │@clk       inn.g ↓ •━━━━━━━@inn ║     ║
precharge  [ ║     ║                              clk.g                              ║     ║  ]  # M3 | M4
           [ ║     •━━━━━━━━━━━━━━━━━━━━━━━ fn.sd ↓   fp.sd ↓ ━━━━━━━━━━━━━━━━━━━━━━━•     ║  ]
           [ ║         vdd.sd ↓                                                            ║  ]
vdd_bottom [ •━━━━━━━━•─────────────────────────── vdd ───────────────────────────•━━━━━━━━•  ]
```

The m4 feedback overlay. The balanced default is followed by the direct
alternative:

```text
                O                 T    N                         P    U                 Q
high            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┓    •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
                ║                 ┇    ║                         ║    ┇                 ║
low             •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•    ┗┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•

                O                      N                         P                      Q
high            ║                      •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
                ║                      ║                         ║                      ║
low             •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•                      ║
```

The ASCII source of each:

```text
             V  O  F            K      N                         P      L            G  Q  W
vdd_top    [ *--------*=========================== vdd ===========================*--------*  ]
             |                  *---3-------------@clkb-------------3---*                  |
latch_p    [ |         vdd.sd ^ |                                       |                  |  ]  # M11 M9 | M10 M11
           [ |  *---------------+-------- outp.sd ^   outn.sd ^ --------+---------------*  |  ]
           [ |  | tail2.sd ^ ---+---------------------------------------+--- tail2.sd ^ |  |  ]
           [ |  |               |      outn.g               outp.g      |               |  |  ]
             |  |      clkb.g v *         1                   1         * clkb.g v      |  |
high         |  |                      *--*                   *--*                      |  |
             |  |                      |                         |                      |  |
low          |  |          outn.g ^ *--*                         *--* outp.g ^          |  |
             |  |@ *----------------------- fn.g ^     fp.g ^ -----------------------* @|  |
latch_n    [ |  *--+-------------------- outp.sd v     outn.sd v --------------------+--*  |  ]  # M7 M5 | M6 M8
           [ |     |   vss.sd v                                                      |     |  ]
vss        [ |     |   =========================== vss ===========================   |     |  ]

             V     F                                                                 G     W
             |     |                                                                 |     |
input      [ |     *--------------- fn.sd ^   vss.sd ^ @vss   fp.sd ^ ---------------*     |  ]  # M1 M0 | M0 M2
           [ |     |   tail1.sd ^ ------------------------------------- tail1.sd ^   |     |@ ]
           [ |     |                              clk.g                              |     |  ]
             |     | @inp-------* inp.g v           1@clk       inn.g v *-------@inn |     |
precharge  [ |     |                              clk.g                              |     |  ]  # M3 | M4
           [ |     *----------------------- fn.sd v   fp.sd v -----------------------*     |  ]
           [ |         vdd.sd v                                                            |  ]
vdd_bottom [ *--------*=========================== vdd ===========================*--------*  ]

                O                 T    N                         P    U                 Q
high            *-----------------*    *-------------------------+----*-----------------*
                |                 4    |                         |    4                 |
low             *-----------------*----+-------------------------*    *-----------------*

                O                      N                         P                      Q
high            |                      *-------------------------+----------------------*
                |                      |                         |                      |
low             *----------------------+-------------------------*                      |
```

Columns:

| Name | Net | Description |
| -- | -- | -- |
| `V`, `W` | vdd | Paired trunks |
| `O`, `Q` | outp, outn | Outer trunks |
| `F`, `G` | fn, fp | Inter-stage trunks |
| `K`, `L` | clkb | Risers into the m3 bar above `latch_p` |
| `N`, `P` | outn, outp | Feedback gate spines |
| `T`, `U` | outp, outn | m4 turns |

| Listing (`double_tail_authored_layout.py`, `double_tail_authored_layout`; GF180 nominal) | Picture |
| -- | -- |
| Supply straps on every row; the explicit `ground_center` joint shared by the input and latch vss straps | The `vdd.sd`/`vss.sd` annotations. The shared joint is an expansion detail of straps that coincide on one rail. |
| `collect tail1`, `collect tail2` | `tail1.sd ↑`, `tail2.sd ↑` |
| `wire clk` (m1), `export clk` | `clk.g │@clk clk.g` |
| Input `access`, tip, wire, `mirror_x`, `export` inp and inn | `@inp━━━• inp.g ↓` and its image |
| fn: three collectors with feeds left, `fn_lower`, `fn_upper` (m3), `mirror_x` | Column `F`, with a `•` on the precharge, input and latch_n lines |
| outp: two collectors and feeds, three m3 trunk segments, two m3–m4 vias, m4 `outer_low`, `outer_high`, `turn`, `mirror_x` | Column `O` in the latch picture; `O` and `T` in the overlay |
| Feedback: two `access`es, two lifts, two feeds, the spine, `mirror_x` | The `high` and `low` lines with `N` and `P` |
| `gate_p_cross`, `gate_n_cross`, `cross_p`, `cross_n`, `order central_turns`, `order crossing_tracks` | The overlay |
| clkb: two m3 `access`es, two risers, the bar, `export`, `order clkb_above_pmos` | `clkb.g ↓ •`, `K`, `L` and `@clkb` |
| `order clkb_access_order*`, and the ten `clkb_tail2_order*` from a loop | Line order: the clkb line lies between `tail2` and `high` |
| vdd: two landings, feeds and the trunk, with the paired `mirror_x` and `rail_landing` orders | The `•` at each rail's end, and columns `V` and `W` |
| `order trunks`, `input_tail`, `output_tail`, `feedback_tracks`, `input_port_channel`, `precharge_channel`, `output_lower_channel`, `feedback_spine_lane` | Line order and left-to-right order |
| `order clkb_access_lane*`, `turn_clock_lane*` | Not reproduced. See finding 4. |

**Findings from the double tail:**

1. **Splitting carries the scale.**

   - Latch stage: 14 lines.
   - Input stage: 9 lines.
   - Overlay: 3 lines.

   None of these counts includes the column header.

   Each is about 90 columns wide. Together they replace 588 lines of Python
   containing 18 orders, a loop that generates 10 more, and 5 transforms.

2. **Pictures solve layer stacking by overlay.** Same-height runs on different
   layers go in separate pictures that share named lines and columns. A shared
   point is a stacked via.

3. **The coordinate and rule reads disappear from what is checked in.** They
   were `feed_width`, `feed_length`, `between_gates`, `half_wire`, `pad_width`
   and `separate`.

   - The picture states the outcomes. The spine lies between the gates (high via
     < `P` < low via). The landing sits at the rail's end, beside the outer
     strap.
   - The Python computed those choices with arithmetic. The other outcomes
     (spine on the axis side, an m1 rail extension) can be drawn too: since gap
     2, the rail drawn beyond a tap row's bracket takes its m1 on to a landing
     there. But a picture states one outcome for every size.
   - Choosing between them as the sizes change needs a mechanism, such as "the
     first alternative that solves". That doesn't exist yet. **Since:** only the
     landing needs it (gap 17 below): the picture draws the feedback at every
     size where the authored construction takes the axis side, its spine over a
     gate's access where the lane between the gates closes.

4. **Some orders aren't reproduced.** `clkb_access_lane` and `turn_clock_lane`
   relate items that never face each other on a line (the clkb via and the spine
   lift; the clkb bar and the m4 turn). They look defensive, but a solver run
   has to confirm that the geometry is unchanged. **Implemented:** the solver
   run settles it. Without them, the lowering can't prove one separation on
   GF180MCU: a clkb access via against outn's lift to `high`. There `draw()`
   adds the vertical order the picture states (rule 6). `turn_clock_lane` isn't
   needed on either PDK. **Since:** no proof needs it, but it kept the turns
   between the clkb risers and the spines, so that each output's `m4` passes
   under its own side's riser on both lines; without it the turns stood beside
   the trunks, and on SKY130 clkb coupled 0.249 fF to outn and 0.236 fF to outp,
   failing the symmetry test. The picture can't state it, and the crossing's
   ends at nothing restore the balance instead (above).

5. **New notation was needed:**

   - An arrow beside a via for an access whose via sits under its own gate:
     `clkb.g ↓ •`. The m3 riser goes back up over the gate, so a drawn m1 stub
     would share its cell.
   - Named channel lines (`high`, `low`) in the margin.
   - Per-picture layer defaults.
   - A column header shared across pictures.

6. **One symmetry declaration covers fn/fp, inp/inn, outp/outn and the paired
   supply.** The parser would report the m4 crossing as asymmetric (`cross_p` on
   `low`, `cross_n` on `high`), as it is, along with the vdd port.
   **Implemented:** it reports the crossing. Its turns at `T` and `U` are drawn
   as a corner and a tee, which aren't mirror images, and it stacks m4 on `N`'s
   via on `high` but on `P`'s on `low`. Each pair is reported at its left
   element, at `T` and `N`. It doesn't report the vdd port, because only ports
   on nets that the symmetry pairs are compared.

## Findings from the paper prototype

1. **Bundles draw well, but individual contacts don't.**
   - Contacts of different nets interleave along a row, and their count changes
     with parameters, so a picture can't show them.
   - Collectors therefore appear as labelled tracks with implied escapes.
   - Wiring that belongs to a row (rail straps, diode connections) is written as
     an annotation rather than drawn. This removes most of the clutter.
2. **Spine position from label placement is count-generic.** The Python's
   `.last` and `.middle` become "where the labels are". The even-count case,
   where `.middle` raises, becomes the gap between the middle two contacts.
3. **Detecting symmetry beats deriving it.**
   - A renaming replaces the attach maps and `about` frames.
   - The OTA's two separate transforms (output side, inputs) come from one
     declaration.
   - The asymmetric elements (the diode connection, `@out`) show up as what
     doesn't pair.
4. **The first layer strain appears.** The ibias diode strap (m1) and column `T`
   (m3) are both at x = 0 on the axis, and one character cell can't hold both.
   - Here it was worked around by making the strap an annotation.
   - Real overlaps, such as a shield on the layer above a wire, will need
     something else. Expect this in the mirror bank.
5. **Generated orders differ from the hand-written ones.**
   - `T` never faces `X` or `O`, so the picture gives X < `*` < O instead of the
     listing's X < T < O. Native contacts fix all three columns' positions
     anyway, so it should make no difference.
   - The channel lines may also generate orders the listing doesn't state, such
     as [pair row, pair_x track, load row].
   - Only a solver run can confirm that the geometry is unchanged. That's the
     first thing a parser prototype should check. **Implemented:** it is
     unchanged, once `pair_x` is drawn on the pair band.
6. **There's routing outside the IR.** The default `ota_layout` adds full-height
   m3 port columns in `_port_columns` with coordinate arithmetic. A picture
   would draw these as columns running to the cell edge. **Since:** the OTA's
   pins are its picture's ports, and the columns are gone.
7. **Size.** The OTA is 16 lines by 72 columns, not counting the column header.
   The current mirror is 3 lines.
8. **One mark for connections helps most.** In ASCII, it was unclear whether
   `==T==` with a `|` under the `T` was a connection or a name. v1 moves names
   to a header and draws every via as `•`. That made the biggest difference to
   reading.

## Implementation (prototype)

The implementation lives in `ledare/layout/routing/pictures/`:

- `picture.py`:
  - `parse()` reads the written ASCII, the kept Unicode, or a mix of the two.
  - `Picture.formatted()` writes the kept form.
  - `stack()` places pictures one above the other, and `overlay()` places one
    over another.
- `expansion.py`:
  - `expand()` turns a picture into `Design` calls and point correspondences on
    placed native rows, and checks the declared symmetry.
  - `draw()` lowers the result. It completes orders from the separation proof
    (rule 6) and returns the orders it added.

The following table records the first four-block prototype, which initially kept
a `<block>_picture.py` beside each authored layout. Pictures now live in their
`*_layout.py`, and the adoption list is in [Current status](#current-status).
Line counts don't include the column header; geometry comparisons are from that
prototype, before later compaction and changes to the blocks.

| Block | Pictures | Result compared with the authored layout |
| -- | -- | -- |
| Current mirror | 1 picture, 3 lines | **Identical geometry** in all 11 layout cases on both PDKs. The `sd+g` pattern absorbs `draw_mirror`'s coordinate reads. |
| OTA | 1 picture, 16 lines | **Identical geometry** on both PDKs. The picture also routes `tail_ratio: 4` and doubled bias fingers, which the authored selectors reject. Both are DRC and LVS clean. |
| Mirror bank | 1 picture, 37 lines, four symmetries | **Identical geometry** on GF180MCU. On SKY130 two lower output tracks sit 135 nm higher. The picture orders a column via against a feed that passes it, where the authored code proves their separation through access bounds instead (finding 2). DRC and LVS are clean on both PDKs. |
| Double tail | 3 pictures of 14, 9 and 3 lines: two stacked stages and an m4 overlay, with a second overlay for the direct alternative | Draws on both PDKs, in both alternatives. About 120 shapes differ, because tracks move by tens of nm. DRC and LVS are clean on both PDKs, in both alternatives. |

**Since:** the current mirror and the OTA are drawn from their pictures, and
their authored routing is gone. The mirror's picture has a second version with
its output on m3. The OTA drew each of its three outputs as an overlay: the
trunk, an m3 branch and an m4 branch. Their goldens were unchanged, apart from
error wording and two OTA sizes that now draw (DRC and LVS clean). That needed
overlays to carry ports and to name rows. The OTA now draws the trunk alone, in
its one picture, as the layout of `ota` and `ota_fast`. The mirror bank's
picture became its layout too, in `mirror_bank_layout.py`, after its spec passed
after layout on both PDKs, until its stick diagram replaced it
(proposals/done/stick_blocks.md, step 4); its authored routing and its
rows-engine layout are gone. The double tail's picture is its layout too, in
`double_tail_layout.py`, with its crossing balanced against the clock (above);
its rows-engine layout and the direct crossing are gone, and its authored
construction stays beside the picture as the authored API's example of routes
that depend on the parameters (gap 17).

### How orders are generated

These rules emerged while matching the authored layouts:

1. **Facing neighbours.** Items that face each other on a line, or from one line
   to the next, are ordered layer by layer: looking up from an item, every item
   that faces it in its columns on the nearest line where one does, not only the
   first that the scan finds (gap 21). An item that touches another is the same
   conductor, so the two get no order. Items on one net still need spacing, for
   example two vias on a short feed.

2. **A row comes first.** Scanning up from a track, a row's active area is the
   first thing it meets, on the row's last line: the track faces the row, and
   what stands on that line in its columns, such as a contact's access at a
   label or a landing on the row's rail, but nothing on the row's other lines or
   beyond it. Scanning up from a row, the next row ends the scan the same way:
   the two rows need no order, but the lower faces what stands on the upper's
   last line, such as a landing on its rail (gap 21).

3. **Tracks rise to columns.** A horizontal track that rises to an m2/m3 column
   via faces rows, and other tracks that rise too, through that via. Its
   contacts' m1 vias are kept clear of native metal by their access bounds, as
   in the authored code. Two vias that one column joins don't face each other:
   the column orders them (gap 4 below).

4. **m1 against a rail.** Anything with m1 in it faces a tap row's rail;
   anything else faces the tap row.

5. **A collector is one track,** including where its labels split the line, and
   it reaches as far as its labels do. In the prototype, removing this rule
   changed 9 of the bank's 180 generated orders and none of the four blocks'
   geometry. The parser/formatter and edit tests now check what collectors face.

6. **Completion from the proof.** Columns aren't to scale, so two vias drawn
   diagonally apart can be physically close. When the lowering's separation
   proof names a pair that no order relates, `draw()` adds the order the picture
   states between them (line order, or left to right) and lowers again, batching
   the missing pairs for each pass. Framework tests pin the completed orders. In
   the original four-block prototype, only the double tail needed them:

   | Double tail | Generated orders | Added by `draw()` |
   | -- | -- | -- |
   | Balanced, GF180MCU | 129 | The clkb gate access above outn's lift to `high`, and the outp m4 via on `O` left of the turn at `T` |
   | Balanced, SKY130 | 129 | The m4 via on `O` left of the turn at `T` |
   | Direct, GF180MCU | 118 | The clkb gate access above outn's lift to `high` |
   | Direct, SKY130 | 118 | None |

   Neither is an order its author wrote. The clkb order relates the same two
   items as `clkb_access_lane`, but vertically where the author's is left to
   right. The m4 order puts `O`'s via on `high` left of the turn at `T`. The
   author's `central_turns` starts from `O`'s via on `low` instead, which the
   paper's table expected the overlay's facing rules to reproduce.

### The symmetry check

`expand()` pairs each point (a via, a bend, or a run's free end) with the point
at its image under each declared symmetry. The pairs become point
correspondences, which the lowering enforces; a point on the axis that is its
own image pairs with itself, which holds it there (but an end at nothing, which
only another image holds). `Expansion.asymmetric` lists each element that no
declaration matches, with each declaration's reason:

- a point with no point at its image;
- a point whose image is on a net that the renaming doesn't pair with its own;
- a point on the axis whose net the renaming changes;
- a point drawn differently from its image: a via against a bend, or different
  arms or layers;
- a port on a paired net with no port of the paired net at its image.

A point drawn differently from its image still pairs with it, so the geometry
stays symmetric and only the report notes the difference. Ports on unpaired
nets, such as supplies, aren't compared. Runs aren't compared either; their ends
are.

On the prototype's three blocks with a symmetry, the check reported the known
asymmetry, which their tests pinned:

- the OTA's diode connection and `@out`;
- the double tail's m4 crossing (now, with its one crossing kept, its vias on
  `N` and `P` alone, under both of its declarations);
- the bank's output crossover feeds and their ports. The bank's test asserts
  only that everything reported lies on the crossover's two feed lines.

The OTA's test also removes either input stub and checks that the other is
reported.

### Notation added while implementing

- **End taps are drawn.** A collector's bus runs from its label to the first
  via. That via is its end contact: the rising spine, or where a feed to a
  column starts. A via touching a label is that bundle's contact at that end.
  The label stands for every contact, each with its escape and its via, and a
  `•` marks only the contact that something else connects to: the last one with
  the label on the left, the first with it on the right, the middle one with
  labels on both sides.

- **Repeated labels.** A bundle labelled once per contact (`clkb.g` twice) gives
  each label its own contact, left to right.

- **Brackets mark a row's horizontal extent.** Columns outside the brackets are
  outside the row and are ordered against it. A feed may pass through a bracket.

- **Rows may contain blank bracketed lines,** used as spacers.

- **Named channel lines** are what an overlay's lines refer to.

- **A port beside a column** names that column.

- **A port without a name** (`@`) takes its net from what it exports: the run or
  column it touches, or the straps of the label it follows.

- **A diode connection is `net.sd+g`.** That leaves `↕` one meaning: joining
  facing rows.

- **A label's arrow is written against its word** (`x.sd↑`, `x.g↓`, `x.sd↕`): it
  belongs to the label, which is then a column narrower. The examples above
  write it a space apart, which the parser still reads and the formatter
  attaches.

- **Each column has one name,** used once in the header.

- **Row comments** follow `#`.

- **Layer digits** are 1 to 5.

- **Crossings in the kept form** show both lines where box drawing has a glyph
  for the pair: `┿` and `╂` for m1 or m5 across m2 or m4, and `╪` and `╫` for m1
  or m5 across m3. Elsewhere they show only the upper line.

  - Those glyphs say neither line's layer, so a run must show its layer in a
    cell of its own, drawn in its line (not a bracket or a port's word). Where
    the upper run has no such cell, as in a one-cell jog, the crossing shows the
    upper line instead. A lower run with no such cell would be hidden entirely,
    and is refused.
  - A column across a rail shows the column's line; the rail shows on both sides
    of it.
  - A run continues under a stack of other layers' glyphs in three cases: it
    resumes beyond them, it ends there at a label or a via, or it leaves the
    picture at its top or bottom edge (to continue in the picture it is stacked
    or overlaid on).
  - It may end out of sight only where the crossing shows both lines. Under the
    upper line alone, its end would look like a tee, which reads as a junction.
    So the double tail's overlays leave out the latch's m3 columns where an m4
    track passes over their ends.
  - Two vias a line apart never connect through a run between them.
  - A run can't pass under a label, which would hide it.

- **A rail's line is all rail.** Once m1 on a row's line meets a bare net word,
  every m1 cell on that line is the rail, so vias and columns may interrupt it.

  - The line holds no other m1, and a rail always has its net's name.
  - A run can't end at a rail. It lands on the rail with a via.

- **Overlays.**

  - An overlay's lines are matched to the base's by name, and its columns by
    position. Its header names must stand where the base's do.
  - A via of the overlay on a via below stacks on it.
  - A via of the overlay on a run below joins the run, except next to a via of
    that run, which it would touch.
  - A bend of the overlay can't sit on metal below.

- **Symmetry declarations.** `mirror_x`, `mirror_y` and `half_turn` rename nets,
  columns and rows in pairs:

  - `center` names the column that `mirror_x` or `half_turn` is about.
  - `within=(first, last)` limits it to the lines from one row or named line to
    another.
  - `about=(row.net.sd, row.net.sd)` names two bundles, each by its row and then
    its label as drawn. The midpoint of their first contacts is the
    correspondence's centre.

  The bank uses all three for its local half turn.

### Findings

These are the prototype's findings and measurements. Later work changed the
blocks and the lowering; gap 21 records further performance work, and the
current solver is described in
[decisions/routing.md](../../internal/decisions/routing.md#the-lowering).

1. **A picture can reproduce an authored layout exactly.** Three of the four
   blocks do, the bank on one PDK. Where the results differ, the difference
   comes only from which orders are stated. The authored code often relies on
   implicit proofs through rows and access bounds, while the picture states
   orders explicitly and sometimes more conservatively.

2. **Layer-aware orders don't close the remaining gaps; they compact.** An order
   separates every layer of its two items, but the picture knows on which layer
   they face. `SpatialOrder.layers` now lets an order separate only those, and
   pictures generate such orders. Orders against a row or a rail, and orders
   whose items don't share the facing layer, keep every layer. Measured,
   counting the shapes that differ from the authored layout in both directions:

   | Block | Plain orders | Layered orders |
   | -- | -- | -- |
   | Mirror, OTA (both PDKs) |  | the same geometry |
   | Bank, GF180MCU | 0 differ | 388 differ; box 2117.3 → 2102.8 µm², m2 to m4 327.2 → 325.7 µm² |
   | Bank, SKY130 | 58 differ | 260 differ; box 1764.4 µm² either way, m2 to m4 183.7 → 183.5 µm² |
   | Double tail, balanced, GF180MCU | 256 differ, box 301.7 µm² | 308 differ, box 293.8 µm², m2 to m4 62.5 → 62.1 µm² |
   | Double tail, direct, GF180MCU | 236 differ | 288 differ, box 293.8 µm² |
   | Double tail, SKY130 | 236 and 216 differ | the same geometry |

   - **Completions:** `draw()` completes as many orders either way on these
     blocks, none on the bank.
   - **DRC and LVS** are clean wherever the layered layouts differ.
   - **The SKY130 bank** moves only its middle channel's tracks, nearer the
     crossing; its rows are fixed, so its box stays the same.
   - **Rows:** the lowering states about a quarter as many for the bank and the
     double tail, and `draw()` takes slightly less time (up to about 15 %).
   - **The StrongARM's picture,** drawn since, changes 182 shapes on GF180MCU
     and 96 on SKY130, with boxes 236.2 → 230.8 µm² and 157.4 → 149.1 µm², and
     DRC and LVS clean. `draw()` completes one more order on each, and so lowers
     once more and takes about 12 % longer: two m2 to m3 vias that the expansion
     orders on m2, where they face, also need their m3 pads apart.
   - **The SKY130 bank failed at first,** with "contradictory geometry
     constraints", which read as the symmetry contradicting an order. The
     constraints held: HiGHS's presolve called one of the metric solve's
     tie-breaks infeasible, though the tie-break before it had found a point
     that met every row, and without presolve the solver finds the optimum. Only
     the solver without presolve may now call a metric solve infeasible ("The
     metric solve runs HiGHS 1.11.0, ..." in
     [decisions/routing.md](../../internal/decisions/routing.md)).

   Exact reproduction isn't on offer this way, and the compaction is small, but
   orders on every layer gain nothing in return, so pictures generate only
   layered orders (see [Decisions](#decisions)).

3. **Count-generic patterns move coordinate logic into the framework.** Examples
   are the mirror's diode connection and the OTA's middle spine. The block's
   picture then covers sizes the authored code rejects.

4. **Picture layouts solved several times slower than the authored ones.** The
   number of orders wasn't the cause: their rows were.

   - An order between two objects becomes a row for every pair of their shapes,
     and a wire's shapes include those of the vias at its ends. So one order
     between two columns made about 400 rows, and the bank's 180 orders made
     28,000. Nearly all of them repeat a pair of variables with a smaller
     distance; there were 923 distinct pairs.
   - The metric solve also built a dense matrix of all rows for each of its ~300
     MILPs (one per variable, for the tie-break), and checked each result row by
     row in Python.

   **Fixed** by keeping only the largest distance per pair of variables, and by
   building the solver's matrix once, sparse, and checking results against it as
   an integer product. The feasible set is unchanged, so in exact arithmetic the
   results are too, and every golden and geometry comparison matches. HiGHS
   isn't exact, though. A review's random probes found rare problems where
   dropping redundant rows changes its answer: an ambiguous "unbounded or
   infeasible", and once a worse optimum that presolve called optimal. No
   block's layout hits them. An answer still ambiguous after the solver's retry
   is now settled by a feasibility solve. Errors may read differently: one that
   lists every row's reason lists fewer, and a contradiction names the strongest
   of duplicate rows. The authored layouts got faster as well. Measured in one
   process, with expansion and lowering together:

   | Layout | Authored, before | Picture, before | Authored | Picture |
   | -- | -- | -- | -- | -- |
   | Bank, GF180MCU | 5.7 s | 43.0 s | 2.1 s | 1.9 s |
   | Bank, SKY130 | 5.4 s | 41.0 s | 2.3 s | 2.2 s |
   | Double tail, balanced, GF180MCU | 7.5 s | 43.9 s | 1.0 s | 2.1 s, 2 added orders |
   | Double tail, balanced, SKY130 | 6.8 s | 26.7 s | 1.2 s | 1.7 s, 1 added order |
   | Double tail, direct, GF180MCU | 5.3 s | 20.8 s | 0.9 s | 1.3 s, 1 added order |
   | Double tail, direct, SKY130 | 6.3 s | 11.6 s | 1.1 s | 1.0 s |

   Each order that `draw()` adds still costs one more lowering. A port of the
   solver to Rust isn't worth it at these times: before the fix, Python took
   about half; after the matrix change alone, HiGHS (already C++) did most of
   what remained.

5. **Follow-ups from the prototype:** formatter integration, layer-aware orders
   and agent read/edit/write tests are complete. Layer-aware orders compact the
   layouts rather than reproduce the double tail's authored geometry exactly;
   exact reproduction is no longer an objective.

### Agent tests

Five fresh agents each did one task with only the reference (pictures.md) and
the tools. They didn't read the implementation, this proposal or the git
history.

| Task | Result |
| -- | -- |
| Read the bank: 10 questions on labels, vias, crossings, ports and the crossover | All correct. It also predicted the four vias the symmetry check reports. |
| Read the double tail: 8 questions on the stack and the overlay | 7 correct. On the eighth it named the reported elements, plus a vdd port the check doesn't compare. |
| Move the OTA's `@out` from its column to the out-side collector's track | Correct on the first try; DRC and LVS clean. |
| Swap the bank's outc and outd columns | Correct, with the feeds redrawn to cross; DRC and LVS clean. |
| Write the current mirror's picture from its authored code | Identical geometry in all 11 cases on both PDKs, on the first try. |

They used about 410,000 tokens together. What they found hard is now in the
reference:

- when a label touching a via is an access, and when it is a collector's end
  contact;
- that runs as well as vias may stand one space from their label, and that runs
  pass through brackets;
- which wire a port exports: on a collector, the first segment, wherever the
  port stands; beside a stub of straps, the first strap (the code exported the
  last; it now exports the first, as a port after an annotation does);
- that annotations' straps aren't drawn even where they cross tracks, and that
  header names draw nothing, so swapping two letters moves nothing;
- how the symmetry check finds an element's image, and that it compares only
  ports on renamed nets.

The tooling findings have since been addressed:

- **Overlays may cover base labels.** This is supported: explain and the ruler
  print an overlay's lines under the base lines they draw on, and explain notes
  where an overlay covers text or metal without joining. It preserves both
  readings rather than merging them into one line or refusing the overlap
  (Composing pictures).
- **Column moves and swaps are built.** The test's swap had to redraw two
  channels by hand; `move-column` and `swap-columns` now perform these edits,
  and the ruler can print a window of columns. `swap-columns` makes the bank's
  swap, which draws with DRC and LVS clean on both PDKs.

### The StrongARM, ported by an agent

A fresh agent ported the StrongARM, until then laid out by the rows engine, with
only the reference, the tools and the other pictures as examples. Its picture
layout passes DRC, LVS and the block's whole spec after layout on both PDKs. It
took five versions of the picture and eight sweeps. Its outputs first crossed on
two tracks, in a cell 13 % smaller than the rows engine's on GF180MCU and 11 %
on SKY130, but the symmetry test failed it on the clock's coupling to the
outputs, whose difference cancelled the supplies' in the offset. They now cross
on three levels between two `vdd` tracks, which passes the symmetry test, in a
cell 2 % smaller than the rows engine's on GF180MCU and 2 % larger on SKY130
(the block's README has the measurements). It has since become the block's
default layout. What it found missing:

- **Nets named after a terminal.** The schematic names unnamed internal nodes
  after a terminal (`M1.d`), which a label couldn't write. **Fixed:** a label's
  kind is its last part (`M1.d.sd`), and symmetry declarations take a mapping
  for such names.
- **Pins that reach the cell's edge.** A run drawn to the picture's edge has a
  free end with no order, so the lowering ends it at its column's last via. The
  block extended the edge pins after drawing and replaced the drawn ones, as the
  resistor preamp does for its outputs. **Fixed:** an arrow at a run's end takes
  it to the cell's edge, and `draw()` checks the arrows against the schematic's
  edges (pictures.md, "Pins at the cell's edge"); the StrongARM's five edge pins
  end at arrows.
- **Contacts in a different order on each PDK.** A picture states one order, so
  the agent printed the contacts' x to find topologies that hold on both PDKs.
  **Since then,** explain lists each row's contacts with their x and compares
  the PDKs, and `draw()` checks the picture's left-to-right claims against the
  contacts (see pictures.md, "One picture on several PDKs"); the StrongARM's
  contacts contradict none of its claims on either PDK.
- **A collector's middle contact** is a contact for an odd count and a gap for
  an even one, so it can differ between PDKs.
- **Generated names in errors and pinned tests** (`via.L14C29`) change with any
  edit that shifts lines. **Fixed:** elements are named after the picture's
  column and line names (`via.C.latch+3`), and the StrongARM's channel lines are
  named (pictures.md, "How elements are named").
- **Drafting a 134-column picture** went through a script placing strings at
  columns; the parser, `check` and `explain` were quick and accurate.
- **A track that ends at nothing.** Every horizontal run ends at a via, a bend,
  a label or a port (only a vertical one may end at the picture's edge), so a
  picture can't draw the rows engine's crossing on four tracks, whose tracks run
  from each net's column to just short of the other net's step and end there.
  With each net's outer tracks joined by a column instead, the clock's metal
  below the crossing still coupled more to the lower middle track's net, and the
  outputs' couplings to the supplies differed, the two cancelling in the offset.
  That crossing passed the spec, but decided later than one on three levels,
  which the StrongARM uses (its decision in decisions/blocks.md). **Fixed:** a
  run may end at nothing where its image under a symmetry declaration holds it,
  and the lowering draws it as near its image as the orders allow (pictures.md,
  "Ends at nothing"); `strongarm_four_tracks_layout` draws the rows engine's
  crossing, and the block's README compares it with three levels. See also
  [What the rows engine draws that a picture can't](#what-the-rows-engine-draws-that-a-picture-cant).
- **Sizes that one picture can't draw.** The picture drew 54 of the 62 size
  variants that the block's golden test then pinned, where the rows engine drew
  60; of the 30 that Ledare's tests pin now (one more finger, twice the fingers,
  each half as wide, or twice the length), it draws 24. A label names one
  contact, so an NMOS latch with more fingers, which gives the internal node
  `M1.d` a second, fails; collecting them might draw it. Wider rows moved what a
  column must stand over past where it had to stand, five variants more, until
  rows stood for their own layers (gap 5 of
  [What the rows engine draws that a picture can't](#what-the-rows-engine-draws-that-a-picture-cant);
  the block's README, "The picture's layout", gives each). Wider reset switches
  on SKY130 failed only by the solver's false infeasibility, which the metric
  solve's re-solve without presolve fixes.

### Decisions

The implementation follows the decisions in
[decisions/routing.md](../../internal/decisions/routing.md): block code imports
the public pictures package, picture orders name the layers where their items
face, and `draw` completes and turns orders from the lowering's proof. The
reasons and rejected alternatives live there rather than in a second decision
list here. Pictures are the default wherever they can draw a block's routing
([All blocks](../../internal/decisions/blocks.md#all-blocks)).

The notation added during the prototype belongs to the implemented language
documented in pictures.md. The current reference and area decisions include the
later extensions too; the open proposals are identified in the gap audit below.

## What the rows engine draws that a picture can't

This audit describes the rows engine's routing as it was; commit 6e86266a7
deleted it (step 9 of composition.md). With ends at nothing, a picture draws the
rows engine's crossing on four tracks (pictures.md, "Ends at nothing"). To find
what else the rows engine draws that a picture can't, agents ported
`rows_check_test`'s cases whose nets cross the axis, and the preamplifier, to
pictures on the rows engine's rows, as close to the rows engine's layouts as
pictures allow, and checked both layouts of each through DRC, LVS, extraction
and the parasitic-symmetry check on both PDKs (the preamplifier has parameters
for gf180mcuD only). `crossing_cases.py` in the pictures package keeps the four
cases, once `rows_check_test`'s, which `:crossings_check_test_<pdk>` checks.

| Case | PDK | Rows engine: cell, worst | Picture: cell, worst |
| -- | -- | -- | -- |
| A latch | gf180mcuD | 5.62 × 10.23 µm, 0.50 | 4.70 × 10.22 µm, 0.57 |
|  | sky130A | 5.73 × 8.51 µm, 0.38 | 4.55 × 8.94 µm, 0.34 |
| A latch below its resets | gf180mcuD | 6.74 × 13.97 µm, 0.51 | 5.82 × 13.86 µm, 0.59 |
|  | sky130A | 6.99 × 11.61 µm, 0.32 | 5.81 × 12.32 µm, 0.37 |
| A cross-coupled quad | gf180mcuD | 12.34 × 20.98 µm, 0.46 | 11.44 × 20.87 µm, 0.41 |
|  | sky130A | 14.55 × 17.40 µm, 0.41 | 11.33 × 18.85 µm, 0.25 |
| Two quads sharing their loads | gf180mcuD | 15.70 × 33.95 µm, 0.43 | 14.62 × 34.96 µm, 0.41 |
|  | sky130A | 18.33 × 27.75 µm, 0.41 | 13.72 × 31.23 µm, 0.26 |
| The preamplifier | gf180mcuD | 22.50 × 28.37 µm, 0.58 | 22.50 × 28.26 µm, 0.59 |

"Worst" is the largest difference between a parasitic and its mirror image's, as
a fraction of the symmetry test's tolerance. The pictures' cells are as audited,
before gaps 4, 5 and 9 below were fixed, which say what the fixes changed. Every
layout passes DRC, LVS and the symmetry test. Each pair crosses on four tracks
of its own, the pairs stacked as the rows engine stacks them, and the steps and
stubs end with the rows engine's gaps. The pictures' cells are narrower (their
columns pack at the `m3` pitch) and on sky130A taller (their tracks' pitch, gap
4 below); on gf180mcuD they are as tall as the rows engine's, within 0.11 µm,
but for the two quads' (1.0 µm taller). On sky130A the latches' pictures first
failed the symmetry test, by 3.3 times the tolerance: native placement made the
taps reach from the rows' left end to at least x = 1 µm, as the 1 µm placeholder
taps that the rows are built with start at x = 0, so that a mirrored row
narrower than that had taps further right than left. **Fixed:** native taps span
the transistor rows (`rows/native.py`); no golden changed.

The preamplifier's picture became its layout later
(`blocks/preamp/preamp_layout.py`), on the same rows with gaps of its own, the
outputs crossing below the inputs and the inputs' columns drawn in an overlay
over the other nets' vias on their x (gap 3): 22.50 × 24.20 µm, worst 0.44 (its
README, "Layout").

The gaps found in the ports and the plan's statements (`rows/plan.py`) are
grouped by status below, keeping their original numbers for references. Gaps
with remaining limitations stay in the first list even where part of the
proposal is built.

### Not fully addressed

- **Gap 1: A pin over the cell's height.** The rows engine's pin is a port's
  whole column (`Port(reach="full")`, and every port's by default). A picture's
  port exports one wire, so a column through vias, drawn from `↓` to `↑`, is
  several, and the pin is one of them. *Proposal:* a port beside a column that
  reaches both edges exports the whole straight column as one pin; in the IR, an
  export of a straight run of segments, whose shape is the run's. **Done, for
  ports that say so:** a port marked `↕` (`║@vss↕`) exports the strap, through
  `Design.export(...,  run=True)` (pictures.md, "Whole columns"). Every such
  port, as proposed, changed the crossing cases' pins and failed the latch's
  symmetry check on sky130A (decisions/routing.md, "A port marked `↕` exports
  its whole column, end to end; ..."). A port that isn't a strap and that the
  schematic gives no edge may be drawn to one edge, which the rows engine
  refused: explain notes it, and `draw` doesn't refuse it
  (decisions/layout_library.md, "Where a parent joins a port is the schematic's,
  ..."), as the resistor-load preamplifier's picture drew its inputs and `ibias`
  to the bottom edge with no edge in its schematic until its review declared
  `edge="bottom"` (commit 64b0fff25). A port exports a wire, never a terminal,
  as `Design.export` may, and a run that ends at a port alone has nothing to
  hold its end, so a draft of the voltage divider's pictures drew its input's
  pin as an `m1` run from its first unit's terminal to the cell's edge, which a
  parent's `connect` can't join, as no `m1` run at a resistor's head holds its
  via's pad; its pins are `m3` straps now (commit f3db4c8a9;
  framework_feedback.md, "An `m1` pin can't be widened for `connect`").

- **Gap 2: Rails and landings.** The rows engine's tap rails span the cell, past
  its columns, and its supplies' columns land on them anywhere, between the
  row's straps too (the preamplifier's `vss` at ±4.48 µm between straps at ±3.04
  and ±6.08). Native taps span the rows only, and a picture lands a column
  beyond all of the rail's straps on its side, so the supplies land at the
  rails' ends and reach their columns on `m2` feeds (the preamplifier's `vss` at
  ±9.6 µm). *Proposal:* rail cells beyond a band's bracket extend the rail's
  `m1` to a landing there, and a landing is ordered against the straps whose
  contacts are on its side, not all of them. **Fixed:** a via with the rail
  drawn on both sides made two landings with opposite orders (`_landings` took
  both arms), which the lowering then couldn't solve; it now lands once. Where
  the row's contacts were strapped to the rail, `expand` then refused it, as the
  picture doesn't say which straps it stands between; the landings below
  replaced that refusal. **Done, the rail to the cell's edges:** an arrow on a
  rail's line, `←` or `→`, takes the rail on to the cell's left or right edge,
  as a wire as tall as the rail, and a rail named as a port (`@vss`) exports it
  there (pictures.md, "Rails to the cell's edges"), so that it continues into an
  abutting neighbour's rail. **Done, landings between straps and beyond a
  bracket,** without ordering a landing against the straps, which would have
  needed the picture to place them (an annotation places no contact): the
  lowering keeps a landing's `m1` pad within the rail, or within the rail's `m1`
  taken on, so the pad is the rail's metal, and its proof asks it no space from
  what else of the net touches the rail. A picture lands a via anywhere along a
  rail within the brackets, and the rail drawn beyond a bracket takes the rail's
  `m1` on to the landings there and to the edge (pictures.md, "Landings on a
  rail"; decisions/routing.md). `landing_cases.py` draws the preamplifier's tail
  and bias row on both PDKs, checked with DRC and LVS
  (`:landings_check_test_<pdk>`): `vss`'s pins land between its sources' straps,
  where the tail's pins bound them; a landing stands on a strap's foot, and
  another within `m1`'s spacing of one; and pins beyond the row land on the rail
  taken on. The inverter's supplies' straps land on its rails beyond its taps'
  ends, without its `m2` feeds and the 200 nm gap that they cost on sky130A
  (blocks/inverter). What lands on a rail is a via: no run of `m1` ends at one,
  so the voltage divider's last unit, whose end stands just above its row's
  rail, joins it through vias and `m2`, where its authored construction draws
  one `m1` wire (commit f3db4c8a9; framework_feedback.md, "A picture can't join
  a terminal to its row's rail on `m1`").

- **Gap 8: A via that two rows' straps share.** Where two rows' contacts don't
  face each other (the latch's resets and PMOS row on sky130A, 0.055 µm apart),
  the rows engine puts one via at their middle, rounded towards the axis. A stub
  lands in its own contact's lane. *Proposal:* a `•` on an `m1` run between two
  rows' labels is the shared via at their contacts' middle, with `m1` jogs. The
  folded cascode's lower sink row and upper input row face one channel, their
  folding nodes' contacts 0.46 µm apart (at -7.60 and -7.14 µm on gf180mcuD),
  nearer than a via's pitch: the rows engine collected both rows' on two tracks,
  the picture on three, one for the sink row's and two for the input row's
  (blocks/folded_cascode/folded_cascode_layout.py, between sink2 and quad1).

- **Gap 12: Columns a distance apart** (`Spacing(a, b, pitches=n)`). A picture
  states orders, not distances. *Proposal:* a declaration,
  `apart(("clk",),   ("outp", "outn"), pitches=2)`, that becomes orders with a
  least distance in the IR. **Built** (pictures.md, "Techniques"), as
  `spacing(a, b,   times=k)`: a whole number of each layer's least spacing, on
  every routed shape from `m2` up, on one layer, which the IR carries
  (`Design.spacing`) and the lowering keeps on its orders and in its proof,
  rather than orders that the expansion writes, which would miss the pairs that
  no order names. `finish` checks the drawn cell. The StrongARM's picture stated
  `spacing("clk", ("outp", "outn"), times=2)`, which took 4.8 and 14.5 % of the
  clock's coupling to each output in a cell 0.56 % larger on gf180mcuD, under a
  ceiling on that coupling in its spec, until its dummy switches' `clkb` track
  between them left it 4.2 to 4.5 aF, and both went (its README, "The clock and
  the outputs"); the mirror bank's picture keeps its shield, as the block that
  exercises one, though a spacing of `outd` from `ibias`, whose column already
  stands three columns away there, bought as little on gf180mcuD and nothing on
  sky130A (its README, "The shield"). A spacing holds on every shape of its
  nets, so it can't keep two nets apart in one place and adjacent in another:
  the resistor-load preamplifier's outputs, whose coupling to each other cost a
  draft 2.1 % of the bandwidth after layout that the picture as built has (775.4
  against 792.1 MHz), cross the axis on four adjacent tracks, which
  `spacing(("outn",), ("outp",), times=2)` would spread, so its picture keeps
  them apart elsewhere by order, an input's column between their columns and its
  sources' track between their tracks (commit 64b0fff25). *Proposal:* a spacing
  confined to some lines or columns.

- **Gap 17: A route that depends on the parameters.** The double tail's authored
  construction lands a supply's via beside the rail's outer strap where the rail
  has room for it, else beyond the rail on an `m1` extension. A picture can draw
  either landing, or any other that gap 2 allows along the rail, but it states
  one route for every size (finding 3 of the double tail), and can't switch from
  one landing to another as the parameters change. The double tail's picture
  lands each `vdd` via beside the outer strap, drawn at the rail's end, so of
  the 42 size variants of each that Ledare's tests pin (`framework_tests`: one
  more finger, twice the fingers, each half as wide, or twice the length) the
  picture draws 34 and the authored construction 37, the four that only the
  construction draws all failing there (the PMOS latch's or its tail's fingers
  doubled; on SKY130 either's width changed alone fails there too); any other
  landing would change what the picture draws at the parameter files' sizes. The
  construction's other choices that depend on the sizes are no gap: the picture
  draws the feedback at every size where the authored construction turns its
  branches to the axis side, as the picture's spine may stand over a gate's
  access, the pads of the vias that one run joins overlapping (gap 9), and the
  ground joints of straps at one x, which join. *Proposal:* not designed yet.
  The authored construction stays beside the double tail's picture, a procedural
  layout since its port, the block `double_tail_procedural`
  ([done/procedural_layouts.md](procedural_layouts.md), step 6b), as the example
  of such routes, and Ledare's tests pin them: the golden of its size variants,
  and DRC and LVS at the variants that take their other sides.

- **Gap 18: Two shapes of one net in one row that the proof needs apart.** The
  lowering's proof asks for every two shapes on a layer that the routing graph
  doesn't join to be kept apart, those of one net too, and `draw` completes only
  an order that the picture states between them. An annotation has no position,
  so a picture states none against its straps: the preamplifier's tail row with
  its bias diode strapped to its gate and the gate accessed for `ibias`'s pin,

  ```text
                             X
                    ibias.g↑ •
  tail    [ ibias.sd+g             ]  # M5 M0 | M0 M5
  ```

  fails with
  `tail.ibias.gate.access.via (m1, ibias) and   tail.ibias.sd.diode_bus (m1, ibias) lack a proven separation`,
  the access's via against the m1 bus that joins the drains' straps to the gate.
  So the preamplifier collects the diode's drains on an `m2` track of their own
  below the tail's, 22 µm long, which rises to the pin
  (`blocks/preamp/preamp_layout.py`): the limit's cost, not the idiom. An access
  of a contact above a row and one of the same net's contact below it, at one x,
  fail alike, though both have positions (the preamplifier's loads, `outn.sd↑ •`
  over the row and `outn.g↓ •` under it:
  `load.outn.gate.access.via (m1, outn) and load.outn.sd.access.escape   (m1, outn)`),
  where `draw` finds no order of the picture's between the two either. The loads
  are diodes in their schematic, so their notation is `outn.sd+g`, with only the
  gate accessed, which draws. The current DAC's M0 drains, accessed below their
  rows into their pairs' channels with the gates accessed above, at one x, fail
  alike
  (`r5.ibias.gate.access.via (m1, ibias) and r5.ibias.sd.access.escape   (m1, ibias)`),
  and collected below their rows instead, against the gate access's notch
  (`$native_notch:r5.ibias.gate.access:0`); accessed over their rows, toward the
  gates, they lower (commit 955e74c2f). `draw` finds no order because
  `Expansion.relate` finds no extent for an access's escape, where a collector's
  escapes take their collector's, nor for a notch. It is kin to the notch that
  gap 5's fix fills between a gate access's pad and a same-net drain strap. A
  join between two rows' facing contacts, one of which a collector takes too,
  fails alike: the resistor-load preamplifier's reference drain joined to the
  replica's middle source on the axis (`ref.sd↕`) gives
  `replica.ref.sd.collect.via1 (m1, ref) and   reference.ref.sd.join (m1, ref) lack a proven separation`,
  the collector's via against the join's strap on the same contact; a stub from
  the drain to that via draws (commit 64b0fff25). *Proposal:* the proof takes
  two shapes of one net that touch or overlap as one conductor, or the lowering
  fills between them as it fills that notch; or an access's escape and its notch
  take the access's extent, so that `draw` orders them as drawn. Since step 10's
  first MR of proposals/done/lowering.md, the completion offers every relation
  that keeps two objects apart and reads no extent (decisions/routing.md, "A
  picture's layout completes its orders in the lowering's solve, ..."), so such
  a pair is completed where any relation fits; the blocks keep the workarounds
  above, which nothing has tried without.

- **Gap 19: Row gaps that the routing needs.** **Built:** room estimates and
  derived `auto` / `at_least` gaps between rows and frames, with images' row
  gaps held equal under the picture's symmetry. The remaining limitations are
  the reporting and semantics of gaps between frames: nothing identifies which
  rule widened a gap, or warns that a pinned gap can narrow when changed row
  heights reduce the clearance that the rules require (framework_feedback.md,
  "Nothing says what set a gap between frames" and "Nothing says that the rules
  set a pinned gap between frames, ..."). This entry keeps the two-step design
  and adoption history below.

  Originally, a picture was lowered onto rows placed at the gaps the layout
  stated (`Layout.place_rows(...,   gaps=[...])`), and the lowering never moved
  a row. Where a channel was too small, it failed (no room, a lacking proven
  separation, or contradictory constraints), and the author widened a gap and
  tried again: the OTA's gaps came from a gap sweep (`routing_gaps_nm`), the
  preamplifier's and the inverter's (200 nm on sky130A, 20 nm more on gf180mcuD)
  by trial. Each declared variant's sizes would need the same tuning
  (proposals/done/block_instances.md). *Proposal:* two steps, each keeping every
  row's order and its x. First, a lowering that fails for lack of room reports
  the least extra gap that would fit, by the pair of rows. Then the gaps become
  variables of the lowering's solve, the stated gaps their lower bounds (or
  `auto`), the cell's height minimized; the rows' own vertical rules (wells,
  implants, taps), which native placement checks for the gaps it is given, enter
  the solve. A gap the layout pins stays exact, so that a layout can be held
  still. This revisits the current mirror's choice to reserve its channel rather
  than search placements during lowering (decisions/routing.md). Reordering rows
  or fingers stays a placement solver's job. With frames of rows side by side
  (commit 5817c7c83), each frame's gaps are derived so, every row's x kept
  within its frame, and the frames placed again aligned; and since
  composition.md's step 6 (commit 1fa1ad132) the gaps between frames too, the
  frames placed again by the rules at their new heights, at least the room's
  gaps apart. So between frames the room's gaps are least values, which the
  rules there may widen, and nothing says which rule did (framework_feedback.md,
  "Nothing says what set a gap between frames"); and a pinned gap between frames
  may narrow when they are placed again, as the rules there ask less ("Nothing
  says that the rules set a pinned gap between frames, ..."). **Built, the first
  step:** a conflict that relates coordinates across native rows ends with the
  least gaps at which the constraints hold, each row's order and x kept, as
  `place_rows` takes them (lowering.md, "When constraints contradict";
  decisions/routing.md, "A lowering that can't hold on native rows says what
  room between them it needs"). They are the least for the lowering's
  constraints, the orders that `draw` added at those gaps among them: the layout
  may draw with less, and the proof may then want orders that need more, which
  the next error gives. Where orders that `draw` turned left to right fail so,
  the error gives the room that the last of them need by line. No lowering that
  holds changed. The measurements, on the preamplifier, the StrongARM, the
  mirror bank, the OTA, the inverter and `landing_cases`' TRACK, are in commit
  b03f840ed's description and pinned by their tests. **The second step's
  design.** A gap that `Layout.place_rows` is given as `at_least(n)`, or `auto`
  (`at_least(0)`), is one that the lowering may widen; `auto` is the normal
  form, and what no gaps given mean; a number stays pinned, as every gap is now,
  so that what a stated gap means doesn't change. (Numbers as lower bounds, the
  wording above, would change it: the OTA's sweep's `tighter` variant, which
  doesn't fit on sky130A, would draw there as a wider variant, under its name,
  rather than fail.)

  - *How the gaps enter the solve.* Placement puts each row as near as `n` and
    the rules let it, and the lowering solves there, the rows pinned, as now: a
    layout that fits draws what it did, at no cost. Where the constraints can't
    hold, the first step's room, with the pinned gaps held as they are, is the
    solve whose variables the gaps are; where it widens only free gaps, the
    layout places the rows again at its gaps (their shapes, implants and wells
    anew) and the lowering solves again there, pinned, as for those gaps stated.
    `draw` lowers a picture at one placement as now, completing and turning
    orders, and where that fails for room, places the rows again and draws from
    scratch, without the orders that it added on the nearer rows, so that
    derived gaps draw what they draw stated. It widens them by the room of the
    picture's own orders and of those that it added that the failing constraints
    name, as the others, which it added on the nearer rows, wider rows may not
    need: the room that counts them asked 100 nm more of the StrongARM's pair's
    channel on gf180mcuD than the picture draws in. The gaps grow in steps, each
    the least that the constraints of the last try need; where the picture draws
    first, it may draw with less in a gap that an earlier step widened.
  - *Height against the other objectives.* Lexicographic: the rows' span first,
    then each row as low as it can be, from the bottom up, in the room's solve;
    then, at those gaps, the lowering's objectives as they are (wire length, the
    cell's extent, the tie-breaks). No gap is traded for wire length, and a fit
    at the stated least keeps it. A turn costs no height, so `draw` turns orders
    by line before it widens a gap for them. The span is the height that the
    gaps decide: what stands above the top row and below the bottom one moves
    with them.
  - *The rows' vertical rules.* As the first step's room has them: placement at
    the least gaps keeps every rule that keeps rows apart (layer spaces,
    implants, wells, wells' spacing), and wider gaps keep them, so each free gap
    is at least as placed; the latch-up distance, the one rule that keeps rows
    together, bounds each transistor row's distance from the tap row that
    reaches it nearest as placed. Placing the rows again checks the taps' reach,
    as placement does.
  - *Nothing else moves.* The layout refuses to place the rows again once
    anything else was drawn after `place_rows`, which would no longer stand
    where the rows are; a lowering's pins and objects of the routing's own move
    with the row whose envelope holds them.
  - *Rejected:* numbers as lower bounds (above); the rows' offsets as variables
    of every solve and of the proof, which would then have to hold at every gap
    above the bound rather than at the one drawn; a weighted sum of height and
    wire length (a unit to choose, and a gap that fits could grow); widening
    before turning (the double tail's N beside K on sky130A costs no height, and
    above it 0.125 µm); keeping `draw`'s orders across a new placement (the
    layout would depend on the gaps tried on the way); trying gaps by lowering
    again (a lowering a try, and no least); the lowering choosing which tap
    reaches a row (a disjunction); moving rows in x, or reordering rows or
    fingers (placement's). **Built, the second step,** as designed (layout.md,
    "Rows"; decisions/routing.md, "A gap between native rows is pinned, or at
    least a value, ..."). The preamplifier's gaps are all `auto`; the inverter
    keeps its own, as the routing needs no more than the rules' and its 180 nm
    on gf180mcuD are the buffer's. The measurements are in commit abd7c4237's
    description and pinned by the tests. **Adopted by the picture blocks**
    (commit be62d729c): the current mirror's channel, the OTA's, the mirror
    bank's and the double tail's gaps, the authored construction's too, are
    `auto`, as the preamplifier's and the power switch's were, each requalified
    against its unchanged spec, and the inverter states only its least on
    gf180mcuD, `at_least(180)`, for the buffer. The measurements are in commit
    be62d729c's description. **Adopted by the StrongARM** (commit d631136fc),
    both its pictures, once a picture's point that is its own image is held on
    the axis (decisions/routing.md, "A point that is its own image is held on
    the axis"), as at `auto` its clock's column drifted off it on gf180mcuD: its
    gaps are `auto`, since the ceiling on the clock's coupling into the outputs
    that set one on gf180mcuD went (strongarm_layout.py, `place_strongarm`).
    Requalified against its unchanged spec; the measurements are in the MR's
    description.

- **Gap 20: A collector of one side of a row's bundle.** A collector takes all
  of a row's contacts on its net, its whole bundle (pictures.md, "Labels"),
  where the rows engine collects a mirrored row's contacts of a net on each side
  of the axis on tracks of their own (`f1(L)`, `f1(R)`). The folded cascode's
  folding nodes are on both sides of the axis in each of its sinks' and input
  pair's rows, three drains a place, and its mirror's drains on both sides of
  its row, so its picture labels each of those contacts on its own, 48 labels on
  stubs for the folding nodes and 8 accesses for the mirror's drains, which runs
  join to each side's column (blocks/folded_cascode/folded_cascode_layout.py).
  The picture then draws the parameter file's finger counts only, which the
  layout checks before it places the rows (`drawable`), where the rows engine
  drew any. The resistor-load preamplifier's quad, four fingers a place, labels
  each of its two drains a place on its own too, 16 stubs joined in pairs, and
  draws the parameter file's sixteen fingers of each input transistor only
  (commit 64b0fff25). *Proposal:* in a mirrored row, a collector whose labels
  stand on one side of the axis's column takes that side's contacts of its
  bundle, so that each side's track collects what the rows engine's does, at any
  finger count; a picture whose collectors cross the axis keeps the whole
  bundle.

- **Gap 21: A large picture's lowering time.** The timings below record commit
  8e2d7b1b9 and Commit b4b63650e, before later changes to cuts, matching, G13
  and the metric solver; they are historical comparisons. The current metric
  solve uses CP-SAT behind a native boundary, starts each solve after the first
  from the point before it, and skips tie-breaks fixed by paths of differences
  as well as equalities (commit 2d555d169;
  [The lowering](../../internal/decisions/routing.md#the-lowering)). Repeated
  whole-graph lowering and individual clearance/tie-break solves remain costs.

  The folded cascode's picture, 82 lines by 309 columns over fifteen rows, drew
  in 40 lowerings deriving its gaps (`auto`), 178 s on a quiet machine, and in
  10 at those gaps stated, 44 s, where the rows engine drew the block in about a
  second. At that time, a lowering broke the metric solve's ties with a solve
  for each of its 1,260 variables, proved apart every pair of shapes, and
  checked its differences for a cycle in as many passes over every edge as it
  has variables, wherever its orders contradicted. **Done:** the rule-space
  cache (`Tech.spaces`, commit 7e49f0a71, 209 to 178 s), and the lowering's own
  time (commit 8e2d7b1b9), every layout the same:

  - a tie-break that the rows settle isn't solved, and the others are solved
    over the variables not yet fixed (decisions/routing.md, "The metric solve
    breaks its ties in the graph's order"): 190 smaller solves for the 1,259 of
    a full lowering;
  - the separation proof asks only pairs on facing layers, and only the sides on
    which the chosen coordinates keep them apart ("A clearance proof is sought
    only where the chosen coordinates keep the shapes apart"), and its
    difference closure runs between the classes of variables that equalities
    tie, 370 for 1,260;
  - the cycle check stops once its passes repeat, after 11 to 19 of 1,260, with
    the cycle that all of them would lead to ("An infeasible lowering reports a
    conflict, ...");
  - the accesses' bounds don't prove a landing clear of metal outside its lane,
    which bounds nothing, and building the constraints looks up what it found by
    scanning the graph.

  **Done** too (commit 34a423022): the checks in other processes no longer draw
  the layout again. The layout action writes, beside its GDS, cells, netlist and
  circuit, the golden test's canonical `Drawing` (golden.proto, binary), with
  what only a drawing in progress knows (`Layout.drawn`, `Layout.describe()`). A
  block's golden test, and a variant's, reads each process's `Drawing`, and
  recognises the fingers in its cells and circuit; the matching test reads the
  cells (`cell.from_library`) and builds the schematic; the spec checks and the
  planning of their simulations, before layout too, take the cells as an input
  of their actions, for the layout's size (`layout().area`) and `places.attach`.
  What no layout action draws is still drawn in process: the layouts kept beside
  a block's (the StrongARM's four tracks, the double tail's authored
  construction), the size variants, Ledare's picture tests, a sweep's variants
  and explain; and so are a parent's children's cells in its matching test. The
  choice was the user's: a layout that can't be drawn fails its layout action,
  and with it the golden, matching and spec checks and their planning, which
  fail to build, rather than only the tests that measure it (decisions/specs.md,
  "Area, power and delay"), so as not to draw the layout again in the usual
  case, where it draws. After a comment's change to the folded cascode's layout
  file, back to back at a load average of 4 to 19, its matching and spec checks
  took 0.9 to 1.1 s each rather than 29 to 36 s, and its golden test, which
  reads files that the change left as they were, was a cache hit rather than 32
  s; the first rounds of their planning took 1.6 and 1.9 s rather than 32 s, and
  the four checks 30 s from the change, the layout action's 26 s among them,
  rather than 105 s. A `bazel test //...` after a comment's change to
  `layout.py`, which every layout, check and planning action depends on, run so
  that neither side could reuse the other's actions, took 6,403 s of its
  actions' CPU rather than 7,777 s (its planning 1,762 s rather than 2,784 s),
  and 463 s of wall time rather than 495 s, as its critical path is the folded
  cascode's picture test, which draws in process.

  **Done** too (commit b4b63650e): the lowerings that `draw` repeated. At
  `auto`, the folded cascode's rows were placed six times, each placement
  lowered again for each pass of orders that `draw` added and turned; stated in
  the expansion from the start, the 106 orders that it added gave the same
  layout in 2 lowerings rather than 40. The expansion ordered each item below
  only the first item that its scan found on the nearest line above it; it now
  orders it below every item that faces it there (decisions/routing.md, "A
  picture's item faces every item that faces it on the nearest line above it"),
  so that the rows' first room counts their orders: the folded cascode places
  its rows three times, in 19 lowerings, and `draw` adds 40 orders, 32 of them
  between diagonal neighbours, which no rule of the expansion can tell from the
  many that never come close. Of the 106, 2 were between two vias that one
  column joins, the rule that this gap proposed: stated alone they cut 40
  lowerings to 34, and with the new rule nothing more, whose orders prove those
  vias apart. Lowering without the tie-breaks where the proof is to fail drew
  every block's layout the same, but took longer, 43.5 s rather than 29.5 s at a
  load average of 25: the separations at an untied point ask more of the
  metric's clearance queries, and a lowering whose proof holds is lowered twice.

  The picture blocks' draws, through `LayoutGenerator.draw`, back to back on a
  quiet machine of 32 cores, at a load average that fell from 5.3 to 1.7 during
  main's and was 1.6 to 1.7 during commit 8e2d7b1b9's; and commit b4b63650e's
  twice, back to back with Commit 8e2d7b1b9's, at 1.4 to 2.9 (the slower of each
  pair):

  | Block | PDK | Lowerings | main | commit 8e2d7b1b9 | Lowerings, commit b4b63650e | commit b4b63650e |
  | -- | -- | -- | -- | -- | -- | -- |
  | folded cascode, `auto` | gf180mcuD | 40 | 182.1 s | 24.6 s | 19 | 10.2 s |
  | folded cascode, gaps stated | gf180mcuD | 10 | 44.7 s | 6.6 s | 10 | 5.6 s |
  | StrongARM | gf180mcuD | 9 | 5.4 s | 1.2 s | 9 | 1.1 s |
  |  | sky130A | 18 | 6.5 s | 1.5 s | 18 | 1.6 s |
  | StrongARM, four tracks | gf180mcuD | 9 | 6.2 s | 1.3 s | 9 | 1.3 s |
  |  | sky130A | 18 | 7.2 s | 1.7 s | 18 | 1.8 s |
  | preamplifier | gf180mcuD | 6 | 5.4 s | 1.0 s | 6 | 0.9 s |
  | low-offset OTA | gf180mcuD | 5 | 3.5 s | 0.7 s | 3 | 0.4 s |
  |  | sky130A | 6 | 8.6 s | 1.5 s | 4 | 1.0 s |
  | double tail | gf180mcuD | 8 | 1.8 s | 0.4 s | 8 | 0.4 s |
  |  | sky130A | 10 | 2.4 s | 0.6 s | 10 | 0.5 s |
  | mirror bank | gf180mcuD | 2 | 1.5 s | 0.4 s | 2 | 0.3 s |
  |  | sky130A | 2 | 1.8 s | 0.5 s | 2 | 0.4 s |
  | power switch | gf180mcuD | 2 | 0.5 s | 0.1 s | 2 | 0.1 s |
  |  | sky130A | 2 | 2.1 s | 0.4 s | 2 | 0.4 s |

  The OTA, the current mirror and the inverter took 0.3 s or less on both, and
  the double tail's authored construction 1.0 to 1.2 s, now 0.2 to 0.3 s. Four
  of the blocks' layouts moved by 35 to 100 nm, each requalified against its
  unchanged spec (commit b4b63650e's description): the folded cascode's and the
  preamplifier's within their boxes and gaps, and the low-offset OTA's channel
  of its inputs' crossing, 40 nm narrower on gf180mcuD and 35 nm wider on
  sky130A. So did the layout that the folded cascode's README compares at the
  supplies' least widths, which no suite checks: its gap between vss_tail and
  the tail 350 nm rather than 400, the cell 50 nm lower, in 13 lowerings rather
  than 21. An order that the expansion states holds whether the proof needs it
  or not, so it may cost room that `draw` wouldn't have (decisions/routing.md,
  "A picture's item faces every item that faces it on the nearest line above
  it", says how). Drawn both with the rule before commit b4b63650e and with
  commit b4b63650e's, the picture blocks and their size variants, each
  `MosfetSize` field of their parameters with one more finger, twice the
  fingers, 3/2 and 2/3 of the width, twice the length or twice the multiplier,
  315 drawings in all (95 more that both refuse alike), moved only the
  low-offset OTA's in area or gaps, all 30 of its drawings: on gf180mcuD 11 a
  gap 40 nm narrower and 3 up to 150 nm wider (at most 0.59 % of the area, with
  twice the input pair's fingers), on sky130A 16 a gap 35 nm wider (at most 0.11
  %). Each of its moves comes from three orders of its pair's upper row below
  its own gates' accesses (gap 22), without which it draws as before commit
  b4b63650e; the other orders that commit b4b63650e states which the layouts
  before it neither stated nor added, a median of 25 a drawing and at most 67,
  cost these drawings no area or gap, which holds for this corpus and not beyond
  it. The folded cascode's 26 drawings took 784 s and 980 lowerings before
  commit b4b63650e, 357 s and 470 with it. *Left:*

  - `draw` lowers the whole graph again for each pass of orders that it adds
    (`_completions`), and places the rows again where their room doesn't fit
    (`_needs`). At commit b4b63650e, 32 of the folded cascode's 40 added orders
    were between diagonal neighbours, which the expansion couldn't distinguish
    from the many that never came close. Keeping completions across new
    placements was subsequently tried and rejected: it can draw a different
    layout from the same gaps stated ("A gap between native rows is pinned, or
    at least a value, ..." in the area decisions).
  - The clearance queries and tie-breaks that remain are the solver's own
    solves, now CP-SAT's, behind a native boundary. The earlier SciPy call
    timings above do not describe the current solver.

- **Gap 22: A row's orders against the vias that its own contacts escape to.** A
  row faces what stands on the nearest line above it, and an item below it faces
  the row where the row's last line is the nearest above the item: among them
  the row's own contacts' accesses and collectors. The expansion orders the row
  against a collector's track that rises to a column through the column's via,
  which keeps the track off its row, against one that doesn't through its first
  via, and against an access through its landing, on the row's own layers, which
  keeps the via's `m1` pad an `m1` spacing off the row's bound, its own
  contact's metal included, though the contact's escape keeps it clear of the
  row's other metal already. Which of them it orders depends on what stands
  nearest: before commit b4b63650e, where its own collector or access was the
  first item that the scan found (gap 21), and since, wherever it stands on the
  nearest line, which costs the low-offset OTA's channel of its inputs' crossing
  up to 150 nm on gf180mcuD and 35 nm on sky130A, the only moves of commit
  b4b63650e's corpus in area or gaps (gap 21). Not ordering a row against them,
  a probe of commit b4b63650e found, on the picture blocks at their own sizes:
  without the accesses' orders, the double tail 75 nm lower on gf180mcuD, the
  preamplifier 150 nm lower and the low-offset OTA's gaps as they were before
  commit b4b63650e; without the collectors' too, the current mirror 12 to 13 %
  lower (its collector's channel 160 nm rather than 670 on gf180mcuD, 65 rather
  than 470 on sky130A), the power switch 20 % (its two channels 0 rather than
  1565 and 1675 nm) and the folded cascode 1.85 µm, as each collector's track
  then lies over its own row. None of these layouts is evaluated: no DRC, LVS,
  symmetry, matching or spec ran on them. The rows engine kept its tracks in the
  channels between its rows, as a picture draws them. A track over matched
  devices couples to their gates and diffusions and can disturb their matching
  and symmetry, so a track over its own row is likely a technique that a picture
  states, for the rows or the tracks that it names (concepts.md, "Where layout
  is going"), which the symmetry and matching tests judge, rather than a default
  that moves every picture's tracks; an access's landing on its own contact,
  which puts nothing of another net between them, is nearer a rule's fix.
  *Proposal:* none yet; evaluate the accesses alone first, then a statement for
  tracks over their own rows, each with the blocks' symmetry and matching tests
  and the spec after layout.

### Supported limitations

- **Gap 11: One order on both PDKs.** A picture states one order, and native
  contacts can stand in another order on each PDK. Block code may choose a text
  per PDK; explain compares their meanings and `draw` checks the claims against
  each PDK's contacts. No new notation is proposed. The audit's quad had one
  picture per PDK (the sky130A one drew on both, 2.4 µm wider on gf180mcuD). The
  low-offset OTA instead uses collectors, landings and diode annotations to
  absorb differences in counts and places in one picture. Capacitor terminals
  also differ in metal (`m4` on SKY130, `m5` on GF180MCU), so the Miller OTA's
  compensation routing uses a text per PDK.

### Addressed

- **Gap 3: A via under another net's column.** The rows engine runs `m3` columns
  over other nets' `via1`s in the same contact lane (the quad's `b` on the axis
  over the bias and `vdd` vias, the inputs' columns over the outputs' vias). A
  cell holds one glyph, and a via joins every run that touches it, so the
  pictures drew the via beside the column, and the symmetry check reported it as
  having no image (the StrongARM's clock via, the latch's `vdd` via below its
  resets, the two quads' `vdd`, `vss` and `bias` vias). The lowering put it
  under the column all the same: an access lands in its contact's lane, and the
  expansion orders nothing between items that share no layer. *Proposal:* a
  glyph for a via that a column of a higher layer passes over without joining,
  and no order between the two. **Fixed** without a glyph: on the axis, the
  via's `m1` stub and its label are under the column too, which no glyph can
  hold, so the column is drawn in an overlay, which passes over them without
  joining (pictures.md, "A run over what it doesn't join"), and an overlay's
  column rising from a collector's via is its spine. `draw` refuses a via drawn
  beside a column at its own x, on a line that the column spans, as these were
  (pictures.md, "One picture on several PDKs"). The StrongARM's two pictures,
  the latch below its resets and the two quads draw the same shapes as before,
  and their symmetry reports lose the vias.

- **Gap 4: Tracks a pitch of `m2` apart.** Where two tracks rise to column vias,
  the expansion orders the vias (`_against`). With orders on every layer, as at
  first, the lowering separated every layer that their pads share, `m3`
  included, wherever their x, so that the tracks were an `m3` pad and its
  spacing apart, 0.66 µm on gf180mcuD and 0.63 µm on sky130A. Since commit
  54ade08dd a picture's orders name the layers where their items face, which
  brings most tracks to `m2`'s pitch (the four tracks' outer pairs 0.56 and 0.42
  µm apart): the table's cells are 0.2 to 1.7 µm lower than with orders on every
  layer, the crossing cases' on gf180mcuD 0.4 to 1.6 µm narrower too, and the
  StrongARM's four tracks' 17.81 and 15.705 µm tall rather than 18.21 and 16.545
  µm. Where the two tracks' first column vias are on one column of one net,
  which joins them, the expansion still orders them, and the four tracks' middle
  two stay 0.66 and 0.63 µm apart. *Proposal:* no order between two vias that
  one column joins. **Fixed:** the expansion orders no two vias that one column
  joins: the column's wire puts one below the other and joins their `m3` pads,
  and the proof still covers their other shapes, through the orders of the
  tracks that they join, or an order that `draw` adds on any layer but the
  column's. The four tracks are all a pitch of `m2` apart, 0.56 and 0.42 µm, and
  the StrongARM's four tracks 17.70 and 15.415 µm tall; its three levels are
  0.01 and 0.08 µm lower, and the crossing cases 0.10 to 0.30 µm (gf180mcuD) and
  0.21 to 0.63 µm (sky130A).

- **Gap 5: Rows as obstacles of every layer.** A column outside a band's
  brackets is kept from the row's active area by the largest spacing of any
  routing layer, though `m3` never meets diffusion: on sky130A a column there
  made the quad infeasible, and column vias between a row and a tap cost 125 nm
  of each channel. The pictures draw such columns inside the brackets. Layered
  orders don't change it, as a row faces on every layer. *Proposal:* a row's
  obstacle carries only the row's own layers (diffusion, poly, contacts, `m1`).
  **Fixed:** a native row's bound stands for the row's own layers
  (`NativeRows.object_layers`, which the lowering takes as `object_layers`), so
  an order against a row keeps an item's `m1` `m1`'s spacing off it, and its
  other shapes a grid, on their side; authored routing takes them too. The
  sky130A quad's inputs' columns, N and P, now stand outside the load's and the
  tail's brackets, beside those rows, as they are (infeasible on every layer,
  and the same 11.20 × 18.295 µm cell), and the latches have the rows engine's
  600 nm gaps on sky130A, 0.38 and 0.12 µm lower. Elsewhere: the double tail's
  authored default and pictures 0.55 µm (gf180mcuD) and 0.59 µm (sky130A)
  narrower, the bank's 0.28 and 0.30 µm, the StrongARM's three levels 0.09 and
  0.13 µm lower and its four tracks 0.09 and 0.13 µm, the crossing cases on
  gf180mcuD 0.05 to 0.18 µm narrower or lower; the OTA's routing moves within
  its cell. Where the row's spacing kept two routes apart by accident, `draw`
  completes orders (the bank's output collectors against its ground's, the
  double tail's latch outputs against its gates' accesses on sky130A), and the
  lowering fills a notch that a gate access's pad leaves by a same-net drain
  strap (the bank's diode).

- **Gap 6: One track for two rows' contacts.** The rows engine collects the two
  quads' lower quad's `t` and the tail's on one track. A collector takes one
  bundle. *Proposal:* a run between labels of two facing rows
  (`t.sd↓  ━━━ t.sd↑`) collects both. Such a run was read as the first label's
  row's collector alone, which `finish` then reported as an open, and then
  refused. **Fixed:** it collects both rows' contacts onto one track
  (pictures.md, "One track for two rows"), without new notation: the track's
  contacts are both rows' together, left to right, to which the first, last and
  middle rules apply, each label standing for its row's and escaping on its
  side. A track draws a via on each contact, so the two rows' neighbours must
  stand a via's pitch apart (0.52 µm on gf180mcuD, 0.40 µm on sky130A): `expand`
  refuses windows that overlap, and `draw` contacts that the lowering's proof
  can't keep a via each apart on, naming both; one via for both is gap 8. In the
  IR, `collect` takes a side per contact. The two quads draw it so, the track
  below the lower quad taking the tail's `t` too (the columns that cross the
  tracks left out):

  ```text
  before   •━━━━━• t.sd↓━━━━━━━━━━━━━━━━━━━━━━━━━t.sd↓ •━━━━━•
           ║                                                 ║
           •━━━━━━━━━━━━━• t.sd↑━━━━━━━━t.sd↑ •━━━━━━━━━━━━━━•
  after    •━━━━━• t.sd↓━━━━━━━━━━━━━━━━━━━━━━━━━t.sd↑ •━━━━━•
  ```

  That channel holds a track fewer: the least gap that the picture fits in falls
  from 2390 to 1830 nm on gf180mcuD and from 2180 to 1760 nm on sky130A, by
  `m2`'s pitch, and the cell, now drawn with that gap, is 14.42 × 33.12 µm
  rather than 14.42 × 33.68 (14.42 × 34.57 with the gap it had) on gf180mcuD,
  and 13.04 × 29.025 µm rather than 13.04 × 29.445 (13.04 × 30.465) on sky130A;
  the rows engine's are 15.70 × 33.95 and 18.33 × 27.745 µm. Its closest
  neighbours on the track, on sky130A, are 0.43 µm apart. It passes DRC, LVS and
  the symmetry test. Of the blocks' pictures, only the StrongARM's has one
  bundle of two rows facing one channel, the latch's and the pair's internal
  nodes, `M1.d` and `M10.d`, and it can't share a track: the latch's contact
  stands 0.11 µm from the pair's outermost on both PDKs, their windows
  overlapping, which `expand` refuses. It would gain nothing either, as the
  pair's track shares its level with the clock's jog already. The OTA's load and
  pair face the same way, the bank's facing collectors are of different nets,
  and the double tail's quad has no picture.

- **Gap 7: A column landing on a collector between contacts.** Every `•` on a
  collector is a contact or its spine, so the preamplifier's tail track, which
  joins the tail's six drains and two columns, A and Z, between the first two
  drains and the last two, is six labels with stubs, each drain on a via of its
  own on the track (`blocks/preamp/preamp_layout.py`;
  `framework_tests/preamp_picture_test.py` checks where A and Z land).
  *Proposal:* a via where a column of another layer meets a collector's track
  lands on the track, between the contacts the text puts it between. **Done,
  differently:** the text can't place it so, and a landing, `◆` (ASCII `%`),
  stands on the track where its column stands, its pad the track's metal, as gap
  2's landings stand on a rail (see
  [Gap 7](#gap-7-a-column-landing-on-a-collectors-track) below, and pictures.md,
  "Landings on a track"). The preamplifier's tail is one collector of its
  drains, which A and Z land on, and draws the same layout; `landing_cases.py`'s
  TRACK lands two columns between a track's contacts, through DRC and LVS on
  both PDKs.

- **Gap 9: Vias joined by a run whose pads overlap.** The rows engine's crossing
  columns stand 0.09 µm off their contacts, one `m2` pad covering both vias; a
  picture's `•━•` keeps the two pads a spacing apart, so the latch's columns
  stand at ±1.04 µm rather than ±0.89 µm on gf180mcuD. *Proposal:* let the pads
  of two vias that one run joins overlap. **Fixed:** no order kept them apart
  (the expansion orders no two vias that a track joins on its layer, and on
  gf180mcuD their pads overlapped already) but the run's minimum area: the
  lowering made a run long enough for its wire alone to meet its layer's, 0.24
  µm between the vias on gf180mcuD and 0.345 µm on sky130A, not counting the
  pads at its ends, which are one conductor with it. It now counts them
  (lowering.md, "Lowering boundary and limits"). The latch's columns stand 0.14
  µm off their contacts on gf180mcuD (±0.94 µm), where the pads and the wire
  just meet `m2`'s area, and 0.145 µm on sky130A (±0.63 µm), where the column's
  via's pad meets it alone and `m3`'s spacing from vdd's landing holds the
  column: nearer than the rows engine's 0.19 µm there, and on gf180mcuD 0.05 µm
  further, as the rows engine draws `m2` past both pads. The crossing cases are
  0.20 µm narrower on gf180mcuD and 0.40 to 0.68 µm on sky130A, as tall as they
  were:

  | Case | gf180mcuD | sky130A |
  | -- | -- | -- |
  | A latch | 4.70 → 4.50 × 10.03 µm | 4.55 → 4.15 × 8.345 µm |
  | A latch below its resets | 5.82 → 5.62 × 13.71 µm | 5.81 → 5.41 × 12.055 µm |
  | A cross-coupled quad | 11.26 → 11.06 × 20.58 µm | 11.20 → 10.74 × 18.295 µm |
  | Two quads sharing their loads | 14.62 → 14.42 × 34.57 µm | 13.72 → 13.04 × 30.465 µm |

  The picture blocks' cells keep their size, some columns nearer the contacts
  that they land on (the StrongARM's outputs 0.255 µm nearer on sky130A). Where
  the pads come within a spacing without overlapping, the lowering's fill
  between two pads on one run closes the notch (the StrongARM's outputs on
  sky130A, 25 nm). Two consequences needed changes: on sky130A, the double
  tail's picture, whose N column the shorter runs let stand anywhere near the
  clkb riser K, so that the proof no longer found them apart wherever their free
  coordinates put them (at the first lowering's point, their `m3` pads stood
  0.955 µm apart across and 0.175 µm up), got an order by line between them,
  which contradicted the rows' gaps, and `draw` now turns such an order to the
  order left to right that the picture draws them in too (pictures.md, "What the
  expansion adds"); and `finish`'s shield check counts a wire between two vias
  as a column however short, as on sky130A it can now be shorter than one pad
  sized to `m3`'s minimum area (pictures.md, "Techniques"). Three of the double
  tail's sky130A size variants are 0.27 to 0.91 µm narrower, and
  `latch_p length*2`, infeasible before, draws.

- **Gap 10: Wire widths.** A picture draws each layer's least width; the rows
  engine's tracks are a via pad wide (on sky130A 0.26 µm, against `m2`'s 0.14).
  *Proposal:* a width per layer, in `parse` or `draw`. **Done, differently:** a
  width of nets, `width(nets, nm)`, a statement beside `spacing`, `shield` and
  `clear`, which the lowering draws with arrays of cuts where wide wires meet,
  and a tap's rail width, native placement's (see [Gap 10](#gap-10-wire-widths)
  below, and pictures.md, "Techniques"). The folded cascode's picture states its
  supplies' width, 0.90 µm, for the manual's limit on electromigration at one
  strap and its vias (its README, finding 6): on gf180mcuD an array holds two
  cuts a level from 0.90 µm, and at 0.84 µm, wide enough for the strap's
  current, each via where they met was one.

- **Gap 13: Shields** (`shield(net, by=...)`). A picture can draw a net's
  columns flanked by grounded ones, landed on the rails, but doesn't state it,
  so nothing checks it. *Proposal:* a declaration, `shield("clk", by="vss")`,
  which `expand` checks against the picture (the shield's columns beside each of
  the net's, over its lines) and `finish` as it checks a plan's. **Built**
  (pictures.md, "Techniques"): the bank's picture states
  `shield("ibias", by="vss")`. `finish` checks for the nearest metal on either
  side, as the lowering keeps no pitch.

- **Gap 14: A group whose columns are clear** (`group(columns="clear")`). A
  picture can keep other nets' columns off a group of rows, but doesn't state
  it. *Proposal:* a declaration naming the rows, `clear("pair")`, checked
  against the picture (no other net's column within the rows' brackets) and by
  `finish` as for a plan's group. **Built**, on every layer: the OTA's picture
  states `clear("load")` and `clear("pair")`, and the StrongARM's picture can't
  state `clear("pair")`, as its clock rises over the pair. The resistor-load
  preamplifier's picture states `clear("quad1", "mid", "quad2")` over its quad,
  every input's and output's column beside it (commit 64b0fff25), where the rows
  engine's group kept other nets' columns beside the quad but the quad's own
  crossed nets over it, 10.6 % of each member's gates: on sky130A one `m3`
  column centred on a contact covers the edges of the gates beside it, which the
  precise level's 1 % allows about once.

- **Gap 15: Blocks beside blocks** (`Beside`, `PassiveStack`, `Access`,
  `Corridor`, `Route`). A picture draws one stack of native rows, and routed no
  resistor's or capacitor's terminal. *Design, agreed:*
  [composition.md](composition.md): stacks of rows and passive rows side by side
  in one picture, the gaps between them derived as gap 19 derives the rows'.
  **Step 1 built** (commit 36f4d983c): rows of resistors among a stack's rows,
  whose terminals a picture's labels route (pictures.md, "Passive terminals");
  **step 2** (commit 64b0fff25), the resistor-load preamplifier's picture, its
  loads such a row above its quad; **step 3** (commit f3db4c8a9), the voltage
  divider's pictures, a row of resistors alone, a picture for each chain that
  its targets declare, as a picture names each resistor; **step 4** (commit
  edfb989bf), rows of a capacitor, whose terminals' labels a picture routes by
  runs on their metal, as composition.md's paper compensation draws them, which
  its fixture lowered as drawn; **step 5** (commit 5817c7c83), frames of rows
  side by side, aligned at their tops or bottoms, the gaps between them pinned,
  one picture of them all, the margin a field per frame and each row's rail its
  own, which a two-stage amplifier's stages and compensation lowered as drawn on
  both PDKs; **step 6** (commit 1fa1ad132), the gaps between frames derived,
  `auto` and `at_least` as between rows, the frames placed again by the rules at
  their new heights; **step 7** (commit 1104ded4f), symmetry declared within a
  frame (`frame=`) and the Miller OTA's pictures, a picture per PDK, the last
  block that the rows engine drew; **step 9** (commit 6e86266a7), the rows
  engine's routing deleted.

- **Gap 16: Infeasible orders.** An infeasible lowering listed every row of the
  solve (about 150 lines for the latch) rather than a conflict. *Proposal:*
  report an irreducible infeasible subset. **Built:** it lists constraints that
  can't all hold, with each element's line and column, what each states in um
  and the sum that shows the contradiction. Where narrowing finishes, each
  constraint is needed; where its budget runs out, the heading says so and gives
  the subset reached (lowering.md, "When constraints contradict"). The
  prototype's double tail size variants without room for `vdd_top`'s landing
  gave 4 lines.

What a picture already draws of the plan's statements: rows and their turning
(`place_rows`), dummies (native placement draws them, and exposes the gates that
their row doesn't tie as contacts on the bulk's net, which a picture labels as
any others, `vss.g`), twins (a declaration renames any two nets, as the OTA's
renames `x` and `out`), crossings in any channel, on two tracks or four, several
pairs stacked, with one pin per net or both columns as pins, columns and tracks
in any order (`with_columns`, `with_tracks`), with ends at nothing, the stubs
and steps of the four-track crossing, and, stated and checked, shields, rows
kept clear and nets kept a distance apart.

### Gap 7: a column landing on a collector's track

The audit proposed a via that lands "between the contacts the text puts it
between". The text can't do that: a collector's label stands for all of its
contacts without drawing them, and their number and places change with the
process and the sizes. Gap 2 met the same problem on a rail and solved it by not
placing the landing against the straps at all: the landing's pad is the rail's
metal, and its x follows its column. A collector's track takes the same rule,
with a glyph of its own, `◆` (ASCII `%`), so that `•` keeps its meaning on a
collector (a contact's via or a spine, which the labels choose) and existing
pictures say what they said. A rail keeps `•`: it draws no contact, so a via on
it can only be a landing. The notation, what is refused and the names are in
pictures.md ("Landings on a track"), and the decision, with the rejected
alternatives, in [decisions/routing.md](../../internal/decisions/routing.md) ("A
column lands on a collector's track where it stands").

- **The glyph.** `◆` (U+25C6) has East Asian width A, as `•`, the box-drawing
  lines and the arrows have, so it is one column wherever the rest of a picture
  is; the monospace fonts here that have `m2`'s `━` have it; it has no emoji
  form, as `♦` and `▪` do, which some terminals draw two columns wide; and it is
  filled, as `•` is, with corners that tell the two apart. `%` is one column and
  no word character.
- **Its via.** A landing's cut may stand on its track's vias' cuts where the
  process stacks vias, which both gf180mcuD and sky130A do: neither descriptor
  has a rule between via1 and via2, and every m1-to-m3 via that Ledare draws
  stacks them. Where a rule keeps the two apart, the landing would stand in one
  gap between contacts, which nothing says; the lowering refuses it rather than
  choose, as it doesn't choose the straps that a rail's landing stands between.
- **The preamplifier.** Its tail is one collector of its six drains, which A and
  Z land on, in place of six labels and stubs, each drain on a via of its own on
  the track. It draws the same layout at the parameter file's sizes, A and Z
  between the first two drains and the last two, and a `tail_ratio` of 5 or 7
  draws too.
- **The fixture.** `landing_cases.py`'s TRACK lands two columns on the tail's
  track from a row above, where that row's sources stand: between the track's
  third and fourth contacts on sky130A, and over their vias in part on
  gf180mcuD, through DRC and LVS on both. No one picture could draw it before:
  with each drain on a stub and the columns between the third and fourth drains,
  it draws on sky130A, and on gf180mcuD `draw` refuses it, as the contacts put
  the fourth drain (1.52 µm) left of the upper row's source (1.60 µm).

### Gap 10: wire widths

**The original need.** When widths were introduced, no existing block's spec
failed or visibly lost margin for its wiring's resistance: the folded cascode's
supply current was 0.12 % lower after layout and the same with every wiring
resistance shorted, the StrongARM's wider wires would save a few ps (its README,
finding 7), and the current DAC's return network costs about 3 × 10⁻⁴ LSB of a
0.25 LSB limit. The folded cascode's least-width wires were a design error by
electromigration (about 1.0 mA per µm of its supply columns on gf180mcuD,
against the manual's 0.67 at 125 °C), but nothing in Ledare then checked that,
and its layout was the rows engine's. The new block that carried the feature,
whose spec saw the reason, was the power switch (blocks/power_switch), a PMOS
header that gates the SAR ADC's analog domain, about 1 mA, at a drop of at most
1 % of the supply over PVT. Its current flows through the picture's wires and
the rail that its sources strap to, end to end, so their resistance and their
vias' add to the drop, which the post-layout spec measures pin to pin.

**Current status:** net widths, optional `layers=`, arrays and rail heights are
built. The folded cascode now draws from pictures and states its supply widths.
[Electromigration checking](electromigration.md) is also built; it judges the
drawn wiring independently of the post-layout spec.

**The notation.** A designer sizes a path, a supply or a high-current branch, so
a width is a statement on nets, beside the techniques:

```python
width(("vdd", "vvdd"), p_wire_width_nm)    # their wires from m2 up that wide
```

The picture has no widths: the statement sizes the tracks and columns of `vdd`
and `vvdd`. This was the power switch's picture when the feature was introduced:

```text
                    G           V               O
top                 ↑           ↑
                    ║@sleep     ║@vdd
upper     [         •━━━━━━━━━━━║━━━ sleep.g↑        ]  # MP
          [         ║ vdd.sd↓   ║                    ]
                    ║ vvdd.sd↓ ━║━━━━━━━━━━━━━━━━━━━•
mid       [─────────║───────────•──── vdd ──────────║─]
                    ║ vvdd.sd↑ ━━━━━━━━━━━━━━━━━━━━━•
lower     [         ║ vdd.sd↑                       ║ ]  # MP
          [         •━━━━━━━━━━━━━ sleep.g↓         ║ ]
                                                    ║@vvdd
bottom                                              ↓
```

- **Per net, from `m2` up, exactly `nm`.** Every routed segment of the nets on
  each metal from `m2` up, tracks and columns alike; `m1` runs are a contact's
  stubs and straps in its lane, whose width the contacts set. The width is nm,
  from the block's parameters: what a current needs is an absolute width, which
  differs by PDK and which a sweep varies. It is a stated choice, which the
  lowering draws and never makes.
- **Images alike.** `expand` refuses a width whose net's image under a symmetry
  declaration, drawn from `m2` up too, isn't stated as wide.
- **Rails.** A tap row's rail is native placement's, which a picture doesn't
  draw: `tap("vdd", name="mid", rail_width=nm)` states how tall placement draws
  it, at least the least that holds a via's pad. The power switch's sources
  strap to the rail between its rows, which carries the domain's current to
  `vdd`'s column, so it states one.

**The lowering.**

- **Spacing** follows from the widths: a width is a fixed size of its segments'
  footprints, which the orders and the separation proof keep apart as any other,
  at the layer's spacing; an order keeps the wide-metal space from a segment at
  least the layer's wide width (3.005 µm on sky130A, 10.005 µm on gf180mcuD),
  its length being free, and native placement keeps it from a wide rail.
- **Via arrays** where wide wires meet: each cut of a via between layers whose
  segments there all have a stated width, or that only the via's pad holds, is
  the largest array whose pads fit the narrowest of them, less the enclosures.
  GF180MCU keeps 0.36 µm between the cuts of an array of 4 × 4 or more (V\*.2b),
  which its descriptor now states.
- **Pads and landings.** A contact's via can hold multiple cuts within the rows'
  metal and the segment that it joins (since commit 8995a488c); matched devices'
  first vias also take their required enclosures. A landing on a rail fills the
  rail's height, and a landing on a track (`◆`) the track's width, along its
  column's. The current rules are in
  [Routing statements](../../internal/decisions/routing.md#routing-statements).
- **The metric solve** takes the stated widths as fixed sizes. Where the wider
  wires need more room, `auto` gaps widen to it (gap 19); where a gap is pinned,
  the constraints contradict, and the conflict's lines name the widths and the
  rail's height.
- **Redundant cuts** are now attempted even without a stated width: the lowering
  makes room for two cuts unless a statement keeps single cuts, and keeps one
  where recovery finds no room. The independent check reports any remaining
  single-cut connections ([Single cuts](../../lowering.md#single-cuts)).

**The original evidence.** After layout, at `auto` gaps, the power switch's
worst drop at the domain's current is 26.4 mV at least width and 13.1 mV with
its 1.5 µm widths on sky130A, of the 16.2 mV that its spec allows, and 33.1 and
22.9 mV of 29.7 on gf180mcuD: at least width it fails on both. On sky130A no
size of the switch passes at least width, as the wiring alone takes more than
the limit; on gf180mcuD a larger switch does, 300 µm, with less margin and more
gate energy. Most of what the widths buy is the cuts, which are 3.4 to 4.5 Ω
each: at 0.6 µm, where each junction is still one cut, it fails (23.7 and 31.7
mV), and from 1.0 µm, 2 × 2 arrays, it passes (14.5 and 24.4 mV). Its README
("Widths") has the table.

**Rejected:** a width per layer (the audit's proposal: it widens every net's
wires on the layer, costing every channel room and coupling for nets that carry
nothing; a designer sizes a path); a mark per run in the text (a cell has no
room for a number, columns aren't to scale, and an image would need it twice); a
multiple of the least width (`m3`'s least is twice `m2`'s on sky130A); a width
derived from a current and the PDK's electromigration limits (the layout states
the width, and the electromigration check judges the result); "at least" a
width. Since commit c6f0367c9 a width may name its layers (`layers=`); a width
over a region of the picture, some of a net's columns or rows, and a second
width on a net's other layers were weighed on commit b69545f62 and aren't built,
as no block would gain from them but by 11 µm² on one and about 7 µm² on
another; since commit 2b321a94c it may name a metal where a net has only its
vias' pads (decisions/routing.md, "A picture's width names the metals that it
sizes (`layers=`), and a metal where a net has only its vias' pads; ...").

## Composition

[composition.md](composition.md), gap 15's design, is agreed and built: passive
rows and stacks of rows side by side in one picture, derived gaps, symmetry
within a frame, the resistor-load preamplifier's and Miller OTA's pictures, and
deletion of the rows engine's routing. Blocks of blocks compose by placement
instead (layout.md, "Cells that abut their neighbours"); boxes for instances in
a picture remain a sketch there.

## Next

The pictures' own work ended with their package: their language, tools and edits
went with it, and their structural editing for sweeps was superseded by Stick,
whose diagrams vary counts and constructions by formulas and `when`. Of the gaps
above, what each means for a stick diagram, and where what still stands is
tracked now:

- **Addressed in a diagram:**
  - **Gaps 1 and 2:** a column's `pin` exports its metal, and a tap row's rail
    taken on beyond its row continues it (decisions/routing.md, "A column's
    `pin` says which of its metal is the pin: ..." and "A tap row's rail taken
    on beyond its row is a wire that continues it, ...").
  - **Gap 11:** a diagram names contacts by their row, net and half, not by
    their place, and states what differs between PDKs with `when`, the row ends'
    too.
  - **Gap 17:** a diagram chooses between constructions with `when`, and a
    procedural layout between routes by the sizes, as the double tail's does
    ([procedural_layouts.md](procedural_layouts.md), step 6b).
  - **Gap 20:** a wire joins the contacts of one half of a mirrored row
    (stick_format.md, "Halves"), at any finger count.
- **The lowering's, which a diagram shares:**
  - **Gap 18:** the lowering completes the orders that its proof lacks in its
    own solve, every layout's alike (decisions/routing.md, "Every layout
    completes its orders in the lowering's solve, ..."), where a picture's
    `draw` completed only orders between items that it could relate. Not
    re-measured on the constructions above.
  - **Gaps 19 and 21:** the derived gaps and the lowering's time are the
    lowering's ([lowering.md](../../lowering.md)).
  - **Gap 22:** a row's orders against its own contacts' tracks and landings are
    the expansion's `columns` and the lowering's, as for a picture; the probes
    quoted there had no checks, and nothing tracks the evaluation.
- **Still open for a diagram, tracked nowhere else:**
  - **Gap 8:** a via that two rows' contacts share where they don't face each
    other, nearer than a via's pitch. A diagram's wire shares one between facing
    contacts alone (decisions/routing.md, "Two rows' contacts, or two rows' gate
    straps, that face each other on one wire share one via, ..."), and a
    script's collector makes one at each terminal ("A script's `collect` makes a
    via of its own at each terminal, ...").
  - **Gap 12:** a spacing confined to some lines or columns. A diagram's
    `spacing` holds on every shape of its nets, as a picture's did
    (stick_format.md, "Other statements").

Stick's own open questions are in [stick.md](stick.md), "Open questions", and
those of placing a column in [stick_column_places.md](stick_column_places.md).
