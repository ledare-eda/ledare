<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: which wiring makes a figure change after layout

Status: implemented (proposed on 2026-12-23). The text below is the proposal as
approved. The decisions that each step recorded in `docs/internal/decisions/`
state what was built, and the guide is
[Which wiring changes a figure](../../looks.md#which-wiring-changes-a-figure).
Built across these pull requests:

- **#683 (step 1):** `WiringAblation` on a `Condition`, and the compiler's part.
- **#688 (step 2):** `wiring_ablation(...)` in a look, with `largest`, its cases
  in the planner and `<name>_plan`'s listing.
- **#689 (step 3):** the columns of `calls.arrow` and the text files.
- **#691 (step 4):** `together`.
- **#692 (step 5):** the guide, with the StrongARM's looks as its checked
  examples. No test holds the tables that it shows.

Where what was built differs:

- A net's mirror image keeps its resistance too, in every case, where a loop
  break cuts the net.
- An infinite figure's change is `+inf` or `-inf` and stands first.
- A list of more than 100 elements has one file, without tables, and a figure
  that no case measured has none.
- One case that fails while a search plans its next stage fails the look, as it
  fails a check, where rule 8 promises a row.
- `all wiring` is the check's own simulation where the look's loop breaks are
  the spec's. Otherwise a reduction by `pex` keeps other wires whole.
- A column, or a type's probe, of a net or a port that no device is on is
  refused, as a case can take it off the circuit.
- A group with a net that a loop break cuts keeps the resistance of all its
  nets.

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
  no wiring                             626.3 ps    -302.2
  all wiring                            928.5 ps
taken out of all wiring:
  C                          41.6 fF    629.5 ps    -299.0
  C outn+outp|outn+outp       2.51 fF   792.6 ps    -135.9
  C outn+outp|vdd             3.73 fF   885.7 ps     -42.8
  C outn+outp|vss             2.13 fF   896.2 ps     -32.3
  C M1.d+M10.d|outn+outp      1.71 fF   900.3 ps     -28.2
  C clkb|outn+outp            1.08 fF   907.2 ps     -21.3
  C clk|outn+outp             1.99 fF   909.7 ps     -18.8
  ...
  R                                     923.3 ps      -5.1
  R M1.d+M10.d                          926.7 ps      -1.8
  ...
the classes add up to: C -295.7 of -299.0, R -5.1 of -5.1
```

So the coupling between the two outputs, 6 % of the capacitance, makes 45 % of
the slowdown. The largest class, 6.59 fF between the supplies, makes none.

## The cases

**Four are references:** `all wiring`, with nothing taken out; `no wiring`,
which leaves the devices as extracted and nothing between them but ideal
connections; and `C` and `R`, all of the capacitance or all of the resistance
taken out.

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

**A net and its mirror image are taken together**, `outn+outp`, by the
schematic's `symmetric` and `mirrored` pairs, inside placed blocks too. An OTA's
input pair is only `mirrored`, as the circuit around it isn't symmetric, and its
two sides belong together all the same. A net that the pairs give no image is
taken alone. Taking the wiring off one side alone measures the imbalance and not
the wiring: off `outp`, the StrongARM speeds up by 468 ps, more than without any
wiring at all. Where the pairs contradict each other there are no images at all,
and each table says so in its first line, as its classes are then one-sided.

**A net is named as sign-off names it**, `outn`, or `XC/tail` inside a placed
block. No net's name has a `+` or a `|`.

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

Matched devices share the drop. Tying the reference's or `outa`'s alone
unbalances them and shows five and six times the whole. It is the same fault as
taking one side of a pair. Which devices belong together is the author's to say,
so this is an edit of the circuit by a program (`altered_circuits.md`, proposed
in #670) and no class here. `wiring_ablation(...)` still gives the lead: the
downstream's first question would have come back as `R` of the ground.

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

- `net("DUT/mid0")` is a net inside the block, `port("DUT.outp")` the net on one
  of its ports, as a bench writes them, and `part("DUT/XD")` every net inside a
  placed block, but for those that its ports carry out.
- The classes are then `C slices|slices`, `C DAC|slices`, `C slices|vdd` and so
  on, and `R slices`.
- **Refused:** a group that has a net and not its image, which would take out
  one side of a pair; a net in two groups; a group with the name of a net; and a
  `part` that holds no net of its own.

**`largest = 40`** keeps the 40 classes of most capacitance and makes the others
one case, `C rest`, so that the parts still make the whole. A large effect in
the rest says that a group is missing. A small one may be two that cancel.

**Without `largest`, every class is a case**, and a measure with more than 200
cases at one condition is refused, with their number. The author then names
groups, which makes fewer cases of either kind, or states `largest`, with which
nothing is refused. Ledare doesn't choose, as size says little about effect.
Twelve blocks of this repository have 10 to 108 classes of capacitance, and
their 25 largest hold 91 to 100 % of it. No large parent block was at hand to
count.

## Rules

1. **A look's alone, and never evidence.** A spec refuses the word and says to
   write a look, as it does `only` of a population.
2. **After layout only**, `postlayout = True`, and **on the wiring that the
   target's simulations have**. The question is why the check's own figure
   changed. So a target whose `pex` reduces its wiring has that wiring ablated,
   and each table says how far it was reduced, as a look's tables do. At
   `"capacitance_only"` there is no `R` case, and `no wiring` is the same
   circuit as `C`. ([Tried](#on-reduced-wiring).)
3. **`all wiring` is the check's own simulation.** It takes nothing out, so its
   request is the check's, and a transient's, a DC sweep's or a noise analysis's
   comes from the cache where that has it. Operating points and AC analyses
   share sessions with others, so theirs may run again, as in any look
   ([looks.md](../../looks.md#what-a-look-builds)).
4. **The block under test alone.** A `driver(dut())` copy in the fixture keeps
   its wiring.
5. **Nothing in a query may name a node of the wiring**, `extracted_net(...)`,
   as some cases don't have it.
6. **A wire that a loop break cuts keeps its resistance**, as at
   `pex = "capacitance_only"`, in the cases `R` and `no wiring` too. Neither it
   nor its image has an `R` case. `<name>_plan` says so.
7. **No statistic and no nesting.** It takes an instance, `altered(...)` too,
   and no `monte_carlo(...)`.
8. **A case that can't be measured is a row that says why**, as any call of a
   look is. Where `all wiring` fails and one case measures, that case is the
   answer, as in the downstream's third question. A table then has the values
   and no differences.

`<name>_check` holds the file's syntax and the groups' names against the
schematic. It plans the look on the schematic, which has no wiring, and there
the population is one call, `all wiring`, so that the check of the columns and
the window holds as before. It can't list the classes, which need the layout.
`<name>_plan` lists them, with their size.

### On reduced wiring

The StrongARM's own target states `pex = "aggressively_reduced"`, which leaves
61 of its 112 nodes and 190 of its 317 cards. The same cases on that wiring:

|  | Full extraction | Aggressively reduced |
| -- | -- | -- |
| All wiring | 928.5 ps | 927.3 ps |
| `C` | −299.0 ps | −298.5 ps |
| `R` | −5.1 ps | −4.0 ps |
| `C outn+outp\|outn+outp`, 2.51 fF | −135.9 ps | −135.6 ps |
| The classes of capacitance | 30, −295.7 ps in all | the same 30, −295.3 ps in all |

No class's capacitance differs by 0.01 fF, and no class's effect by more than
0.3 ps for capacitance or 0.7 ps for resistance. A reduction keeps each wire's
nodes named after its net, which is what the classes rest on. Where the
resistance is what is asked about, a variant with `pex = "full"` is the better
target, as the guide says of `pex` already.

The figures elsewhere in this proposal are of the full extraction.

## Reading it

**Building the look writes the tables as text**, beside its Arrow files, one
small file for each figure that the measure returns:

```text
bazel-bin/scratch/looks/slow/
  calls.arrow
  figures.arrow
  wiring_ablation/slow/cycles/
    cycles.0.decision_time.txt
    cycles.1.decision_time.txt
    cycles.1.energy.txt
    ...
```

- **The path is the query, the measure's label and the figure's field**, as
  `figures.arrow` has it, `cycles[1].decision_time`, so that a shell needs no
  quotes: each run of characters other than letters, digits, `_`, `+` and `-` is
  one dot, and `voltages["X1/mid"]` is `voltages.X1.mid.txt`. The file's first
  line has the field in full. Two fields that come to one name share the file,
  one after the other.
- **A file has the table above for each condition**, each condition named as
  `<name>_plan` names the one that is simulated. It has a row for every case,
  the classes of each kind sorted by their effect on this figure. Those that
  couldn't be measured come last, with why. A figure that isn't a quantity or a
  number, as whether a comparator decided, has its value for each case and no
  differences. The last line, what the classes add up to, is left out for a kind
  of which a class has no figure, as a partial sum would read as an interaction.
- **There is nothing to switch.** Who asks for an ablation wants its table, and
  next to the simulations it costs nothing.

For a script, `calls.arrow` gets two columns, both null of any other call:
`wiring_ablation`, the case's name as above, and `wiring_ablation_capacitance`,
what it takes out, null of an `R`. A script pairs cases by the name. A call's id
ends in the case's place, which a redraw moves.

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
([mismatch_budget.md](mismatch_budget.md)), which `monte_carlo(...)`'s `only`
and `without` have. A message on the call's condition says what is taken out,
and the compile program applies it to the extracted block's cards:

```proto
// What a simulation leaves out of the wiring of one placed extracted block.
message WiringAblation {
  // The block's instance, from the testbench: `DUT`.
  string instance = 1;
  // The capacitors between a net of `a` and a net of `b`.
  repeated Pair capacitance = 2;
  // Nets that are one node each.
  repeated string resistance = 3;

  // Nets as the flat schematic names them (`Annotated.schematic`), as
  // `BrokenNet.net` does.
  message Pair {
    repeated string a = 1;
    repeated string b = 2;
  }
}
```

- **The message lists its nets, with no flag for all.** The case `C` is one pair
  of every net with every net, and `R` lists the nets, less one that a break
  cuts, which the planner knows.
- **It names the instance**, as a `driver(dut())` places the same module, which
  keeps its wiring. The compile program gives the ablated instance a copy of the
  module, as it does where a break changes one.
- **The pieces exist.** The planner's first round has the cards, the schematic
  and its intents, which is all that the classes need. The images of every flat
  net are the symmetry test's (`flat_mirror`, `ledare/signoff/symmetry`, with
  its mirrored pairs), which would move to `ledare/circuit`. Making a net one
  node is what `"capacitance_only"` does to all of them
  (`ledare/circuit/reduction/wiring.rs`, `capacitance`). On the mirror bank it
  gave what resistors of 1 mΩ gave, within 0.1 ppm.
- **It is applied before everything else that edits the circuit**, drives,
  breaks and meters, so that what they find, and what the captures and the
  readings after layout read, is the ablated circuit.
- **The compile program refuses** a net that the schematic doesn't have, and an
  instance without extracted wiring. Unset, the message changes no request and
  no digest.
- **A net that no device is on may lose its last card**, as the CDAC's and the
  power switch's `vss`, which have capacitors alone. A port stays a port, and a
  net inside is gone from the circuit. Making a net one node must not fall back
  to leaving it whole, as the reduction's own joining does there, which would
  read as no effect.
- **Each case is a session of its own**, and they run side by side. The
  StrongARM's 42 cases at one condition, four references, 30 of capacitance and
  8 of resistance, take about 16 s of one core.
- **It needs nothing of #670**, the circuits that a program has edited. With
  this message, a pool keeps one circuit under test, where #670 has to teach it
  several.

## What the downstream report asked for

A command that shorts all resistors, removes all capacitors, and then splits the
larger half again and again by net, by pair, by network and by device group. The
differences:

- **No halving.** Classes cancel. In the pump's own ablation, one class of
  capacitance out raises the pump's rate by 44 % and another lowers it by 22 %.
  A search that takes both out sees the difference, and may turn away from the
  half that holds them. The cases don't depend on each other, so with enough
  cores they take the time of one.
- **A look and no command**, so that the result is cached, can be cited and is
  at conditions that are written down.
- **No device groups within a net**,
  [as above](#why-a-nets-resistance-isnt-divided-further).

| The three questions | With this |
| -- | -- |
| The offset in the parent | `R` of the ground leads. Which bodies, an edit has to say. |
| The pump's rate | Refused at first, for its number of classes. Then `C slices\|slices` leads, where the group is named, or else a large `C rest` says that one is missing. |
| The stacks | The pairs of that net lead, and `C` measures where `all wiring` doesn't. |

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
- **Extracted blocks inside a schematic parent**, by `pex_overrides`. The
  message could name them, by their instances. It waits for someone who needs
  it.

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
- **It is on the wiring that the target simulates**, reduced or not (decided
  after the review). *Rejected:* the full extraction alone, a reduced target
  refused, as the proposal first had it: the author asks about the check's
  figure, the answers agree, and most of the example blocks would have needed a
  variant.
- **This is built before #670.** It needs neither that change of planning nor
  the review of its Python module, and it answers a question that came up three
  times in two days.

## Steps

1. `WiringAblation` on a condition, and the compile program's part, held to
   cards edited by hand on the StrongARM and the mirror bank.
2. `wiring_ablation(...)` in a look, with `largest`: the classes in the planner,
   which the look's own choice of calls shares, the images inside placed blocks,
   and `<name>_plan`'s listing.
3. The two columns and the text files.
4. `together`.
5. The guide in [looks.md](../../looks.md), beside
   [the mismatch budget](../../looks.md#a-mismatch-budget), with the StrongARM's
   table as its tested example, and a line that points to it where the guides
   say what to do when a figure fails after layout.
