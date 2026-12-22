<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Current mirror

A simple NMOS current mirror: a diode-connected input transistor and an output
transistor `ratio` times as large.

- `current_mirror.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)), with M1 and M2 a
  matched group (see [Matching](#matching)).
- `current_mirror.stk`: the layout, its
  [stick diagram](../../docs/stick_format.md), which `BUILD.bazel` names
  (`layout = "current_mirror.stk"`) and the framework's build actions draw: one
  row above a substrate tap, with the output transistor's fingers split in two
  around the input transistor's (`M2 M1 M2`), so that both have their centre in
  the middle of the row and a gradient along it changes both alike. Native row
  placement supplies contacts; the diagram straps `iin`'s diode on m1 and
  `vss`'s contacts to the tap's rail, collects `iout` on one m2 wire below the
  row, pins `iin` by an m3 column on its gate bar's via, and keeps M1's and M2's
  gates under equal metal (`same_metal`, see [Matching](#matching)). The layout
  golden pins its geometry. See
  [The diagram against the picture](#the-diagram-against-the-picture).
- `current_mirror.bench` and `current_mirror.spec`: the bench and spec, as data
  ([bench_format.md](../../docs/bench_format.md)), which the runner checks the
  mirror and its variants against. The bench is an OperatingPoint of the mirror,
  its output's current, which VOUT drives into it, with the output held at half
  the supply, at each input that a test measures at, an instance each:
  `swept_input`, `highest_input`, 20 µA, and `typical_input`, 10 µA. The spec
  holds the ratio, the output's current over the input's,
  `mirror.currents["VOUT"] / condition()["iin"]`, a ratio of currents in A/A,
  over corners, temperatures and input currents; its 3-sigma spread from device
  mismatch, over 40 Monte Carlo samples; and what the mirror costs (see below).
  The ratio's test sweeps the input current, an axis of the block's own,
  `sweep("iin", q("5e-6 A"), q("20e-6 A"))`, which `swept_input` reads as
  `testbench(mirror, input_current = condition()["iin"])`
  ([bench_format.md, Axes of the block's own](../../docs/bench_format.md#axes-of-the-blocks-own)),
  in A, as its Python spec swept it, so that each record's condition stayed
  `iin=5e-06 A`. The spread over the target, `(A/A)/(A/A)`, is stated in 1,
  `to(..., "1")`, as its Python spec's `.stated("1")` stated it. Before the
  switch, the runner's check of each target on each PDK, before layout and after
  it, was the Python check's, record by record, none moved
  ([proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
  step 6).
- `requirements/`: what a use requires on each PDK, which the spec reads: the
  limits on the ratio's error and spread, the output's current and the area
  (`CurrentMirrorRequirements`), with where each comes from. The input currents
  at which the tests measure the mirror, 5 to 20 µA, are their conditions, which
  stay in the spec.

## What it costs

The mirror has no supply: what it costs is its output's current, `ratio` times
its input's, which the output's load draws from its supply. No use gives it a
budget, so at the highest input of the ratio test, 20 µA, its output may sink at
most a quarter more than it sank when the limit was set, at worst over corners
and temperatures: 40.6 µA on sky130A (38.5 µA after layout) and 40.9 µA on
gf180mcuD (the same after layout). A variant with a larger ratio, whose ratio
spreads less relative to its target, pays for its current. Its area is limited
to 45.75 µm² on sky130A and 65.5 µm² on gf180mcuD.

## Post-layout

The layout passes DRC and LVS on both PDKs, and its spec before and after layout
(the worst case over each test's conditions):

|  | sky130A | sky130A post-layout | gf180mcuD | gf180mcuD post-layout |
| -- | -- | -- | -- | -- |
| Current ratio (target 2) | 2.060 | 1.848 | 2.081 | 2.081 |
| Output current at 20 µA in (at most 50.8 µA, 51.1 µA) | 40.6 µA | 38.5 µA | 40.9 µA | 40.9 µA |
| Area (at most 45.8 µm², 65.5 µm²) | 29.3 µm² |  | 43.5 µm² |  |
| 3-sigma ratio spread, 40 samples (its 95 % bound; at most 15 %) | 10.9 % (13.4) | 10.4 % (12.9) | 9.2 % (11.3) | 9.1 % (11.2) |

On sky130A after layout the ratio is 1.848 at worst, 7.6 % under its target and
within its limit of 10 %, and the output's current 38.5 µA: each extracted
finger has its diffusion's stress, which SKY130's models read
(proposals/done/diffusion_stress.md), and M2's outer fingers end the row's
diffusion ([Matching](#matching), "Same diffusion lengths"). The spread before
and after layout is of the same samples: each finger's random values depend on
the sample and its identity (ledare/sim/mismatch.py), and the schematic's
devices with multipliers take their fingers' values summed over the root of
their number, so the spreads differ by what the wiring does, 1 % on gf180mcuD,
and on sky130A by what it and the stress do, 4 %. A standard deviation from 40
samples is only known to about 11 %, and the spec holds its 95 % bound, 1.23
times it, to the limit. When ngspice drew the values in the netlist's order,
which extraction lists the fingers in, the spreads were 11.7 and 11.3 % on
sky130A and 8.7 and 9.7 % on gf180mcuD; with the 2 µm channel that the layout
reserved for the output's collector before its gap was `auto`, in a cell 1.53
and 1.33 µm taller, 10.0 and 8.5 % after layout: other fingers drew the samples'
values, and the ratio and the current didn't move.

The [qualification record](qualification/README.md) gives nominal layout and
parasitic measurements, full-spec sweep instructions, and the tested parameter
points. Nominal sizes, the tested nearby widths and lengths, and ratio 1 pass on
both PDKs with the existing matching exceptions. Odd-finger variants add a
current-direction shortfall; three and four fingers, which exceeded the area
limits while the layout reserved a 2 µm channel, now pass them. Passing DRC/LVS
alone does not qualify those variants.

## Variants

`BUILD.bazel` declares five variants of the block (`ledare_variant`), which use
its schematic, layout and spec, with `parameters` merged over its own:

- `current_mirror_width3p6` and `current_mirror_width4p4`: input width 3.6 and
  4.4 µm.
- `current_mirror_length0p9` and `current_mirror_length1p1`: length 0.9 and 1.1
  µm.
- `current_mirror_ratio1`: a unity-ratio mirror.

Each gets the standard DRC, LVS, matching, parasitic, children, schematic and
post-layout spec and golden tests on both PDKs, with the same electrical limits
and two matching shortfalls, which each variant states with its own reasons.
They keep the block's requirements, but for the unity-ratio mirror's 3-sigma
spread of its ratio: with half the output's units it spreads more, and the spec
holds the 95 % upper bound of its 40 samples' spread to the limit, which the
block's 15 % didn't leave room for on sky130A (15.16 % before layout). Its limit
is a regression ceiling of its own, a quarter more than that bound on each PDK,
18.95 % on sky130A and 16.88 % on gf180mcuD (`requirements/ratio1/`). The
odd-finger and larger-size boundary probes remain in the qualification sweeps.

### Dummies of the unity-ratio mirror

On sky130A the unity-ratio mirror draws a dummy at each end of its row
(`dummies: 1` in its parameters there, `BUILD.bazel`). Since each extracted
finger's mobility takes its diffusion's stress (third_party/ngspice/README.md,
"Patches"), M2's two fingers, one at each end of the row with its diffusion
ending beside it, carried less than M1's inside it: after layout its mean
ratio's 95 % bound was 0.899 and its ratio 0.887 at −40 °C, under the 0.9 that
its requirements allow. Its row ends on `iout`, M2's drains, so the dummies'
gates, on `vss`, need joining to it: strapped down to the tap row below, they
cross `iout`'s collector, which the lowering can't order, so the diagram with
dummies (where `dummied`, in `current_mirror.stk`) puts a second `vss` tap row
above the row, and makes `vss` a column over the cell's height beyond the rows'
ends, which joins the two rails, its pin; the dummies' gates join it by an m2
wire over the row, as a rail takes no gate straps (the picture strapped them up
to the rail on m1). Measured through its sweep after layout, by lengthening the
end fingers' diffusion as the dummies would and then drawn:

| Dummies | Mean ratio's bound | Ratio at worst | Area |
| -- | -- | -- | -- |
| none | 0.899, short | 0.887, short | 20.5 µm² |
| 1, lengthened | 0.979 | 0.988 |  |
| 2, lengthened | 1.01 | 1.02 |  |
| 1, drawn | 0.979 | 0.988 | 38.4 µm² |

Drawn, the cell was 8.5 by 4.5 µm, within its 45.75 µm², and passed DRC, LVS and
every other test (8.6 by 4.3 µm, 37.0 µm², as its diagram draws it); the pair
then meets the dummies rule, while its diffusion lengths stay 24 % apart (0.659
against M1's 0.518 per µm) and its gates' wiring 21.9 % (52.2 against 40.7
ohms). The other variants, and the unity-ratio mirror on gf180mcuD, whose
models' stress coefficients are 0, keep the row without dummies.

The tests of Ledare that use the mirror as a specimen, its diagram's rows and
pins, the extra gate bars of odd fingers, the error for an output that can't be
split evenly, renamed labels drawing the same cell, and an M3 variant of the
diagram, are in [`framework_tests`](../../framework_tests/README.md).

The base and variant layout goldens live in [golden/](golden). Update them with
`bazel run :<block>_layout_golden -- --update` from this package.

## Matching

M1 and M2 are a matched group at the moderate level (`intents` in
`current_mirror.schi`; see "Matching helpers and overrides" in
[intents.md](../../docs/intents.md#matching-helpers-and-overrides) and "Blocks
declare their groups at the levels their targets ask for" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)), as a mirror
that sets a ratio is: the ratio is what the block is for, and the spec holds it
within 10 % and its spread from mismatch within 15 % at 3 sigma. M2 is `ratio`
units of M1's size, so the group states the ratio too, and the matching test
(`:current_mirror_<pdk>_matching`) compares the two finger for finger.

The layout meets minimal on both PDKs, and of moderate's rules the current
direction (half of each member's sources on the left), interdigitation
(`M2 M1 M2` puts both centroids in the middle of the row) and the same metal on
both PDKs, which the diagram states
(`same_metal([part("M1"), part("M2")], coverage = "equal")`): no metal over
either member's gates on gf180mcuD, and on sky130A the rows' own li over 11.8 to
14.4 % of each. It falls short of two rules on both PDKs, and of the same wiring
on sky130A, which `known_violation` in its exceptions file lists:

- **Dummies.** M2's two outer fingers end the row's diffusion. The rows can draw
  a dummy at each end (`row("M2 M1 M2", dummies=1)`; step 6 of
  [proposals/done/matching.md](../../docs/proposals/done/matching.md)), and the
  row ends on `vss`, so they would be tied where they are, all their terminals
  on `vss`, routing nothing: they meet this rule and bring the diffusion lengths
  below to 29.6 % apart on gf180mcuD and 30.0 % on sky130A. But each is a finger
  1 µm long beside the 1 µm gap to the next, and the cell grows from 9.94 to
  12.98 µm wide on gf180mcuD (8.18 to 10.74 µm on sky130A), 31 % in area, to
  50.4 µm² and 37.3 µm² as the diagram drew them at the port, before the
  lowering kept the room of DMF.5's end pads, within the limits of 65.5 µm² and
  45.75 µm² since the gap below the row is `auto` (with the 2 µm channel
  reserved before, they were past them). The ratio that the spec measures after
  layout on sky130A would gain from them (below), but holds its limit without
  them, so the layout doesn't choose them, but for the unity-ratio mirror's on
  sky130A
  ([Dummies of the unity-ratio mirror](#dummies-of-the-unity-ratio-mirror)).
- **Same diffusion lengths.** M2's outer fingers are at the diffusion's ends and
  M1's in its middle, so BSIM4's stress term, 1/(SA + L/2) + 1/(SB + L/2),
  averages 0.865 per µm over M2's fingers and 0.433 over M1's on gf180mcuD (66.5
  % apart, against a limit of 2 %), and 1.05 and 0.518 on sky130A (68.1 %).
  GF180MCU's models leave the effect out; SKY130's have it, and the extracted
  netlist gives each finger its SA and SB (proposals/done/diffusion_stress.md),
  so the spec sees it after layout: the mean ratio falls from 2.04 before layout
  to 1.86 after, 8.8 % at tt, and the worst ratio to 1.848, within the limit of
  10 %. With a dummy at each end of the row, matching.md's probe moved it by
  −1.5 %, at 30 % apart (proposals/done/matching.md, "STI stress (LOD) on
  SKY130"): dummies bring a ratioed mirror's members closer, not together.
- **Same wiring, on sky130A.** `iin`'s pin, its column on the gate bar's via, is
  between M1's fingers, on the row's axis, and one m1 bus over the gate bar,
  with the bar's poly under it, carries it out to M2's fingers on either side,
  so M2's gates are 51.2 ohms a finger from the pin against M1's 44.5, 13.1 %
  apart, against a limit of 10 %, where the contacts on poly are most of a
  gate's wiring. No DC current crosses the gates. Every variant falls short too,
  by 11.9 to 20.4 %; its exceptions file gives each its numbers. On gf180mcuD
  the gates' wiring is within the limit since the diagram pins `iin` on its
  column (with the picture's pin on the diode's m1 strap, 14.2 % apart), and
  `vss`'s is the nearest it: M2's sources 2.59 ohms a finger from `vss`'s pin
  against M1's 2.36, 8.94 % apart, and 8.26 to 9.22 % in the variants, 83 to 92
  % of the limit, but for the unity-ratio mirror's, whose gates' wiring on `iin`
  is its nearest, 7.3 % apart; no change of the diagram's that we tried moves it
  further.

After layout, the symmetry test (`:current_mirror_<pdk>_symmetry`) compares M1's
and M2's wiring by moderate's parasitic rule, the same drops, at the typical DC
state that the spec declares (`typical_input` in `current_mirror.spec`: 10 µA in
and the output at half the supply, as `test_mismatch` simulates the mirror).
Their sources' mean potentials on `vss` are 8.4 µV apart on gf180mcuD and 90.6
µV on sky130A, at about 5.1 µA a finger, within a tenth of two units' random
offset scaled to their fingers (310 and 248 µV, 2.7 and 36.5 % of it); their
gates' are within it too.

## The diagram against the picture

The block drew from a routing picture until it was ported to its stick diagram
([proposals/done/stick_blocks.md](../../docs/proposals/done/stick_blocks.md),
step 5), which was written from the picture and held to it by
`stick_pictures_test` before the port. It states what the picture stated, but
for four differences that the test pinned:

- `iin`'s pin: the picture pinned the first of the diode's m1 straps. The
  diagram keeps the diode on m1 and pins `iin` by an m3 column on the gate
  strap's via, to the top edge, since that column holds gf180mcuD's gates'
  wiring within its limit. The strap's own pin (`strap(..., pin = True)`) puts
  it over on all six variants, 10.8 to 17.8 % apart (13.6 % on the base) as the
  picture's 14.2 % was, and sky130A's a point further; and no wire on `iin`'s
  contact and gate strap has length, as the diode stands the gate's via over the
  contact.
- `vss`'s pin: the picture pinned the first strap of `vss` to the rail, the
  diagram's rail pin is the rail's metal where that strap lands.
- With dummies, their gates: the picture strapped them on m1 up to the tap row
  above, where a rail takes no gate straps; the diagram feeds them by an m2 wire
  over the row from `vss`'s column.
- `same_metal([part("M1"), part("M2")], coverage = "equal")`, which the picture
  didn't state: its drawing kept the collector and the vias off the members'
  gates by where it placed them. Without the statement the lowering packs the
  collector against the row, its m1 and m2 pads over M2's gates, up to 0.864 %
  of their area against the matching test's 1 %. With it the shares are equal,
  as before, at a cost of 85 nm of height on sky130A and none on gf180mcuD.

At the port its cells were smaller, as the lowering packs the output's channel
tighter where the diagram binds less than the picture's drawing did, and its
spec after layout was unchanged to four figures. Its sign-off's ratings were the
same, but for gf180mcuD's DMF.5 end pads in `current_mirror_width4p4`, where six
of the lowering's landings went without a pad (Not OK). Since the lowering keeps
the room of DMF.5's end pads, every landing has its pad, and gf180mcuD's cells
are 0.465 to 0.665 µm taller, about 3 % larger than the picture's:

| Cell | Picture | Diagram at the port | Diagram |
| -- | -: | -: | -: |
| gf180mcuD, the block and its variants | 33.1 to 50.6 µm² | 30.2 to 46.1 µm², 8.7 to 9.0 % smaller | 34.1 to 52.1 µm² |
| sky130A, the block and its variants | 27.0 to 37.2 µm² | 27.1 to 37.0 µm², 0.5 % smaller to 0.6 % larger | the same |

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/current_mirror:current_mirror_signoff_table` prints, and its
variants' by `current_mirror_length0p9_signoff_table`,
`current_mirror_length1p1_signoff_table`, `current_mirror_ratio1_signoff_table`,
`current_mirror_width3p6_signoff_table` and
`current_mirror_width4p4_signoff_table`
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
