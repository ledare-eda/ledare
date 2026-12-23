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
from ledare.circuit.edit import add, module_at, serve


def add_trim(circuit, parameters):
    pump = module_at(circuit, "XC")
    add(pump, "ITRIM", current_source=dict(
        p="vdd", n="fb", value=dict(dc=parameters.quantity("current", "A"))
    ))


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

1. **The parameters are worked out before anything simulates**, at each of the
   query's conditions. They may read `condition()`, `p()`, `r()` and the look's
   formulas, so a value can differ by corner or be swept.
2. **The program runs once for each distinct set of values.** It sees the
   circuit and the values. It sees no condition, stimulus or result.
3. **Ledare checks the circuit that comes back** by the rules of
   `circuit.proto`, but for the one that only a testbench holds ideal elements.
   It holds an added device to what its model takes, not to layout rules.
4. **Ledare lists what changed**, by comparing the two circuits, in
   `<name>_plan` and in the look's tables. A program that changed nothing is an
   error.
5. **A parameter that the program didn't use is an error**, so that a misspelled
   optional one can't fall back to its default. The program reports the names
   that it used, as Ledare can't see into a program of any language.
6. **The bench's own instances and measurement types run on the new circuit**,
   cached as any look's.
7. **Every name in the query means the new circuit.** `v(net("DUT/plate"))`
   reads a net that the program added, and so may a type's probe,
   `altered(bench().x, probes = [net("DUT/plate")])`. A name that the program
   removed is refused. `i(source("DUT/VSENSE"))` reads the current of a voltage
   source that it added. To measure another current, add a source of 0 V in
   series.
8. **It is never evidence for a spec.** Only a look takes `circuit`, its tables
   are marked as of an edited circuit, and the edited module has a name of its
   own.

A query without `circuit` beside one with it gives the difference in one set of
tables.

## What crosses to the program

One file in and one out, `--request=<file>` and `--response=<file>`:

```proto
message EditRequest {
  // The block's circuit, its schematic's or the extracted one.
  ledare.Package circuit = 1;
  // Of an extracted block, its schematic's circuit.
  ledare.Package schematic = 2;
  map<string, Value> parameters = 3;
  // Which net is the mirror image of which, by the schematic's symmetry.
  ledare.NetImages images = 4;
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

message ValueList {
  repeated Value values = 1;
}

message EditResponse {
  ledare.Package circuit = 1;
  // The names of the parameters that the program used.
  repeated string used = 2;
}
```

- **The schematic is needed beside an extracted circuit.** A wire's nodes are
  named after its net, `tP.n3`, and a net inside a placed block can have the
  same form, `XX1.n2`. Only the schematic's nets tell the two apart.
- **A map, not a message of each program's own.** The downstream script's edits
  took one string each, and 45 of 67 took it apart by hand. A map keeps types
  and units and needs no schema for an experiment of a day. What it gives up is
  that a wrong name or unit is found when the program runs, before anything
  simulates, and not by the look's check.

## The Python module

Optional: a program may use the protobuf classes alone. It is public API, so
each function here is to be reviewed before it is built. It works on
`circuit.proto`'s messages and hides none of them.

| Function | What it does |
| -- | -- |
| `serve(edit)` | Reads the request, calls `edit(circuit, parameters)`, writes the response with the parameters that were read. |
| `parameters.quantity(name, unit)`, `.number`, `.flag`, `.text`, `.list` | One parameter. A quantity comes in the unit asked for, and another dimension is refused. |
| `module_at(circuit, path)` | The module of the block at a path, `""` or `"XC/XP"`, copied so that a change there reaches that place alone. |
| `net_of(module, node)` | The net that a node is on: `tP` of `tP.n3`, and the node itself in a schematic. |
| `capacitors(module, a, b = None)` | An extracted circuit's wiring capacitors on `a`, or from `a` to `b`, each a net or a set of nets. |
| `resistors(module, nets)` | Its wiring resistors within a net or a set of nets. |
| `farads(wires)`, `ohms(wires)` | What a selection adds up to, for the program to print or check. |
| `scale(wires, factor)` | A selection's values times a factor. 0 takes a capacitor out and shorts a resistor. |
| `image(net)` | The net's mirror image, or the net itself. |
| `transistors(module, gate = None, channel = None, name = None)` | The MOSFETs, or an extracted circuit's fingers, by the net on the gate, by the two nets of the channel either way round, or by the schematic's name. Each has `net("g")`, `node("g")` and `move("g", net)`. |
| `add(module, name, <kind> = ...)` | Adds an element of any kind of `circuit.proto`'s `Device`. |
| `remove(module, items)` | Removes elements that the functions above gave. |
| `replace(circuit, path, other, ports = {}, ties = {})` | Puts another block's circuit in place of an instance. Ports join by name, `ports` maps one to another, `ties` joins one to a net. A port on either side that nothing accounts for is refused. |

What each is grounded in:

- **`net_of`, `capacitors`, a wire's value and the lookup by name exist** in
  `ledare/layout/names.py` and `ledare/circuit/cards.py`, which the current
  DAC's characterization uses to edit extracted circuits. The rest are new.
- **A prototype made eight edits on this repository's blocks**, and each result
  passed `circuit.proto`'s checks. Three repeat edits that Ledare makes today,
  the Miller OTA's removed overlap and the current DAC's removed coupling and
  shorted ground, and gave the same cards. The others follow the downstream
  converter's: a current into a net of a placed block, gates moved onto an
  ideally driven net, before and after layout, gates on one net told apart by
  their nodes, a transistor copied at another width, and a comparator replaced
  by another block's extraction.
- **Edits of an extracted circuit simulated.** About a hundred, of the
  StrongARM's wiring, ran on its own bench through Ledare's internal runner
  ([below](#which-wiring-makes-the-difference)).
- **What it didn't try:** `serve`, the parameters, and `transistors` by a
  schematic's name in an extracted circuit. After layout it moved the gates but
  left out the controlled source and the switch, which the format can't hold
  yet.

Left out until an experiment needs it: a function that copies a device, which
protobuf's `CopyFrom` does; anything that names a finger by its place; and
helpers for waveforms.

Questions for the review:

1. **`module_at` copies.** An edit then never reaches a second instance by
   surprise. Editing every instance at once takes a loop over `circuit.modules`.
2. **`transistors` covers both forms of a circuit** with one small class. The
   alternative is the raw messages, which differ: `mosfet.g` in a schematic, and
   the second of `device.nets` in an extracted circuit.
3. **`parameters.quantity` returns a float** in the unit asked for, as
   `value_in` does for a measurement type.
4. **A selection takes sets of nets.** Every class that the downstream agents
   used was a set, or everything but one.
5. **The module's name and package.** `ledare.circuit.edit` is a placeholder.

## Another block's circuit

An edit may put another block's circuit into this one, as a redesigned pump
inside a comparator that isn't redrawn yet. A variant's `children` swaps a child
only for one of the same code. The program takes the circuit as `data`, which
Bazel builds first:

```starlark
py_binary(
    name = "swap_pump",
    srcs = ["swap_pump.py"],
    data = ["//blocks/charge_pump:charge_pump_tapered_gf180mcuD_extracted_circuit"],
    deps = [
        "@ledare//ledare/circuit/edit",
        "@rules_python//python/runfiles",
    ],
)
```

A schematic's circuit is there today, `<block>_<pdk>_schematic_circuit`, with
the block's visibility. An extraction is private to its package, in an internal
format, and says nothing of LVS.

**A target `<block>_<pdk>_extracted_circuit`** gives the extracted netlist as a
`ledare.Package`, with the block's visibility. It fails for a layout that
doesn't pass LVS, as the spec check after layout does.

- It is one more target for each PDK of a block or variant with a layout: 63 in
  this repository, beside 7,538 under `//blocks`.
- It has one short action, which converts a file and which the spec check after
  layout already does inside another. The target is `manual`, so nothing runs it
  until something names it.
- *Rejected:* a second output of the `_extraction` target. It would need no new
  target, but the output takes that target's visibility, which would publish the
  internal format too.

**The look runs the program in Bazel's target configuration.** Bazel builds a
tool, and its `data`, in a separate configuration by default. Tried on the
inverter, a program run as a tool had the inverter's layout drawn and extracted
a second time. In the target configuration the same program reused what the
block's own checks had built. The author has nothing to set, as `ledare_look`
does it.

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

- **One net at a time misleads.** Taking the wiring off `outp` and not `outn`
  unbalances the comparator, and the figure shows the imbalance: −468 ps for one
  net of a total of −299.
- **The last division answers the question.** 2.51 fF between the two outputs
  makes 136 of the 299 ps, 6 % of the capacitance and 45 % of the effect. The
  outputs to the supplies make 75 ps, and everything else less than 30 each.
- **The parts' sum is a check of itself.** Where it is far from the whole, the
  classes interact, and no single one carries the difference. In the downstream
  pump's ground network two groups made 136 µV apart and 179 µV together.
- **A small change says the same here.** Ten times the effect of 10 % more of
  each class adds up to −302 ps, in nearly the same order. So sensitivity and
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

- **The number of cases is the layout's.** By pairs of nets, mirror images
  together, eight blocks of this repository have 10 to 108 classes of
  capacitance. A case is therefore known by its nets, `outp|outn`, in a column
  of the tables, and not by its number, which a redraw would change.
- **Two cases are references:** none of the wiring changed, and all of it.
- **It is after layout only.** The look's check plans on the schematic, so it
  can't list the classes, and leaves them to `<name>_plan`, as it leaves an
  `extracted_net` to the tables. A look refuses `gradients(...)` in `simulate`
  today for a reason of this kind.
- **It isn't a sample.** No `seeds`, no statistic, and not inside
  `monte_carlo(...)`.

**The author must be able to name a group.** Classes by pairs alone would have
missed the downstream pump's worst case. A third of its rate was lost to 62 fF
among the nodes of its slices: 521 pairs, none above 2.3 fF. Ranked by size,
each of them is noise. So a group of nets counts as one, written by the author:

```python
wiring(bench().rate, together = {"slices": nets_of_the_slices})
```

And where there are more classes than a run should take, the largest are cases
and the rest are one case, so that the parts still make the whole. A large
effect in the rest says that a group is missing. Size alone doesn't choose well:
the StrongARM's largest class, 6.6 fF between its supplies, has no effect.

It needs the same change of planning as `edited(...)`, a circuit for each call,
so it is a step after that one and a proposal of its own.

What stays an edit is a question that isn't of classes, such as devices whose
bodies are tied to the port,
`for t in transistors(m, gate = "t"): t.move("b", "vss")`. That stands in for
grouping a substrate's resistors by the device that each serves, which a mesh
doesn't define and which cost the downstream agents the most.

## What the guide must say

None of this is obvious from Bazel's or Ledare's other documentation, so it is
part of the work, in [looks.md](../looks.md) and in the public page on
calculations and checks of an author's own, `docs/beyond_the_spec.md`, which a
change of its own adds:

- A full example, from question to table, of each of three edits: one wiring
  element removed, an ideal element added, another block swapped in.
- **How a program gets another circuit:** the target to name in `data` for a
  schematic and for an extraction, how to find the file by its runfiles path,
  and that a string parameter can choose among several.
- **That `args` and `env` of the binary don't apply**, as Ledare runs it and not
  `bazel run`. Values come as parameters.
- **Why not a `genrule`:** its `tools` are built in the other configuration, so
  another block's layout is drawn twice. The same holds of a rule of one's own
  with `cfg = "exec"`.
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
- **Ideal elements in an extracted circuit.** `circuit.proto`'s `Cards` holds
  devices, resistors and capacitors. Sources, controlled sources and switches
  would join them. About 30 files read cards, but an edited circuit reaches only
  a look's planning and the compile program, so the others should need nothing.
  That is to be confirmed first.
- **What is kept beside an extracted circuit.** The compiler refuses its
  transistors without Ledare's estimate of their stress, so that estimate has to
  follow the circuit through an edit. The prototype met this first.
- **Names:** a look's paths and a type's probes are held to the schematic today,
  and would be held to the edited circuit too.
- **Python:** the module above.

## Open

- **Monte Carlo and gradients on an edited extracted circuit.** Which schematic
  device each finger is, and where it stands, is kept beside the circuit and not
  in it. An edit can leave the two apart, and a circuit swapped in brings its
  own. Refuse both at first. A schematic has no such problem, as its devices are
  known by their paths.
- **`pin(...)` after layout** reads by the same records, so it needs the same
  answer for a device that the program changed.

## Not proposed

- **A library of named edits**, as the downstream project asked. Most of its 70
  were specific to one circuit, and its author now rates the request lower.
- **A Starlark script as a schematic's.** The host would need a word for each
  operation, which is that library again. If the same operations recur, they can
  become one later.
- **Behavioural sources.** Benches have none
  ([decisions](../internal/decisions/specs.md#the-format-of-benches-and-specs)).
  The downstream edits that used them can be written with switches and linear
  controlled sources, by their author's reading.
- **Edits of the stimulus.** `altered(...)` serves them.
- **The derivative by every element at once**, which a simulator with an adjoint
  analysis gives. ngspice has none for a transient.
- **An edited circuit in a spec, a sweep or sign-off.**

## Steps

1. The review of the Python module's functions.
2. `_extracted_circuit`, with its visibility and its LVS condition.
3. The request, the response and the Python module, tested on this repository's
   blocks without simulating.
4. A query of an edited schematic, end to end.
5. Ideal elements in extracted circuits, and a query of one.
6. The guide, with its tested examples.
7. The Miller OTA's `sky130_overlap_sensitivity` ported to a look, as proof on a
   real use, and its internal hook removed if nothing else needs it.
