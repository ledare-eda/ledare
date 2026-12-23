<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: which wiring makes a figure change after layout

Status: proposed on 2026-12-23. Nothing here is built. The method was tried by
hand on two blocks of this repository.

A figure that falls short after layout raises one question first: which of the
wiring does it. The answer says what to redraw. Ledare simulates the extracted
circuit and doesn't say.

A downstream converter's agents asked it three times in two days and answered by
taking classes of extracted elements out of a session's deck by hand:

| Their question | What it took | What it was |
| -- | -- | -- |
| A comparator's offset was 326 µV extracted whole, and 174 µV with its parts extracted one by one | About 40 decks, most of a day for two agents | 24 of the ground's 185 resistors, which tie some transistors' bodies |
| A charge pump's rate was 39 % above its schematic's with the wires' capacitance added | 12 decks | 62 fF among the nodes of its slices, 521 pairs, none above 2.3 fF |
| Stacked transistors never conducted | Four nets taken out, one at a time | 107 fF on a net that two small transistors drive |

They had argued the right class away beforehand in the second case, and followed
four wrong leads in the first. They
[asked for a tool](#what-the-downstream-report-asked-for). This proposes a
population of a look for it, `wiring_ablation(...)`, beside `monte_carlo(...)`.
An ablation takes one part out to see what it does.

## What the author writes

```python
look(
    queries = {
        "slow": query(
            simulate = [cycles := wiring_ablation(bench().decisions)],
            conditions = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
        ),
    },
)
```

```starlark
ledare_look(
    name = "slow",
    src = "slow.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    plans = True,
    postlayout = True,
)
```

Ledare finds the classes in the extraction, runs the instance once for each with
that class taken out, and writes a table of each figure, as text. These are the
StrongARM's real figures, by a prototype:

```text
cycles[1].decision_time, ss, 125 degC, common_mode 0.8
  no wiring                             626.3 ps
  as extracted                          928.5 ps    +302.2
each case against the extraction:
  no C                       41.6 fF                -299.0
  no R                                                -5.1
  C outn+outp|outn+outp       2.51 fF               -135.9
  C outn+outp|vdd             3.73 fF                -42.8
  C outn+outp|vss             2.13 fF                -32.3
  C M1.d+M10.d|outn+outp      1.71 fF                -28.2
  C clkb|outn+outp            1.08 fF                -21.3
  C clk|outn+outp             1.99 fF                -18.8
  C, the other 24            28.5  fF                -16.4
  R M1.d+M10.d                                        -1.8
  R, the other 7                                      -3.3
the classes' sum: C -295.7 of -299.0, R -5.1 of -5.1
```

So the coupling between the two outputs, 6 % of the capacitance, makes 45 % of
the slowdown. The largest class, 6.59 fF between the supplies, makes none.

## The cases

**Four are references:** `as extracted`, with nothing taken out; `no C`; `no R`;
and `no wiring`, which leaves the devices as extracted and nothing between them
but ideal connections.

**`no wiring` answers a question that comes before the wiring.** Part of what
changes after layout is the devices themselves, whose drawn shape sets their
stress and junctions. On two blocks:

|  | Schematic | The devices as drawn | Their wiring too |
| -- | -- | -- | -- |
| The mirror bank's `outa` on gf180mcuD, its ratio's error | 4,730 ppm | 2,881 ppm | 2,963 ppm |
| The same on sky130A | 3,333 ppm | 844 ppm | 1,386 ppm |
| The StrongARM's second decision, as above | 643.8 ps | 626.3 ps | 928.5 ps |

An agent that asked which wire had moved the mirror bank's ratio by 1,767 ppm
would have looked for something that isn't there. The wires make 82 ppm of it,
the other way.

**Then one case for each class of capacitance**, `C a|b`: the capacitors between
net `a` and net `b`, taken out. Every capacitor is in one class.

**And one for each net's resistance**, `R a`: the net made one node.

**A net and its mirror image are taken together**, `outn+outp`, by the symmetry
that the schematic declares. Taking the wiring off one side alone measures the
imbalance and not the wiring: off `outp`, the StrongARM speeds up by 468 ps,
more than without any wiring at all.

### Why capacitance is divided by pairs of nets

| How it is divided | The parts' sum | All at once |
| -- | -- | -- |
| One net at a time | −1,530 ps | −299 ps |
| One net and its image at a time | −457 ps | −299 ps |
| By pairs of nets, each with its image | −296 ps | −299 ps |

The first two count a coupling between two nets once with each. By pairs, the
parts are the whole's, so their sum says whether they act on each other.

A finer division would hold `M1.d` to `outn` apart from `M1.d` to `outp`, as
neither is the other's image. It makes 33 classes in place of 30. In the three
that it splits, both halves had the same sign, and the sums agreed within 0.1 ps
at both conditions tried. On a figure that is a difference between two sides,
the halves can act against each other and the class shows what is left. That
wasn't tried.

### Why a net's resistance isn't divided further

Resistance within one net is a mesh, which nothing divides by the device that
each part serves. What can be done to any mesh is to tie one device's terminals
to the net's port and leave the rest. On the mirror bank on sky130A, whose
ground's resistance moves `outa` by 540 ppm:

| Sources tied to the ground port | `outa` moves by |
| -- | -- |
| The reference's alone | −3,251 ppm |
| `outa`'s alone | +2,724 ppm |
| `outb`'s alone | −315 ppm |
| `outc`'s or `outd`'s alone | 0 ppm |
| All of them | −540 ppm |

Matched devices share the drop, and each one alone shows an imbalance several
times the whole. It is the same fault as taking one side of a pair. Which
devices belong together is the author's to say, so this is an edit of the
circuit by a program (`altered_circuits.md`, proposed in #670) and no class
here. `wiring_ablation(...)` still gives the lead: the downstream's first
question would have come back as `R` of the ground.

## Naming a group

Some wiring matters only together. The pump's 521 pairs were each noise. An
author who has a group in mind names it, and it counts as one net:

```python
wiring_ablation(
    bench().rate,
    together = {
        "slices": [net("DUT/mid0"), net("DUT/mid1"), net("DUT/mid2")],
        "DAC": [part("DUT/XD")],
    },
)
```

- `net(...)` is a net of the schematic, and `part(...)` every net inside a
  placed block.
- The classes are then `C slices|slices`, `C DAC|slices`, `C slices|vdd` and so
  on. A net is in one group at most.
- A group that has a net and not its image is an error, as it would take out one
  side of a pair.

**`largest = 40`** keeps the 40 classes of most capacitance and makes the others
one case, `C rest`, so that the parts still make the whole. A large effect in
the rest says that a group is missing. A small one may be two that cancel.

Left out, every class is a case, and more than 200 are refused with their number
and the two ways to have fewer. Ledare doesn't choose for the author, as size
says little about effect. Twelve blocks of this repository have 10 to 108
classes, and their 25 largest hold 91 to 100 % of the capacitance. No large
parent block was at hand to count.

## Rules

1. **A look's alone, and never evidence.** A spec refuses the word and says to
   write a look, as it does `only` of a population.
2. **After layout only**, on the full extraction. `postlayout = True` is
   required, and a target whose `pex` reduces its wiring is refused, as its
   `as extracted` wouldn't be the extraction. A variant with `pex = "full"`
   serves.
3. **`as extracted` is the check's own simulation.** It takes nothing out, so
   its session's request is the check's, and the cache answers it where it can.
4. **The block under test alone.** A `driver(dut())` copy in the fixture keeps
   its wiring.
5. **Nothing in a query may name a node of the wiring**, `extracted_net(...)`,
   as some cases don't have it.
6. **A wire that a loop break cuts keeps its resistance**, as at
   `pex = "capacitance_only"`, and has no `R` case. `<name>_plan` says so.
7. **No statistic and no nesting.** It takes an instance, `altered(...)` too,
   and no `monte_carlo(...)`.
8. **A case that can't be measured is a row that says why**, as any call of a
   look is. Where `as extracted` fails and one case measures, that case is the
   answer, as in the downstream's third question.

`<name>_check` holds the file's syntax and the groups' names against the
schematic. It can't list the classes, which need the layout. `<name>_plan` lists
them, with their size.

## Reading it

**Building the look writes the tables as text**, beside its Arrow files, one
small file for each figure that the measure returns:

```text
bazel-bin/scratch/looks/slow/
  calls.arrow
  figures.arrow
  wiring_ablation.arrow
  wiring_ablation/slow/cycles/
    cycles.0.decision_time.txt
    cycles.1.decision_time.txt
    cycles.1.energy.txt
    ...
```

- **The path is the query, the measure's label and the figure's field**, as
  `figures.arrow` has it, `cycles[1].decision_time`, with a dot for each
  bracket, so that a shell needs no quotes.
- **A file has the table above for each condition**, each condition named as
  `<name>_plan` names it. Cases that couldn't be measured come last, with why. A
  figure that isn't a quantity or a number, as whether a comparator decided, has
  its value for each case and no differences.
- **There is nothing to switch.** Who asks for an ablation wants its table, and
  next to the simulations it costs nothing.

For a script, `calls.arrow` gets a column, `wiring_ablation`, the case's name as
above, null of any other call. The name doesn't change with a redraw, where a
number would. `wiring_ablation.arrow` is new: for each class, its name, its
nets, its capacitance or its number of resistors.

The guide has to say, with the examples here:

- Read `no wiring` first, against the figure before layout.
- **The sum is a check.** Far from the whole, the classes act on each other: in
  the downstream pump's ground two groups made 136 µV apart and 179 µV together.
  Near it, it doesn't prove that they don't.
- An effect is what the figure would be without that class. It is no share.
- A figure that is made of two, as a rate from two delays, pairs its cases by
  their name.
- It finds a cause. The next step is a redraw, or an edit that tries one.

## How it runs

**The way of the mismatch budget's groups**
([mismatch_budget.md](done/mismatch_budget.md)), which `monte_carlo(...)`'s
`only` and `without` have. A mask on the call's condition says what is taken
out, and the compile program applies it where it writes the extracted block's
cards:

```proto
// What a simulation leaves out of an extracted block's wiring. Nets are the
// block's source schematic's (`Annotated.schematic`).
message WiringAblation {
  // The capacitors between a net of `a` and a net of `b`.
  repeated Pair capacitance = 1;
  // Nets that are one node each.
  repeated string resistance = 2;
  bool all_capacitance = 3;
  bool all_resistance = 4;

  message Pair {
    repeated string a = 1;
    repeated string b = 2;
  }
}
```

- **Most of the pieces exist.** The pool's block under test carries the cards
  and the schematic whose nets name them, which the planner reads to list the
  classes. The mirror images are `ledare/circuit/images.rs`'s. Making a net one
  node is what `"capacitance_only"` does to all of them
  (`ledare/circuit/reduction/wiring.rs`, `capacitance`). On the mirror bank it
  gave what resistors of 1 mΩ gave, within 0.1 ppm.
- **One is missing:** the images name the block's own nets alone. Nets inside
  two placed blocks that mirror each other would be classes of their own until
  the map goes inside.
- **The compile program refuses a net that the schematic doesn't have**, and a
  mask on a circuit without extracted wiring. Unset, the mask changes no request
  and no digest.
- **Each case is a session of its own**, and they run side by side. The
  StrongARM's 42 cases at one condition, four references, 30 of capacitance and
  8 of resistance, took about 16 s, one after another.
- **It needs nothing of #670**, the circuits that a program has edited. With a
  mask, a pool keeps one circuit under test, where #670 has to teach it several.

## What the downstream report asked for

A command that shorts all resistors, removes all capacitors, and then splits the
larger half again and again by net, by pair, by network and by device group. The
differences:

- **No halving.** Classes cancel. In the pump's own ablation, one class of
  capacitance out raises the pump's rate by 44 % and another lowers it by 22 %.
  A search that takes both out sees the difference, and may turn away from the
  half that holds them. The cases don't depend on each other, so running all
  takes no longer than a search's rounds one after another.
- **A look and no command**, so that the result is cached, can be cited and is
  at conditions that are written down.
- **No device groups within a net**,
  [as above](#why-a-nets-resistance-isnt-divided-further).

| The three questions | With this |
| -- | -- |
| The offset in the parent | `R` of the ground leads. Which bodies, an edit has to say. |
| The pump's rate | Refused at first, for its number of classes. Then `C slices\|slices` leads, where the group is named, or else a large `C rest` says that one is missing. |
| The stacks | The pairs of that net lead, and `no C` measures where the extraction doesn't. |

These are expectations. None was run.

## Not proposed

- **`wiring(...)` or `without_wiring(...)` as the word.** The first doesn't say
  what is done to the wiring, and the second reads as all of it gone. The word
  is written seldom, so it needn't be short.
- **A small change in place of taking out.** 10 % more of each class, times −10,
  gave the StrongARM's effects in nearly the same order, −302 ps in all. It
  would part from this where a circuit isn't linear in its wiring. One number
  for each class is easier to read, and nobody has asked for the other.
- **Adding one class to a circuit without wiring.** The question is what is
  wrong with this layout, so each case is this layout but for one thing.
- **A query for each class**, as a mismatch budget has for each group. Its
  groups are the author's and few. These come from the layout, and nobody knows
  them before it is drawn.
- **A program's edit for each class** (#670). It could do all of this, and each
  author would write the classes, the images and the references again.
- **A derivative by every element at once**, which a simulator with an adjoint
  analysis gives. ngspice has none for a transient.
- **Extracted blocks inside a schematic parent**, by `pex_overrides`. The mask
  could name them by their paths. It waits for someone who needs it.

## Decided

By Per on 2026-12-23:

- **The word is `wiring_ablation(...)`.**
- **The look writes the tables itself**, as text, one file for each figure, with
  no attribute, no target and no Python. *Rejected:* a function of the look's
  library that prints a table (every reader would write the same line of
  Python); a target of the listing for each such look; an attribute of
  `ledare_look` that asks for it (nobody would leave it out); one file of every
  figure (the StrongARM's measure returns 48 and has 42 cases, so 2,000 lines to
  open for one of them). Should a choice of figures be wanted, it belongs in the
  look's file, whose check can hold it to the type's fields.
- **This is built before #670.** It needs neither that change of planning nor
  the review of its Python module, and it answers a question that came up three
  times in two days.

## Steps

1. `WiringAblation` on a condition, and the compile program's part, held to
   cards edited by hand on the StrongARM and the mirror bank.
2. `wiring_ablation(...)` in a look, with `together` and `largest`, its classes
   in the planner, and `<name>_plan`'s listing.
3. The tables' column, `wiring_ablation.arrow` and the text files.
4. The guide in [looks.md](../looks.md), beside
   [the mismatch budget](../looks.md#a-mismatch-budget), with the StrongARM's
   table as its tested example, and a line that points to it where the guides
   say what to do when a figure fails after layout.
