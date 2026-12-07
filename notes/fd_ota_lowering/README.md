<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Two diagnosability problems met drawing fd_ota left to right

Found while drawing `fd_ota`'s left-to-right stick diagram (frame fill
proposal, step 4b), on the WIP branch `t3/fd-ota-left-to-right-wip`. Both
reproduce on main at `daaa9e8dd`, with `blocks/fd_ota`'s files as they are
there: the experiments ran before this branch changed sky130A's `load` unit to
four fingers, so use main's `parameters/sky130A.txtpb` (two fingers), not this
branch's. Line numbers in the code are of `daaa9e8dd`.

To run either diagram, on a checkout of main:

```sh
cp notes/fd_ota_lowering/<diagram>.stk blocks/fd_ota/fd_ota.stk
# BUILD.bazel: add `layout = "fd_ota.stk",` to `ledare_block(name = "fd_ota", ...)`
timeout -k 60 -s INT 2400 bazel build //blocks/fd_ota:fd_ota_sky130A_layout
```

Neither diagram places every device of the schematic: a diagram that lowers
stops at `finish` with "M1 has 16 fingers in the schematic but 0 in the
layout", which is how a frame or two was tested alone.

## (a) A contradiction whose narrowing stops at its budget, and names nothing

**Diagram:** `a_three_frames.stk`, the bias, input and output frames of the
draft (three of its five), with the bus of tracks below the bias frame's
`ground_b` that carries the nets between frames. Its `vss` straps between the
frames list no column (see (b)).

**What it prints**, on sky130A, at the build's limits and at `stick_pin`'s
raised ones alike
(`bazel run //blocks/fd_ota:fd_ota_stick_pin -- --pdk=sky130A`, limits
`1000,10000000,11000`):

```text
contradictory geometry constraints: the solver stopped at its work limit while narrowing them down: these 199510 of its 203830 can't all hold, but not all of them may be needed:
  vdd_pin@top_b (fd_ota.stk:16:63): its via1 by its cuts: $pad.vdd_pin@top_b.via1.x0 >= vdd_pin@top_b.x - 0.235 um
  vdd_pin@top_b (fd_ota.stk:16:63): its via1 by its cuts: vdd_pin@top_b.x >= $pad.vdd_pin@top_b.via1.x0 + 0.075 um
  ... (30 rows of vdd_pin's via pads, then "and 199480 more")
Where the diagram writes them:
  ... (about 5250 lines of places)
More room between the rows and the frames would let them all hold, at the least top_b to pmos_b 405 nm (placed 65), ..., and frames bias to input 40445 nm (placed 1470): frames' gaps=[40445, 1470] nm, ...
```

`vdd_pin` is the first column of the first frame; nothing in the printed rows
bears on the conflict. The room line is the one hint: the bias and input frames
40.4 um apart, placed 1.47 um apart.

**Why raised limits don't help:** a narrowing's solve is held to
`NARROW_WORK_LIMIT`, 10 units
(`ledare/layout/routing/lowering/solve/metric.rs:53`), whatever the work limit
(`Limits::narrowing`, `metric.rs:102`, takes the lesser), and `lower` has no
flag for it (`ledare/layout/routing/lowering/program/lower.rs:141-180` takes
`--work-limit`, `--conflict-limit`, `--budget` and `--workers`, and nothing
sets `narrow`). So `stick_pin --limits=...` raises
everything but the narrowing, and the build and the raised run print the same
199510 of 203830. `conflict_of` (`metric.rs:1267`) returns the rows that the
stopped narrowing kept, in their native order (`metric.rs:1337-1344`), and
`describe` (`ledare/layout/draw/failure_words.rs:503-517`) prints the first 30
of them, which are the first frame's first column's.

**Bisection** (each a separate build at the build's limits):

| Frames | Result |
| -- | -- |
| each frame alone | lowers, stops at `finish` on the devices it omits |
| bias + input | no contradiction; the decide pass exhausts its 200-unit budget |
| bias + input + output, the output frame's `ibias` and `vdd` columns on the bus | contradiction, 155765 of 160113 rows, narrowing stopped |
| the same, its `ibias` columns alone on the bus | contradiction, 154723 of 159043 rows, narrowing stopped |
| the same, its `vdd` columns alone on the bus (`a_three_frames.stk`) | contradiction, 199510 of 203830 rows, narrowing stopped |
| the same, neither on the bus | no contradiction found: the single-cut pass stops at its work limit, which proves nothing |
| bias + output, no input (`b_two_frames.stk`) | the readable failure of (b) |
| all five frames, before (b)'s fix | contradiction, 321432 of 326987 rows, narrowing stopped |
| all five frames, after (b)'s fix | no contradiction; the decide pass stops at its work limit |

So the contradiction is most likely (b)'s, which two frames show in words, and
which three or more show only as a stopped narrowing; that isn't proven, as no
narrowing of the larger diagrams finished.

**What a useful message would have named:** the two items whose rows conflict,
in the diagram's words, as (b)'s message does; failing that, the diagram's
items that most of the kept rows belong to (as the decide pass's report of open
pairs groups them by track and column), the frames whose rows they are, and why
the room widens the gap between the bias and input frames. A narrowing that
stops could first narrow by frames, or by pairs of frames, a cheap deletion
filter over whole frames' rows, which is how the bisection above found the
two-frame form.

## (b) A rail run on to a column beyond its end, and a strap landing at that end

**Diagram:** `b_two_frames.stk`, the bias frame and the output frame. The
output frame's bottom rail lists a `vss` column that stands left of its rows,
in the gap between the frames, so its metal is taken on beyond its left end to
that column:

```python
# b_two_frames.stk:65, in the output frame's columns, before its left_end
vss_ol := column("vss"),
# b_two_frames.stk:144, the output frame's bottom rail
ground_o := rail("vss", contacts(drv2, "vss"), vss_ol, vss_or),
# b_two_frames.stk:162, the layout's strap between the frames' bottom rails
strap("vss", ground_b, ground_o, layer = "m2"),
```

A minimal form, not run: two frames side by side, the right one's bottom rail
listing a column written before its `left_end`, and a strap between the two
bottom rails that doesn't list that column:

```python
layout(
    frames = [
        frame(
            columns = [left_end(n1, g1), right_end(n1, g1)],
            rows = [n1 := row("MN1", sd = "down"), g1 := rail("vss", contacts(n1, "vss"))],
        ),
        frame(
            columns = [v := column("vss"), left_end(n2, g2), right_end(n2, g2)],
            rows = [n2 := row("MN2", sd = "down"), g2 := rail("vss", contacts(n2, "vss"), v)],
        ),
    ],
    straps = [strap("vss", g1, g2, layer = "m2")],
)
```

**What the routing did:** the strap lands on each rail at the rail's end as
the rows place it, a via held flush with that end by a within of the rail's
object, "so that a rail taken on past that end keeps it"
(`ledare/layout/stick/expansion/run.rs:2070` `rail_landing`, `run.rs:2108`
`rail_end`). The right rail's metal 1 is taken on beyond its left end to `v`
(`ledare/layout/stick/expansion/joins.rs:426-502`, the piece named
`ground_o/left_end-vss_ol`). So two `vss` shapes on metal 1, the strap's
landing pad at the left rail's right end and the right rail's piece taken on to
`v`, are joined only through the strap's metal 2 and its other landing, at the
right rail's own end. The decide pass placed `v` against the left frame's end,
and the drawing's proof (`ledare/layout/routing/lowering/passes/proofs.rs:3290`,
`one_net`) found the two within metal 1's space and not joined.

**What the message said** (sky130A, build limits):

```text
ground_o/left_end-vss_ol (layout:125:17) (m1, vss) and strap.vss.ground_b-ground_o/ground_b (layout:142:9) (m1, vss) lack a proven separation, as shapes of one net that the routing doesn't join on m1; no order can keep them apart: every relation contradicts the differences:
  ground_o/left_end-vss_ol (layout:125:17) below strap.vss.ground_b-ground_o/ground_b (layout:142:9) on m1: these 6 can't all hold, as they add up to 0 >= 0.46 um:
    order completed: ... $pad.strap.vss.ground_b-ground_o/ground_b.m1.y0 >= ground_o.left_end.y + 0.3 um
    ...
```

(`ledare/layout/draw/failure_words.rs:664-669` and `754`.) It names the two
shapes, which is what found the cause, but not why they meet: that the strap
lands at the row's end while the rail's metal runs on past it into the gap, nor
what to write.

**Why listing the column in the strap fixed it:** with
`strap("vss", ground_b, vss_ol, ground_o, layer = "m2")`, as the Miller OTA
writes `strap("vss", ground, vss_right, ground2, ...)`, the strap joins `v` on
its way, so the rail's piece taken on to `v` and the strap meet at `v`'s via:
the routing joins the two shapes, and no separation is asked. The fixed draft
went one step further, as the strap's join on a column of the right frame then
stands on the left rail's line: each bottom rail lists no column in the gap,
the strap lists them (`strap("vss", ground_i, vss_g_ir := via(vss_ir),
vss_g_ol := via(vss_ol), ground_o, ...)`), and each column's join on its
frame's next rail up is ordered above the strap's join on it
(`above(vss_mi_l, vss_g_il)`), which the expansion asks for a column joined on
two frames' lines.

A useful message would have said that the strap lands at the rail's end as the
rows place it while the rail's metal runs on to the column beyond that end, and
offered the fix: list the column among the strap's joins, or don't take the
rail on to it. Better, the decide pass could keep two unjoined shapes of one
net apart as it keeps two nets, or the expansion could join a rail's metal
taken on past an end to a strap that lands at that end.

## The diagram joined in the gaps alone, measured

`fd_ota.stk` at this note's commit joins its frames in the gaps between them
alone, with no bus under the frames: each frame's own nets on its own tracks,
and only these carried across a gap, each to a side column of the next frame
(or a pass-through track of a frame that a net crosses):

| Gap | Nets carried across |
| -- | -- |
| bias, input | `ibias`, `nbias`, `vdd`; `vss` by the straps between bottom rails |
| input, output | `ibias`, `nbias`, `cmfb`, `xa`, `xb`, `vdd`, `vss` |
| output, compensation | `xa`, `xb`, `outp`, `outn`, `nbias`, `cmfb`, `vdd`, `vss` |
| compensation, CMFB | `cm`, `nbias`, `cmfb`, `vdd`, `vss` |

`nbias` and `cmfb` cross the output and compensation frames on a track of each,
`vdd` crosses the compensation frame on a strap at the output's top rail, `outp`
crosses the output frame and `outn` and `xb` the compensation frame on a track
of each. Each frame's subset, its others dropped with everything that names
them, was drawn at the build's limits (`bazel build --jobs=8
//blocks/fd_ota:fd_ota_<pdk>_layout`), the decide pass's work read from the
drawing's record (`--failure`, `--drawn`) where it lowered and `finish` then
refused the devices of the frames left out; the build's limits are 50 units a
level of a solve and 200 a metric in all.

| Frames | sky130A | gf180mcuD |
| -- | -- | -- |
| bias, input | lowers: decide 46.2 units, single cut 2.5; 597 open orders | lowers: decide 67.6, single cut 1.5; 557 open orders |
| input, output | fails: the decide pass's single-cut level stops at 50 units; 993 orders, 86 rooms, 22 row gaps, 1751 pads' sides open | fails: the decide pass's budget, 200, spent; 975 orders, 86 rooms, 1711 pads' sides open |
| output, compensation | solves, then the proof lacks a separation between the output's `ibias` wire on `t_ib34` and the compensation's MIM row (`row.cc`), m2 | lowers: decide 45.7, single cut 0.5; 529 open orders |
| compensation, CMFB | lowers: decide 59.6, single cut 0.1; 722 open orders | lowers: decide 35.2, single cut 0.06; 581 open orders |
| bias, input, output | fails: single-cut level at 50; 1127 orders, 1903 pads' sides | fails: single-cut level at 50; 1097 orders, 1886 pads' sides |
| input, output, compensation | fails: the lengths' level at 50 (63.5 spent); 1816 orders, 2970 pads' sides | fails: single-cut level at 50; 1469 orders, 2379 pads' sides, 134 frame clearances |
| output, compensation, CMFB | fails: single-cut level at 50; 2831 orders, 4720 pads' sides | fails: budget 200 spent; 2208 orders, 3835 pads' sides, 157 frame clearances |
| all five | fails: single-cut level at 50; 4771 orders, 158 rooms, 32 row gaps, 4 frame gaps, 7920 pads' sides | fails: single-cut level at 50; 3975 orders, 155 rooms, 6653 pads' sides, 157 frame clearances |

`stick_pin` at its default raised limits (`1000,10000000,11000`) on all five
frames, on each PDK, was stopped by SIGINT at 30 minutes, inside the free
lowering, with no result.
