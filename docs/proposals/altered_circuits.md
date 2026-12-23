<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a look on a circuit that a program has edited

Status: proposed on 2026-12-23. Nothing here is built. The
[Python module](#the-python-module) is a draft for review, tried as a prototype.

A look can run a block's bench at other conditions and with other stimuli. It
can't change the circuit. An agent that asks "is the loss gone if this coupling
isn't there" or "would the loop settle with 5 µA more here" writes out a
session's deck, edits it with a script and runs it by hand.

On a downstream 12-bit converter that was a large part of the work. One agent's
hand-run decks took 60 hours of one core. They were outside every cache, lost
with a scratch directory once, and couldn't be cited. Of the 70 named edits in
its script, 40 changed the circuit. Most served one experiment for a day.

This proposal lets the author write the edit as a program, and has Ledare run a
look on the result. Ledare offers no library of edits, as they are the
experiment's own.

## What the author writes

A program, as an ordinary Bazel binary in any language. In Python, with the
module below:

```python
from ledare.circuit.edit import serve


def add_trim(circuit, parameters):
    pump = circuit.block("XC")
    amps = parameters.quantity("current", "A")
    pump.add("ITRIM", current_source=dict(p="vdd", n="fb", value=dict(dc=amps)))


if __name__ == "__main__":
    serve(add_trim)
```

A look that names it:

```python
look(
    queries = {
        "trim": query(
            simulate = [bench().conversion],
            conditions = corners() * sweep("trim", q("2e-6 A"), q("5e-6 A")),
            circuit = edited("add_trim", current = condition()["trim"]),
            columns = [v(net("DUT/XC/fb"))],
        ),
    },
)
```

And its target:

```starlark
py_binary(
    name = "add_trim",
    testonly = True,
    srcs = ["add_trim.py"],
    deps = ["@ledare//ledare/circuit/edit"],
)

ledare_look(
    name = "trim",
    src = "trim.look",
    block = "//blocks/comparator",
    edits = {"add_trim": ":add_trim"},
    pdk = "gf180mcuD",
    plans = True,
)
```

The word is `edited`, as a look's `altered(...)` already means a bench's
instance with other parameters.

## What it means

1. **The parameters are worked out before anything simulates**, for each call at
   the condition that it simulates at, its instance's own `at = pvt(...)`
   included. They may read `condition()`, `p()`, `r()` and the look's formulas,
   so a value can differ by corner or be swept.
2. **The program runs once for each distinct set of values.** It sees the
   circuit and the values. It sees no condition, stimulus or result. The same
   request must give the same circuit, as the build may run it again.
3. **Ledare checks the circuit that comes back.** It holds schematic modules to
   `circuit.proto`'s rules, but for two: an edited module may hold ideal
   elements, and its design intents are dropped, with those of the modules above
   it. A source on one output breaks a declared symmetry, and the intents are
   for a layout that this circuit won't have. The compile program checks an
   extracted module's cards, as it does today. **A gate that the edit leaves
   undriven is refused**, before and after layout: one that no port reaches
   through channels, resistors, inductors, switches and voltage sources,
   independent or controlled, and that wasn't so before the edit. Today's check
   of floating gates doesn't read ideal elements, and would refuse a gate that a
   source drives. A net that only a current source and capacitors hold has no
   operating point, and needs a large resistor beside them.
4. **Ledare lists what changed**, by the paths of the instances, in
   `<name>_plan` and in the look's tables. It compares what the circuits hold
   and not how they are written: a copied or renamed module, another order or a
   dropped intent is no change. A program that changed nothing is an error.
5. **The parameters that the program says it used must be those that it was
   given**, so that a misspelled optional one can't fall back to its default. It
   is a contract, as Ledare can't see into a program of any language. The Python
   module keeps it for its users.
6. **The bench's own instances and measurement types run on the new circuit**,
   cached as any look's. What a formula computes from `p()`, `r()` or
   `schematic()` stays the authored block's, as the bench's intent does: a
   mirror's expected ratio doesn't follow an edit of its multiplier. A
   `driver(dut())` in a fixture is copies of the authored block too, and
   `driver(dut(), child = ...)` of its authored child.
7. **Every net, port, terminal and source that the query names is the new
   circuit's.** `v(net("DUT/plate"))` reads a net that the program added, and so
   may a type's probe, `altered(bench().x, probes = [net("DUT/plate")])`. A name
   that the program removed is refused. `i(source("DUT/VSENSE"))` reads the
   current of a voltage source that it added. To measure another current, add a
   source of 0 V in series.
8. **After layout, the edit is of the full extraction.** A target whose `pex`
   reduces its wiring is refused, so that a query without `circuit` beside one
   with it never compares a full extraction with a reduced one.
9. **It is never evidence for a spec.** Only a look takes `circuit`, its tables
   are marked as of an edited circuit, and the edited module has a name of its
   own.

**Refused at first in an edited extracted circuit:** Monte Carlo, a break of a
loop, and `term(...)`. Each reads records of which device a finger is, which an
edit can leave untrue. For the same reason a bias point's table names the
fingers of an edited extraction by their cards. A schematic in which the program
put an extracted block is refused these alike. A circuit of schematics alone
takes all three. (No look simulates `gradients(...)`, edited or not.)

**A target with `pex_overrides` takes no `circuit` at first.** Its extracted
children can be reduced, each in its own way, so that rule 8 would have to hold
of each. A program can put full extractions into a schematic itself
([below](#another-blocks-circuit)).

## What crosses to the program

One file in and one out, `--request=<file>` and `--response=<file>`:

```proto
message EditRequest {
  Circuit circuit = 1;
  // The other circuits that the look declares, by its names for them.
  map<string, Circuit> others = 2;
  map<string, Value> parameters = 3;
}

message Circuit {
  // The block's schematic, or the full extraction.
  ledare.Package package = 1;
  // Of an extracted block, its schematic.
  ledare.Package schematic = 2;
  // Which net is the mirror image of which, by the schematic's symmetry: of
  // each module of the schematic, by its name.
  map<string, ledare.NetImages> images = 3;
}

message Value {
  oneof kind {
    ledare.Quantity quantity = 1;
    double number = 2;
    bool flag = 3;
    string text = 4;
    ValueList list = 5;
  }
}

// Values of one kind. A list holds no list.
message ValueList {
  repeated Value values = 1;
}

message EditResponse {
  ledare.Package circuit = 1;
  // The names of the parameters that the program used.
  repeated string used = 2;
  // The circuit that each extracted module came from: its name in `others`, or
  // empty for the look's own block.
  map<string, string> origins = 3;
}
```

- **The schematic is needed beside an extracted circuit.** A wire's nodes are
  named after its net, `tP.n3`, and a net inside a placed block can have the
  same form, `XX1.n2`. Only the schematic's nets tell the two apart.
- **`origins` lets Ledare find that schematic again** for a module that the
  program copied or renamed, so that the look can name its nets.
- **A map, not a message of each program's own.** The downstream script's edits
  took one string each, and 45 of 67 took it apart by hand. A map keeps types
  and units and needs no schema for an experiment of a day. What it gives up is
  that a wrong name or unit is found when the program runs, before anything
  simulates, and not by the look's check.

## The Python module

Optional: a program may use the protobuf classes alone. It is public API, so
each function here is to be reviewed before it is built. Every object gives the
protobuf message under it, as `.raw`.

| `circuit`, the look's block or `circuit.other("pump")` | What it does |
| -- | -- |
| `block(path = "")` | The block at a path, `"XC/XP"`, copied so that a change reaches that place alone. Asked twice, it gives the same copy. A path through an extracted block is refused, as it is flat. |
| `replace(path, other, ports = {}, ties = {})` | Puts another circuit in place of an instance of a schematic. A port of the new block joins the net of the old one's port of its name, or of the one that `ports` gives for it, or the parent's net that `ties` gives. A port on either side that is left over is refused, and so is an unknown name. The other circuit is copied as it is now, and what was selected inside the old one is refused from then on. |

| A block | What it does |
| -- | -- |
| `new_net(name)` | Declares a net. A name that is taken, in any case of its letters, is refused. |
| `add(name, <kind> = ...)` | Adds an element of any kind of `circuit.proto`'s `Device`. Its nets exist or were declared. |
| `add_finger(name, like = t)` | Adds one finger of a transistor of this block on the same nets, at its size. After layout that is the finger itself, with what the extraction measured of it. |
| `transistors(gate = None, channel = None, polarity = None, name = None, count = None)` | The MOSFETs, or an extracted block's fingers, that meet all that is given: the net on the gate, the two nets of the channel either way round, `"n"` or `"p"`, which an extracted finger has by its cell, as the schematic's devices state it. `name` is for a schematic. |
| `capacitors(a, b = None, count = None)` | The extraction's wiring capacitors on `a`, or between `a` and `b`, each a net or a set of nets, each capacitor once. |
| `resistors(nets, count = None)` | The extraction's wiring resistors within each of the nets. |
| `remove(items)` | Removes elements of this block. |
| `net_of(node)` | The net that a node is on: `tP` of `tP.n3`. |
| `image(net)` | The net's mirror image by this block's own schematic, or the net itself where it is its own. A block whose pairs give no symmetry is an error, and so is a net that has no entry: one inside a placed block of an extraction, or one that the program declared. |

| A selection or a transistor | What it does |
| -- | -- |
| `wires.scale(factor)` | Values times a factor that isn't negative. 0 takes a capacitor out. No resistor goes under 1 mΩ, the least that the compiler takes: 0 or a small factor sets it there, and the listing of changes shows the value that it has. |
| `wires.farads()`, `wires.ohms()` | The plain sum of the values. Of resistors it is no equivalent resistance. |
| `t.gate`, `t.body`, `t.channel` | The nets on its terminals, `channel` the two ends' together. |
| `t.gate_node`, `t.body_node`, `t.end_node(of)` | The node that the terminal is on, after layout one of its net's: `tail.t8`. A meter in series with one finger goes between this node and the finger, as one from the net itself would bypass the wire to it. |
| `t.move_gate(to)`, `t.move_body(to)`, `t.move_end(of, to)` | Moves a terminal to another net or node, `move_end` the end of the channel that is on net `of`. |

And `parameters.quantity(name, unit)`, a float in that unit, `.number(name)`,
`.flag(name)` and `.text(name)`, each strict about its kind. A list is read by
the same functions with an `s`, `quantities(name, unit)`. `name in parameters`
asks for an optional one, and counts as its use only where it is there.

**Six rules keep an edit from going wrong without a sign.** Each comes from a
fault that a review found in the prototype.

1. **There is no drain or source.** After layout the two are an accident of how
   a finger was drawn: of the StrongARM's six fingers on `inp`, three have
   `tail` on the drain and three on the source, where the schematic's M1 has it
   on the source. So an end of the channel is named by its net.
2. **A net is declared before it is used.** A source from `vdd` to `tial` passed
   every check.
3. **A selection that finds nothing is an error, and so is each net in it that
   the block doesn't have.** The resistors of `{"vdd", "vsss"}` came out as
   `vdd`'s alone. `count` holds a selection to a number, so that an added driver
   can't drive gates that a misspelling left where they were.
4. **What a program added is never taken for the layout's wiring.** `capacitors`
   gives the extraction's alone. An ablation would otherwise remove the
   experiment's own capacitor.
5. **An element belongs to the block that it was selected from**, until it is
   removed or its block replaced. Every function that takes one checks it, as
   two extractions of one schematic have elements that look the same.
6. **A circuit that is brought in is itself, all the way down.** A module whose
   name is taken by other content gets another name, and content is compared
   with what the module places. Otherwise a changed block inside a replacement
   is dropped for the one that was there.

What it rests on:

- **The parts that read an extraction exist** in `ledare/layout/names.py` and
  `ledare/circuit/cards.py`, which the current DAC's characterization uses to
  edit extracted circuits. `replace` follows the splice that `pex_overrides`
  does (`ledare/spec/dut/splice.rs`), which already renames an extraction by its
  target, as a block and a variant of one schematic name theirs alike.
- **A prototype of the module as it stands here** made the downstream project's
  hardest edits on this repository's blocks: a current into a placed block's
  net, gates moved onto a net that an ideal gate drives, a source in series with
  each gate node, a tail's end moved to a bias, a replica of one finger, a
  transistor of another size on a source that steps, and a comparator replaced
  by another block's extraction. Each passed `circuit.proto`'s checks and rule
  3's of the gates, and the four that suit an extracted block did so before and
  after layout. There the format can't hold the added elements yet, so only
  their nets were checked.
- **It refused the faults of two reviews**: a net misspelled, alone or in a set,
  or declared twice, a selection of nothing or of the wrong number, a port left
  over, an element of another block, a removed one or one of a replaced block,
  and a gate on a net that nothing drives. A block replaced twice, with a change
  between, came out as the second. They are the first tests of step 2.
- **An earlier draft's prototype** repeated three edits that Ledare makes today,
  the Miller OTA's removed overlap and the current DAC's removed coupling and
  shorted ground, and gave the same cards.
- **Edits of an extracted circuit simulated.** About a hundred, of the
  StrongARM's wiring, ran on its own bench through Ledare's internal runner
  ([below](#which-wiring-makes-the-difference)).
- **Not tried:** a simulation of an edit that adds an element or a block,
  `serve` and the parameters.

Left out until an experiment needs it: selecting a finger of an extracted block
by its schematic device or its place, and helpers for waveforms. A device of
another size is an `add` that states its size.

Questions for the review:

1. **Objects, not functions on the messages.** An earlier draft had functions
   that took the module each time. A selection must know its block for `remove`
   to be safe, and a net must be known as declared, which a message can't hold.
2. **`block` copies.** Editing every instance of a block at once takes a loop
   over their paths.
3. **`add_finger`** is there because copying a device copies all its fingers and
   its multiplier, and a replica wants one.
4. **A device of another size** needs its cell and its class stated, which a
   program reads off another device's `.raw`. Whether `add_finger` should take a
   width instead is open.
5. **`end_node(of)` and `move_end(of, to)`** name an end by its net, by the
   first rule. An edit that inserts something reads the node, then moves the
   end. One function for both, `insert(...)`, is open.
6. **The names**, of the functions, and of `ledare.circuit.edit`, a placeholder.

## Another block's circuit

An edit may put another block's circuit into this one, as a redesigned pump
inside a comparator that isn't redrawn yet. A variant's `children` swaps a child
only for one of the same code. The look declares the block, and the program asks
for it by name:

```starlark
ledare_look(
    name = "new_pump",
    src = "new_pump.look",
    block = "//blocks/comparator",
    edits = {"swap_pump": ":swap_pump"},
    extracted_circuits = {"pump": "//blocks/charge_pump:charge_pump_tapered"},
    pdk = "gf180mcuD",
    plans = True,
)
```

```python
def swap_pump(circuit, parameters):
    circuit.replace("XC", circuit.other("pump"), ties={"gh": "vdd", "vsf": "vss"})
```

`schematic_circuits` gives a block's schematic in the same way. A string
parameter can choose among several.

**It needs no new target.** Each block and variant with a spec already has
`<name>_block_under_test_files`, with the block's visibility, for a parent that
simulates it extracted. It gives the schematic, and the full extraction of a
layout that passed LVS, and building it runs none of the block's simulations.
The look finds it by the block's name, as it finds the block's pools.

*Rejected:*

- **The circuit as the program's own `data`.** It works for a schematic today
  with nothing from Ledare. But the look runs the program as a tool, and Bazel
  builds a tool's `data` in a configuration of its own: tried on the inverter,
  its layout was drawn and extracted a second time. Running the program in the
  other configuration avoids that and then fails where the build's workers
  aren't of the machine's own kind, which Ledare is designed for. And Ledare
  wouldn't know whose schematic a module has. `data` stays right for any other
  file.
- **A target for each extraction**, `<block>_<pdk>_extracted_circuit`, which an
  earlier draft had: 63 more targets for what exists.

## How it runs

How many sets of values there are is known only when the look is planned, and
not when Bazel loads the BUILD files. So the program doesn't get a target, or an
action, for each:

1. The look's planning works out the parameters and writes the distinct requests
   of each program.
2. One action for each program runs it on each of its requests in turn.
3. An action checks the circuits and lists what changed. Every later round, the
   listing and the tables read its result, and none runs the program again.
4. A session is keyed by its request, as today. Two edits that give one circuit
   share their simulations, and a new value simulates only what is new. Of
   operating points and AC analyses that is less than it sounds, as
   [several share a session](../looks.md#what-a-look-builds), which runs again
   when one joins it.

Changing the program or adding a value runs step 2 again for that program's
requests, seconds of work. A program that isn't deterministic would do harm: one
key would stand for two circuits, and a table could be of neither.

`<name>_check` stays what it is, a test that draws and simulates nothing. Where
the program's inputs are all schematics it runs the program and checks the
names. Where one is an extraction, the look's own block after layout or any of
its `extracted_circuits`, it can't without drawing a layout. It then checks the
parameters, and leaves the program and the names to `<name>_plan`, as it leaves
an `extracted_net` to the tables.

An edit program is a test-only tool, as other programs that read files for a
test are, and no block code: what
[the decisions](../internal/decisions/blocks.md#all-blocks) say of block code's
purity stands.

## Which wiring makes the difference

A figure that falls short after layout raises one question first: which of the
wiring does it. A downstream agent asked it three times in two days and answered
by removing one class of extracted elements after another by hand, about 40
decks for one of them, and
[asked for a tool](#what-the-downstream-report-asked-for).

It is the same mechanism as an edit: one edit for each class, one reading, a
table. It differs in one way. The edit is the same for every block, so Ledare
should own it and not each author.

**Tried on the StrongARM** on gf180mcuD, its second decision at ss, 125 °C and a
common mode of 0.8 of the supply: 643.8 ps as a schematic and 928.5 ps
extracted. Without any wiring capacitance it is 299 ps faster, and without any
wiring resistance 5 ps faster.

| How the capacitance is divided | The parts' sum | All at once |
| -- | -- | -- |
| One net at a time | −1,530 ps | −299 ps |
| Mirror images together, a net at a time | −457 ps | −299 ps |
| Mirror images together, each capacitor once, by the pair of nets it joins | −296 ps | −299 ps |

- **The first two divisions overlap.** A coupling between two nets is taken out
  once with each of them, so their sums needn't be the whole.
- **One net at a time misleads besides.** Taking the wiring off `outp` and not
  `outn` unbalances the comparator, and the figure shows the imbalance: −468 ps
  for one net, more than for all of them.
- **What a class is:** a pair of nets, each with its image, so that `inp` to
  `outp` and `inp` to `outn` are one. A finer division takes a pair of nets with
  the pair of their images, which holds those two apart: 28 classes where this
  makes 25. Which tells more is open, as the two couplings act against each
  other on a difference.
- **The last division answers the question.** 2.51 fF between the two outputs
  makes 136 of the 299 ps, 6 % of the capacitance and 45 % of the effect. The
  outputs to the supplies make 75 ps, and everything else less than 30 each.
- **Of parts that don't overlap, the sum is a check.** Far from the whole, it
  shows that they interact: in the downstream pump's ground network two groups
  made 136 µV apart and 179 µV together. Near it, it doesn't prove that they
  don't, as interactions can cancel. Each row is the effect of taking that class
  out, and no share of a total.
- **A small change says the same here.** 10 % more of each class, its effect
  times −10, adds up to −302 ps, in nearly the same order. So sensitivity and
  removal are one edit with another factor, which is why the module has `scale`.
  They part where a circuit isn't linear in its wiring.

### What the downstream report asked for

It asked for a search that splits the larger half again and again. Two things
speak against that:

- **Classes cancel.** In its own table, taking one class of capacitance out
  raises the pump's rate by 44 %, and taking another out lowers it by 22 %. A
  search that takes both out together sees the difference, and may turn away
  from the half that holds them.
- **It isn't needed.** The sessions are independent and a pool runs them side by
  side. The StrongARM's took 25 cases, with its two supplies as one.

### Where it would go

As a population of a measure, as `monte_carlo(...)` is of samples and, in a
spec, `gradients(...)` of sixteen cases that Ledare defines (made-up syntax):

```python
"slow": query(
    simulate = [wiring(bench().decisions)],
    conditions = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
),
```

Ledare reads the classes from the extraction and the mirror map and runs a case
for each. It fits, as the cases are one measure's at one condition, and nobody
writes them down. An axis of the conditions would have to be written, and a
class of wiring isn't something that a block operates at.

Where it differs from the two populations that exist:

- **The number of cases is the layout's.** By the finer division, eight blocks
  of this repository have 10 to 108 classes of capacitance. A case is therefore
  known by its nets, `outp|outn`, in a column of the tables, and not by its
  number, which a redraw would change.
- **Two cases are references:** none of the wiring changed, and all of it.
- **It is after layout only.** The look's check plans on the schematic, so it
  can't list the classes, and leaves them to `<name>_plan`, as it leaves an
  `extracted_net` to the tables. A look refuses `gradients(...)` in `simulate`
  today for a reason of this kind.
- **It isn't a sample.** No `seeds`, no statistic, and not inside
  `monte_carlo(...)`.

**The author must be able to name a group.** Classes by pairs alone would have
missed what the downstream pump's agents looked for longest. 62 fF among the
nodes of its slices made its rate a quarter higher at one corner: 521 pairs,
none above 2.3 fF. Ranked by size, each of them is noise. So a group of nets
counts as one, written by the author:

```python
wiring(bench().rate, together = {"slices": nets_of_the_slices})
```

And where there are more classes than a run should take, the largest are cases
and the rest are one case, so that the parts still make the whole. A large
effect in the rest says that a group is missing, though a small one may be two
that cancel. Size alone doesn't choose well: the StrongARM's largest class, 6.6
fF between its supplies, has no effect.

It needs the same change of planning as `edited(...)`, a circuit for each call,
so it is a step after that one and a proposal of its own.

A figure is often computed from two measures, as the pump's rate from two
delays. Their cases then pair by the class's name.

What stays an edit is a question that isn't of classes, such as some devices'
bodies tied to the port:

```python
for t in pump.transistors(gate="tP", polarity="n"):
    t.move_body("vss")
```

That stands in for grouping a substrate's resistors by the device that each
serves, which a mesh doesn't define and which cost the downstream agents the
most.

## What the guide must say

None of this is obvious from Bazel's or Ledare's other documentation, so it is
part of the work, in [looks.md](../looks.md) and in the public page on
calculations and checks of an author's own, `docs/beyond_the_spec.md`, which a
change of its own adds:

- A full example, from question to table, of each of three edits: one wiring
  element removed, an ideal element added, another block swapped in.
- **How to use another block's circuit:** declare it on the look, and which of
  the two attributes to use.
- **Why not `data` or a `genrule` for it**, whose `tools` have the same fault:
  the other block's layout is drawn a second time.
- **That `args` and `env` of the binary don't apply**, as Ledare runs it and not
  `bazel run`. Values come as parameters.
- How to run the program by hand on a request, to debug it.
- That times copied from a bench into a parameter go stale without a sign, and
  that a switch on the block's own nets can often time itself.
- That the result finds a cause and is no evidence for a spec.

A test holds the guide's examples to what builds, as it does for looks today.

## What changes in Ledare

- **The format:** `circuit = edited(...)` in a query that simulates.
- **Planning:** a pool has one block under test today. A look's pool would have
  one for each distinct set of parameters, and each call names its own. This is
  the largest part.
- **Added elements in an extracted circuit.** `circuit.proto`'s `Cards` would
  hold a list of typed `Device`s beside its cards, which the compile program
  writes as it writes a schematic's. What reads the wiring, as the selections
  above do, reads the cards alone and stays as it is. What reads nets has to
  read both: the planning's look-up of a node (`ledare/circuit/cards.rs`,
  `nodes`), the compile program's check of a name, and the capture of an
  operating point, which saves an extraction's nets by the schematic's names
  (`compile/deck.rs`) and would save the declared ones too.
- **The stress estimate.** The compiler refuses an extracted transistor of
  gf180mcuD without it, and a session takes one scale of it. Ledare puts the
  look's block's own on each extracted module of an edited circuit, another
  block's too.
- **Names:** a look's paths are held to the authored schematic today, and would
  be held to the edited circuit's nets: of an extraction, its schematic's and
  the declared ones, less those that the edit left without an element. A type's
  probe can already name a node of the cards. A current of a voltage source
  inside the block is a save that the compile program doesn't have.
- **Python:** the module above.

## Not proposed

- **A library of named edits**, as the downstream project asked. Most of its 70
  were specific to one circuit, and its author now rates the request lower.
- **A Starlark script as a schematic's.** The host would need a word for each
  operation, which is that library again. If the same operations recur, they can
  become one later.
- **Behavioural sources.** Benches have none
  ([decisions](../internal/decisions/specs.md#the-format-of-benches-and-specs)).
  Three of the downstream edits used one: a gate that opens when two signals
  have passed a level, a clamp, and a current times a window. Their author
  expects that switches and linear controlled sources serve. Nobody has tried,
  and the last would be an approximation.
- **Edits of the stimulus.** `altered(...)` serves them.
- **The derivative by every element at once**, which a simulator with an adjoint
  analysis gives. ngspice has none for a transient.
- **An edited circuit in a spec, a sweep or sign-off.**

## Steps

1. The review of the Python module's functions.
2. The request, the response and the module, tested on this repository's blocks
   without simulating.
3. A query of an edited schematic, end to end, with its planning.
4. Other blocks' circuits.
5. An edited extraction, with added elements.
6. The guide, with its tested examples.
7. The Miller OTA's `sky130_overlap_sensitivity` ported to a look, as proof on a
   real use. The OTA's own target states `pex = "capacitance_only"`, so the look
   is on a variant with the full extraction (rule 8). The internal hook that it
   uses stays, as the low-offset OTA's `plain_pair_dut` changes where its
   fingers count as standing and nothing electrical.
