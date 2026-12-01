<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: procedural layouts in Starlark

Status: built, steps 1 to 10: what the hosts share, the crate `procedural_host`
(1); the rows' request and pairs' check, `Layout.state`'s check and Stick's rows
step in Rust (2a to 2c); the host, the crate `procedural_layout` and its program
`script_layout`, with the whole of its output's contract (3a to 3c); the build,
`ledare_block(layout = "<block>.stk.star")`, its fixture block and the guide,
docs/procedural_layouts.md (4); the two ports, each a block of its own whose
layout is a script, `voltage_divider_procedural` and `double_tail_procedural`
(5a to 6b); Ledare's tests off `Design`, then `Design` deleted, what the
pictures use of it their package's private builder (7, 8); the scripts'
extensions, `.schi.star` and `.stk.star`, and the rename of "authored routing"
to "procedural layout", with decisions/routing.md and docs/lowering.md (9a, 9b);
and the decisions and guides that the code still contradicted (10). Steps 2 to
4, the ports and Ledare's tests are detailed below as they were before they were
built, each with what its code settled ("As built"), and steps 8 to 10 by what
they built (As built (8) to (10)); [What stays open](#what-stays-open) lists
what this proposal leaves and doesn't design. What a layout draws directly stays
Python's; the user's direction is that passives and composition go into the IR,
through Stick's leaf rows and a hierarchy discussed elsewhere, with a block's
layout as a `.gds` file a possible last resort. The user settled every question
that the proposal left open on 2026-11-19 and 2026-11-20, as
[The user's decisions](#the-users-decisions) records, each with its reason.

## Why

- **A leaf block's layout has two levels over one IR, the second an escape hatch
  for the first.** A stick diagram states a leaf block's rows and routing as
  data, which [stick_blocks.md](stick_blocks.md) moves every block that draws a
  picture onto. A procedural layout builds the layout IR, the rows'
  declarations, the routing graph and the layout's statements, by a program,
  which the lowering then sizes and places: what a diagram can't state, as
  routes that a size chooses between. This proposal is the second level.
  Children placed, passives drawn and shapes drawn directly, which neither
  states, are Python's direct drawing on `Layout` (`layout_py`).
- **The second level is Python today,** "authored routing": `Design` and its
  helpers in `ledare/layout/routing/` (authoring.py alone is 1,052 lines), which
  two blocks' layouts call, the double tail's (`double_tail_authored_layout.py`,
  757 lines) and the voltage divider's (`voltage_divider_authored_layout.py`,
  237 lines). They are the API's examples and the escape hatch where Stick can't
  say what a block needs (stick_blocks.md, Decided, 8). Their Python is block
  code that the framework imports: the layout's action, the sweep, the golden
  tests and the inspection tool run it in their processes, and its purity is a
  lint's word.
- **What they build is data already.** Each calls `lower` once, on the graph
  that its `Design` gives, and applies what it drew; neither reads anything of
  the lowering's result to draw more (their tests do: the double tail's reads
  the rows placed again, the divider's the drawn graph). Stick's expansion
  writes the same IR (`ledare.stick.Expanded`, which holds a
  `ledare.routing.Graph` and the layout's statements), and the framework's build
  actions draw it. A construction needs of Python its loops, conditionals,
  functions and integer arithmetic on the PDK's figures and the placed windows;
  neither file imports numpy, and their classes are records: the double tail's
  `OutputDrains` and `DummyClocks`, of handles, and each file's record of the
  construction with its lowering's result for its tests (`DividerRouting`,
  `AuthoredDoubleTail`).
- **The user's direction:** "eventually eliminate most of the Python in Ledare,
  and only keep it as a block API surface when necessary". A schematic in code
  became a Starlark script that a Rust host evaluates
  ([procedural_schematics.md](procedural_schematics.md)); a layout in code that
  writes the IR is the same kind of program.
- **It is built now, though its two users are examples (the user's reasons of
  2026-11-19).** A most powerful interface to the lowering spares Stick every
  feature that some block may need: Stick is to say about 95 % of blocks, and
  not to grow without bound to say the rest. Some layouts have no chance of
  being said in Stick, as some schematics can only be procedural. And the level
  belongs to an account of the system that its reader needs: Stick and
  procedural layouts are two levels over one IR and one lowering.

## The aim

A block whose layout needs a program writes it as a Starlark file,
`<block>.stk.star`, which a Rust host evaluates in a build action, data in and
data out, with no Python of the block's: the script declares its rows, places
them once, reads the placed rows and the PDK's rules, and states its routing as
the IR, which the framework's drawing step lowers, as it lowers a stick
diagram's. Where the script and a stick diagram say the same thing they use the
same words and write the same IR. `Design` goes.

## Scope

- **The format:** what a script reads, its words, and its errors.
- **The host,** a Rust program that evaluates a script and writes the IR, which
  links the rows' placement.
- **The placement's request derived in Rust,** which today is Python's
  (rows/inputs.py), so that the host places the rows itself; Stick's rows step
  then runs without Python too. And `Layout.state`'s check of a statement
  against the layout in Rust, so that the host refuses at a statement's call
  what the drawing would.
- **The build:** `ledare_block(layout = "<block>.stk.star")` and its action,
  ahead of the drawing step that Stick's chain already has.
- **The two ports,** each a block of its own (stick_blocks.md, Decided, 8).
- **`Design` gone:** Ledare's tests off it, then the authoring Python deleted.
- **The rename** of "authored routing" to "procedural layout", and the decisions
  and guides.

Out of scope: what a layout draws directly, children placed (`Layout.instance`,
`connect`), passives drawn (`Layout.resistors`, `Layout.capacitor`) and shapes
drawn directly (`leave_open`), which stay Python's direct drawing (`layout_py`),
with no Starlark successor planned. The drawing step's Python (`Layout`,
routing/lowered.py, `finish`), which a script's block shares with a diagram's
and which stays Python here. Frames side by side, which neither port places: a
script places one frame until a script needs more. What a view shows of a
script.

## The format

A script is a Starlark file whose top-level statements declare the rows, place
them, and state the routing on them, as a schematic script declares its module.
The voltage divider's, its units on one row of resistors:

```python
# blocks/voltage_divider/voltage_divider.stk.star
"""The voltage divider's procedural layout: its unit resistors in one row of
resistors, `chain`, in the order of the chain, each turned over or not so
that it meets the next at the end they share, where a straight wire joins
them: on m1 on sky130A, its pins at the units' heads; on m2 on gf180mcuD,
each head that the chain leaves left by two landings, as its pictures run
it. It draws a chain of any length."""

if p().top_units < 1 or p().bottom_units < 1:
    fail("the divider needs at least one unit in each leg")

units = ["R%d" % k for k in range(p().top_units + p().bottom_units)]

# Every other unit turned over, the last upright, its ground end at the
# bottom above the tap's rail: an even chain turns the first.
place_rows([resistors("chain", " ".join(units), turned = units[len(units) % 2::2])])

def _end(unit, end, name = None):
    """A node at terminal `end` of `unit` on the row.

    `end` is "a" or "b", and the node is named `name`, or else by the
    unit's terminal, "R0.a".
    """
    return terminal(name or unit + "." + end, source = "chain.%s.%s" % (unit, end))

def _chain_on_m1():
    """The chain on m1, whose limits its current is well within.

    A straight wire where neighbouring units meet, the output's pin the one
    between the legs; the input's pin the first unit's free terminal; the
    ground's a wire from the last unit's end down to the tap's rail.
    """
    ends = {}
    for unit in units:
        for end in ("a", "b"):
            ends[unit + "." + end] = _end(unit, end)
    body = terminal("body", source = "chain.rail")
    export("vin", ends[units[0] + ".a"])
    for i in range(len(units) - 1):
        joint = segment(
            "join%d" % i,
            ends[units[i] + ".b"],
            ends[units[i + 1] + ".a"],
            layer = "m1",
            direction = "right",
        )
        if i + 1 == p().top_units:
            export("out", joint)
    ground = segment("body_return", ends[units[-1] + ".b"], body, layer = "m1", direction = "down")
    export("vss", ground)

def _head(name, width):
    """The head `name`, "R1.a", left by two landings joined on m2.

    A cut of via1 each, their cuts ordered left to right, so that the two
    cuts share the head's current; gives the two landings and the bridge.
    """
    unit, end = name.split(".")
    left = via(
        name + ".left",
        bottom = "m1",
        top = "m2",
        at = _end(unit, end, name + ".left.pin"),
    )
    right = via(
        name + ".right",
        bottom = "m1",
        top = "m2",
        at = _end(unit, end, name + ".right.pin"),
    )
    left_of(left, right, layers = ["via1"], name = name + ".landings")
    bridge = segment(name + ".bridge", left, right, layer = "m2", direction = "right", width = width)
    return left, right, bridge

def _chain_on_m2():
    """The chain on m2, as wide as the parameters state it.

    On gf180mcuD a head's current at 125 C falls short of the limits of an
    m1 run at its least width and of one cut: each head that the chain
    leaves is left by two landings, an m2 wire joins each unit's right
    landing to the next unit's left one, and the ground's pin is the last
    head's m2, which an m1 wire from its left landing joins to the tap's
    rail.
    """
    width = p().wire_width or 0
    export("vin", _end(units[0], "a"))
    heads = {}
    for name in [unit + "." + end for unit in units for end in ("a", "b")][1:]:
        heads[name] = _head(name, width)
    for i in range(len(units) - 1):
        joint = segment(
            "join%d" % i,
            heads[units[i] + ".b"][1],
            heads[units[i + 1] + ".a"][0],
            layer = "m2",
            direction = "right",
            width = width,
        )
        if i + 1 == p().top_units:
            export("out", joint)

    # Each unit's heads' m2 left of the next unit's, on either line.
    for left, right in zip(units, units[1:]):
        for one in (left + ".a", left + ".b"):
            for two in (right + ".a", right + ".b"):
                if one in heads and two in heads:
                    left_of(heads[one][2], heads[two][2], layers = ["m2"], name = one + "." + two)
    landing, other, ground = heads[units[-1] + ".b"]
    down = segment(
        "body_return",
        landing,
        terminal("body", source = "chain.rail"),
        layer = "m1",
        direction = "down",
    )
    left_of(down, other, layers = ["m1"], name = "body_return.side")
    export("vss", ground)

if pdk() == "gf180mcuD":
    _chain_on_m2()
else:
    _chain_on_m1()
```

It reads `p().top_units` and `p().bottom_units`, ints, `p().wire_width`, a
`ledare.Length` read as an int of nm or None, and `pdk()`, the PDK's name. It
writes the rows' declarations of one frame of no name, holding one `Resistors`
(rows/declarations.proto) whose `turned` is the row's `flipped`; and
graph.proto's `Pin`s (each `native_area` OFF), `Via`s with `at`, `Segment`s with
`width`, `SpatialOrder`s left to right with their `layers`, and `Export`s, of a
segment or of a pin, as the lowering takes them
([Export a native terminal as a port without a wire](../../internal/decisions/routing.md#routing-statements)).
The row's sources are the rows' names of its terminals, `chain.R0.a`, and of its
tap's rail, `chain.rail`, which `place_rows` gives
([The rows' value](#the-rows-value)).

Its graph is, byte for byte, the one that the Python's `Design` writes after
step 5a: the same calls in the same order, less the names that no message holds,
the routing's, an export's and a group's. Step 5a puts the Python on a row of
resistors first, as level 2 can't draw `Layout.resistors`
([The ports in detail](#the-ports-in-detail)), which it does since 5a: its pins
stand at the row's sources too. framework_tests'
`voltage_divider_procedural_test` holds the script, as it stands here, to the
Python's graph at both authored variants on each PDK, byte for byte, as each
writes it.

The double tail's harder parts, from a sketch of the whole, 426 lines where the
Python is 757 (696 without its module's docstring), all as Buildifier formats
them and its lint passes: the rows, the ground's joints, which the placed
contacts' x chooses, and an image whose parts a record of handles gives.

```python
dummies = p().dummy_switches != None

rows = place_rows([
    rail("vdd_top", "vdd"),
    row("latch_p", "MD11 M11 M9 | M10 M11 MD11" if dummies else "M11 M9 | M10 M11", sd = "up"),
    row("latch_n", "M7 M5 | M6 M8", sd = "down"),
    rail("vss", "vss"),
    row("input", "M1 M0 | M0 M2", sd = "up"),
    row("precharge", "MD3 ~ M3 | M4 ~ MD4" if dummies else "M3 | M4", sd = "down"),
    rail("vdd_bottom", "vdd"),
])

def _feed(name, terminals, side, direction):
    """`terminals` collected on an m2 track, fed to a via up to m3.

    The collector stands on `side` of their row, and an m2 feed leaves its
    first or last tap, as `direction` says, for the via, where the caller's
    column joins it.
    """
    collector = collect(name + ".collect", terminals, layer = "m2", side = side)
    column = via(name + ".column", bottom = "m2", top = "m3")
    tap = collector.taps[0] if direction == "left" else collector.taps[-1]
    wire = segment(name + ".feed", tap, column, layer = "m2", direction = direction)
    return collector, column, wire

def _supplies():
    """Each supply contact's strap to a pin of its own on its tap row's rail.

    But where straps of the two rows beside the ground's rail meet it at one
    x: there they share one pin, a joint, `ground_center` on the axis and
    others off it as the sizes put them (`joints`, by x). Gives the straps
    and the pins, by row.
    """
    joints = {0: terminal("ground_center", source = "vss.rail")}
    straps = {}
    pins = {}
    for name, net, tap, side in [
        ("precharge", "vdd", "vdd_bottom", "down"),
        ("input", "vss", "vss", "up"),
        ("latch_n", "vss", "vss", "down"),
        ("latch_p", "vdd", "vdd_top", "up"),
    ]:
        straps[name] = []
        pins[name] = []
        for i, contact in enumerate(contacts(name, net)):
            x = contact.rect.cx
            if net == "vss" and x in joints:
                pin = joints[x]
            else:
                pin = terminal("%s.rail%d" % (name, i), source = tap + ".rail")
                if net == "vss":
                    joints[x] = pin
            pins[name].append(pin)
            strap = segment("%s.supply%d" % (name, i), contact, pin, layer = "m1", direction = side)
            straps[name].append(strap)
            if name == "input" and i == 0:
                export(net, strap)
    return straps, pins

def _mirrored(left, right):
    """Each contact of `left` with its image among `right`'s.

    Each is a list of a net's contacts row by row, `right` of the partner
    net's: the outermost with the outermost, so that a collected drain may
    have several contacts.
    """
    return {a: b for one, other in zip(left, right) for a, b in zip(one, reversed(other))}

def _output_drains(left, right):
    """Outer m3 trunks, each feeding both m4 heights on its side.

    A same-net loop of an m3 trunk outside and an m4 turn inside, outn's the
    image of outp's about the PMOS row's outermost drains. Gives the parts
    that the crossing and the orders take, by name.
    """
    nd, ncol, nf = _feed("outp_n", left[0], "down", "left")
    pd, pcol, pf = _feed("outp_p", left[1], "up", "left")
    tap = via("outp_feedback", bottom = "m3", top = "m4")
    lower = segment("outp_lower", ncol, tap, layer = "m3", direction = "up")
    high = via("outp_high", bottom = "m3", top = "m4")
    middle = segment("outp_middle", tap, high, layer = "m3", direction = "up")
    upper = segment("outp_upper", high, pcol, layer = "m3", direction = "up")
    turn_low = junction("turn_low", layer = "m4")
    turn_high = junction("turn_high", layer = "m4")
    outer_low = segment("outer_low", tap, turn_low, layer = "m4", direction = "right")
    outer_high = segment("outer_high", high, turn_high, layer = "m4", direction = "right")
    turn = segment("turn", turn_low, turn_high, layer = "m4", direction = "up")
    outn = image(
        "outn_drains",
        [nd, nf, pd, pf, lower, middle, upper, outer_low, outer_high, turn],
        kind = "mirror_x",
        attach = _mirrored(left, right),
        about = (left[1][0], right[1][-1]),
    )
    return {
        "crossing_ends": (turn_low, outn.counterpart(turn_high)),
        "lower_feed": nf,
        "outer_taps": (tap, outn.counterpart(high)),
        "ports": (lower, outn.counterpart(lower)),
        "turns": (turn, outn.counterpart(turn)),
        "upper_collector": pd,
        "upper_taps": (pd.taps[0], outn.counterpart(pd.taps[0])),
    }
```

The feedback's branches, which the PDK's rules and the placed gates choose
between:

```python
outputs = matched_nets("outp")
[lower_a] = gate("latch_n", outputs.a)
[lower_b] = gate("latch_n", outputs.b)
[upper_a] = gate("latch_p", outputs.a)
[upper_b] = gate("latch_p", outputs.b)
low = access("feedback_low", lower_a, layer = "m2", side = "up")
high = access("feedback_high", upper_a, layer = "m2", side = "down")
low_end = junction("feedback_low_end", layer = "m3")
low_lift = via("feedback_low_lift", bottom = "m2", top = "m3", at = low_end)
high_end = junction("feedback_high_end", layer = "m3")
high_lift = via("feedback_high_lift", bottom = "m2", top = "m3", at = high_end)

# The branches leave the gates between them where the lane between the
# lower and the upper gate holds both, each as long as m2's area asks
# beyond its via, else from the axis side of both: a choice by the sizes.
r = rules()
feed_width = -(-r.width("m2") // (2 * r.grid)) * 2 * r.grid
feed_length = r.snap_up(max(r.grid, -(-r.area("m2") // feed_width) - feed_width))
between_gates = lower_a.rect.cx - upper_a.rect.cx >= 2 * feed_length
low_feed = segment("feedback_low_feed", low_lift, low.landing, layer = "m2", direction = "right")
high_feed = segment(
    "feedback_high_feed",
    high.landing if between_gates else high_lift,
    high_lift if between_gates else high.landing,
    layer = "m2",
    direction = "right",
)
spine = segment("feedback_spine", low_end, high_end, layer = "m3", direction = "up")
gate_n = image(
    "outn_gates",
    [low, high, low_feed, high_feed, spine],
    kind = "mirror_x",
    attach = {lower_a: lower_b, upper_a: upper_b},
    about = (lower_a, lower_b),
)
```

Each vdd rail's via, where the rail has room beside the outer strap or on an
`m1` extension beyond it:

```python
def _supply(straps, rails):
    """Each vdd rail's via, and the m3 trunk between them, vdd's pin.

    The via lands beside the outer strap of the row next to its rail, where
    the rail reaches far enough beyond that strap for the via's m1 pad a
    space from the strap, else beyond the rail on an m1 extension: a choice
    by the sizes. The image of each side's parts, the trunk's among them, is
    the other's.
    """
    half_wire = -(-r.width("m1") // (2 * r.grid)) * r.grid
    cut = r.cut_between("m1", "m2")
    pad_width = cut.size_nm + 2 * r.enclosure("m1", cut.name).sides
    if pad_width < r.width("m1"):
        pad_width += 2 * r.grid * -(-(r.width("m1") - pad_width) // (2 * r.grid))
    ends = []
    mates = {}
    parts = []
    for name in ("vdd_bottom", "vdd_top"):
        adjacent = "precharge" if name == "vdd_bottom" else "latch_p"
        outer = straps[adjacent][-1]
        required = outer.start.rect.cx + half_wire + r.drawn_space("m1") + pad_width
        separate = required <= rows.pins[name + ".rail"].rect.x1
        if separate:
            pin = terminal(name + ".contact", source = name + ".rail")
            mates[pin] = terminal(name + ".contact.mate", source = name + ".rail")
        else:
            # A narrow rail has no lane beyond its outer diffusion strap:
            # m1 from that joint, lifted outside the native rail.
            pin = rails[adjacent][-1]
            mates[pin] = rails[adjacent][0]
        landing = via(name + ".landing", bottom = "m1", top = "m2", at = pin if separate else None)
        left_of(outer, landing, name = name + ".rail_landing")
        if not separate:
            parts.append(segment(name + ".rail_extension", pin, landing, layer = "m1", direction = "right"))
        end = via(name + ".column", bottom = "m2", top = "m3")
        parts.extend([landing, end, segment(name + ".feed", landing, end, layer = "m2", direction = "right")])
        ends.append(end)
    trunk = segment("vdd", ends[0], ends[1], layer = "m3", direction = "up")
    export("vdd", trunk)
    image(
        "paired_supply",
        parts + [trunk],
        kind = "mirror_x",
        attach = mates,
        about = (inp_gate, inn_gate),
    )
    return trunk
```

And the dummy switches' clocks, whose record is a dict, and orders that run from
the top down:

```python
def _dummy_clocks(hub, clkb_landings):
    """The dummy switches' clocks.

    clk from `hub`, its via on the axis, out on m4 to an m3 riser up to each
    of MD11's gates; clkb from each M11 gate's landing (`clkb_landings`)
    down m3 to an m2 jog under the latch's gates, and from it down m3 to
    MD3's or MD4's gate. Gives their parts, left side first, by name.
    """
    md11 = gate("latch_p", "clk")
    md3 = gate("precharge", "clkb")
    clk = []
    for i, contact in enumerate(md11):
        landing = access("clk_access%d" % i, contact, layer = "m3", side = "down").landing
        foot = via("clk_foot%d" % i, bottom = "m3", top = "m4")
        riser = segment("clk_rise%d" % i, landing, foot, layer = "m3", direction = "down")
        ends = (foot, hub) if i == 0 else (hub, foot)
        arm = segment("clk_arm%d" % i, ends[0], ends[1], layer = "m4", direction = "right")
        clk.append((landing, riser, arm))
    falls = []
    for i, (landing, contact) in enumerate(zip(clkb_landings, md3)):
        drop = via("clkb_drop%d" % i, bottom = "m2", top = "m3")
        segment("clkb_down%d" % i, landing, drop, layer = "m3", direction = "down")
        turn = via("clkb_turn%d" % i, bottom = "m2", top = "m3")
        ends = (drop, turn) if i == 0 else (turn, drop)
        jog = segment("clkb_jog%d" % i, ends[0], ends[1], layer = "m2", direction = "right")
        dummy = access("clkb_dummy%d" % i, contact, layer = "m3", side = "up").landing
        fall = segment("clkb_fall%d" % i, turn, dummy, layer = "m3", direction = "down")
        falls.append((drop, turn, jog, fall, dummy))
    return {
        "clk_arms": [c[2] for c in clk],
        "clk_landings": [c[0] for c in clk],
        "clk_risers": [c[1] for c in clk],
        "clkb_drops": [c[0] for c in falls],
        "clkb_falls": [c[3] for c in falls],
        "clkb_jogs": [c[2] for c in falls],
        "clkb_landings": [c[4] for c in falls],
        "clkb_turns": [c[1] for c in falls],
    }

...

above(bound("vss"), integration.spine, tail1.spine, input_wire, name = "input_tail")
above(high_feed, low_feed, sw_feed, name = "feedback_tracks")
if between_gates:
    left_of(upper_a, low_end, lower_a, name = "feedback_spine_lane")
else:
    # Larger pitches or more fingers can close the channel between the
    # gates: both m2 branches then approach from the axis side of theirs.
    left_of(low_end, lower_a, name = "feedback_spine_low")
    left_of(high_end, upper_a, name = "feedback_spine_high")
```

Each value that the sketches read is one that the host gives
([What a script reads](#what-a-script-reads)): `p().dummy_switches`, a message
field that isn't required, read as None where it is unset; a contact's
`rect.cx`, from placed.proto's `Rows.pins`; `rows.pins["vdd_top.rail"]`, a tap
row's rail, which the rows' placement names `<row>.rail`; and of `rules()` the
grid, `width`, `area`, `snap_up`, `drawn_space`, `enclosure(...).sides` and
`cut_between(...)`'s `size_nm` and `name`, each a method of the rows' Rust
`tech::Tech` (ledare/layout/tech.rs), which Python's `Tech` already calls. Each
IR item that they write is graph.proto's, as `Design` writes it today:
`Correspondence`s with their `pairs` and `about`, `NativeAccess`es with their
`envelope`, `Junction`s and `Via`s with `at`. The sketch's orders that run from
the bottom up in the Python (`"bottom_to_top"`) run from the top down here
(`above`, its items reversed), which step 6a makes of the Python first
([The ports in detail](#the-ports-in-detail)). The double tail's procedural
layout, `blocks/double_tail/double_tail.stk.star`, the block
`double_tail_procedural`'s since step 6b, has these excerpts as they stand here,
and the rest of the construction between them, which its parity test held to the
Python's graph, byte for byte, at the block's sizes on each PDK with the dummy
switches and without, at each of its size variants whose rows place, and at the
five size variants of its variants check, which take the other side of each
choice by the sizes ([As built (6b)](#as-built-6b)), until step 8 deleted the
Python.

### What a script reads

- **`p()`,** the block's parameters, read as a schematic script reads them
  ([procedural_schematics.md](procedural_schematics.md), "The reading of `p()`,
  `value_in` and `child`"), by the same code ([Step 1](#steps)); and
  **`value_in`**, alike.
- **`pdk()`,** the PDK's name, as a stick diagram's `pdk()`.
- **`rules()`,** the PDK's rules as Ledare draws by them: a value whose `grid`
  is the grid in nm, and whose methods are `width(layer)`, `area(layer)` in nm²,
  `space(layer, other = None)`, `drawn_space(layer, other = None)`,
  `enclosure(layer, other)`, a struct of `sides` and `ends`,
  `cut_between(below, above)`, the descriptor's `Cut` read as `p()` reads a
  message, and `snap_up(nm)` and `snap_down(nm)`: the Rust `Tech`'s methods of
  those names, `drawn_space` with the rows' figures that the statements before
  `place_rows` keep at the least, as Python's `Tech.least_rows` holds them. A
  layer that the PDK lacks fails at the call in `Tech`'s words. Its other
  figures, the relaxed ones, a wide metal's space, a cut's stack, the current
  limits, aren't given until a script needs one.
- **`matched_nets(net)`,** the schematic's pair of `net` and its image, as
  routing/assistance.py's `MatchedNets` finds and checks it: a struct of `a`,
  `b`, `capacitance` and `resistance`, nets as strings. It fails at the call in
  `MatchedNets`' words (a circuit with instances, a mirrored intent, no declared
  symmetry, a net without a distinct image, no parasitic symmetry over the
  pair), from `circuit::symmetry`'s `pairs` and `mirror` in Rust, which the
  procedural schematics' finish brought, and `electrical.covers`, which step 3
  adds to `circuit::electrical`, held to the Python by the circuit's parity
  test.
- **The placed rows,** the value that `place_rows` gives
  ([The rows' value](#the-rows-value)), and the attributes of the handles that
  the words give ([Names, handles and records](#names-handles-and-records)).
- Nothing else: no file, clock or environment, no circuit beyond `matched_nets`
  (a reading of the module, `circuit()`, isn't given until a script needs one),
  and no result of the lowering, which runs in an action of its own after the
  script (the user's decision 3).

What the host gives is written with its brackets, as a schematic script's words
are; a bare name is the script's.

### The rows and their placement

Before the rows are placed, a script declares them with Stick's words, each
giving a value that states nothing until `place_rows` takes it, as a schematic
script's port words give values that `ports` takes:

- `row(name, pattern, sd =, dummies = 0, butted = False)`, a row of transistors,
  Stick's `row` and Python's `row(pattern, name=, sd=, ...)`;
- `rail(name, net, contact_rows = 1, width = None, ring = None)`, a row of taps,
  Stick's `rail` (Python's `tap`, its `width` Python's `rail_width`), its `ring`
  the top rail's name on the bottom rail's word;
- `resistors(name, pattern, turned = [])` and
  `capacitors(name, pattern, contacts =)`, Stick's passive rows (Python's
  `flipped` is Stick's `turned`). A capacitor row takes no `turned`, which the
  host refuses whatever it holds, None too, saying why: a capacitor's terminals
  stand side by side, so turning it over would swap neither, and `contacts` is
  the orientation that a row supports (decisions/routing.md, "A row of a
  capacitor is drawn as `Layout.capacitor` draws one, ..."). Stick's
  `capacitors` refuses it so too, where its expansion had dropped it before the
  placement, a gap of Stick's that this proposal found;
- `least_gap(a, b, nm)` and `exact_gap(a, b, nm)`, Stick's gap statements
  between two neighbouring rows by their names, `nm` None for none in a variant.

A row's name comes first, as a schematic script names a part first, where Stick
labels it (`pair := row(...)`): Starlark can't see the name of the variable that
holds a value. Then:

- **`place_rows(rows, gaps = [])`,** once: the rows from the top down and the
  gaps between neighbours that a gap word states, the others `auto`, as Stick's
  expansion writes a frame's (decisions/routing.md, "Stick's expansion writes a
  variant's rows' declarations as Python's API writes them, ..."). The host
  makes each declaration by the rows' crate's own parsers and checks, as Stick's
  expansion does, with its source, the script's file and the line of its word's
  call (`double_tail.stk.star:12`), places the rows by `rows::messages::place`
  on the request that it derives ([The placement](#the-placement)), checks their
  pairs against the schematic's, and gives the placed rows.

A row's source is its declaration's: `Transistors` and `Taps` carry one today
(rows/declarations.proto), which the rows' problems and the pairs' check put
before a row's words (`located`), but `Resistors` and `Capacitors` don't, and
the pairs' check renders a passive row by its declaration alone. Step 2a gives
them a source too, `optional string source`, which Python's `resistors` and
`capacitors` take from the stack as `row` and `tap` do and Stick's expansion
writes from the diagram's line, and the rows' refusals of a passive row, its
declaration's (`check_resistors`, `check_capacitors`), the placement's and the
pairs' check's, put it before the row's words. So a passive row's refusal stands
at its word's line in a script, as a transistor row's does, which a fixture of
the host's holds (a row of resistors of two sizes).

**The rows are placed once.** It is `Layout.place_rows`' rule already
(`_check_unplaced`: "place_rows and place_frames draw one set of rows per
cell"): the IR's rows are one placement, which the lowering may place again
wider at the gaps that it finds, and what a script read of a first placement
would be stale after a second. So:

| What fails | Where | Its words |
| -- | -- | -- |
| `place_rows` called again | the call | `` `place_rows` is called once, and was at line 11 `` |
| No `place_rows` | the end of the text | `` the script places no rows: `place_rows([...])` is called once `` |
| A word that reads the placed rows before it | the call | `` `contacts` reads the placed rows: call `place_rows` first `` |
| A row's word, or a statement that the rows draw by, after it | the call | `` `least_spaces` of `poly` keeps the rows' figures at the least, but the rows were placed at line 11: state it before `place_rows` `` |
| A row's or a gap's value that no `place_rows` took | its word, after the run | `` the row `latch_p` is in no `place_rows([...])`: a row's word states nothing until `place_rows` takes it `` |
| A gap between rows that aren't neighbours | the gap's word | `` `least_gap` names `vss` and `precharge`, which aren't neighbours in `place_rows`' list `` |
| A gap of a row that the list lacks, or one stated twice | the gap's word | `` `exact_gap` names `tails`, which is no row of `place_rows`' list ``; `` the gap between `pair` and `tail` is stated twice, first at line 12 `` |
| A gap below 0 nm | the gap's word | `` `nm` is -5: a gap is a whole number of nm from 0, or None for none `` |
| A row's name that is no stick diagram's label, or stated twice | the row's word | `` `name` is "pair.a": a row's name is a name as Python reads one, as a stick diagram's label is: ... ``; `` the row `pair` is declared twice, first at line 3 `` |
| A gap or a rail that would move the rows past 2^53 nm | the call | `a row would stand ... nm from the origin, beyond the 9007199254740992 nm that the placement moves a row or a frame: ...` |
| A ring whose top is no rail above its bottom in the list, or that the rows' crate refuses | the bottom rail's word | `` the ring's top, `ring_top`, is no rail above `ring_bottom` in `place_rows`' list ``; the crate's words after `ring(...)`'s code |
| A list of rows that is none, holds what no row's word gave, holds a row twice or holds none | the call | `` `rows` holds the row `pair` twice `` |
| The rows' own problems, as the rows' crate finds them | the call, each problem after its row's line | the rows' words, as Python's `DeclarationError` renders them today, which step 2 writes in Rust |
| The rows' pairs against the schematic's | the call, after the row's line | rows/inputs.py's `check_pairs`' words, which step 2 writes in Rust |

The statements that the rows draw by, `least_spaces` of `"poly"` or `"diff"`,
come before `place_rows`, as Stick's `stick_declarations` writes them beside the
rows' declarations (stick_expansion's `rows_statements`), after the parameters'
own, their single cuts among them, which the host states first
([The placement](#the-placement)); a script states no single cuts
([Statements](#statements)).

#### The rows' value

`place_rows` gives the placed rows, whose one attribute, `pins`, is a dict of
every pin of the placed rows (placed.proto's `Rows.pins`) by its name, a
contact's (`input.fn.sd.2`), a tap row's rail (`vdd_top.rail`), a passive
terminal (`chain.R0.a`): each a struct of `name`, `net`, `layer` and `rect`, and
`rect` one of `x0`, `y0`, `x1`, `y1`, `cx` and `cy` in nm, `cx` and `cy` its
centre rounded down, as Python's `Rect.cx`. The rows' envelopes, objects and
frames aren't given until a script needs one.

### The routing

After the rows are placed, each word makes the things that `Design`'s method of
the same use made, and writes them into the graph in the order of its calls
(graph.proto: "its nodes, then its segments, are the graph's order"):

| Word | By position | By keyword | Gives |
| -- | -- | -- | -- |
| `terminal` | the node's name | `source`, `native_area = False` (`True`, or `"auto"`) | a terminal |
| `contacts` | a row's name, a net |  | the row's source and drain contacts of the net, left to right, each a terminal named by its source; a passive row's terminals on the net |
| `gate` | a row's name, a net |  | the row's gate straps of the net, left to right, each a terminal |
| `bound` | a row's name |  | the row's bound, the object `row.<name>`, which orders name |
| `junction` | the node's name | `layer`, `reaching = False` | a junction |
| `boundary` | the node's name | `layer`, `side` | a boundary |
| `via` | the node's name | `bottom`, `top`, `at = None`, `cuts = None` | a via |
| `land` | the node's name, a collector | `top`, `cuts = None` | a via on the collector's track |
| `segment` | the segment's name, its start, its end | `layer`, `direction`, `width = 0`, `continues = False` | a segment |
| `access` | the access's name, a terminal | `layer`, `side`, `cuts = None` | an access: `landing`, its via, and `escape`, its segment |
| `collect` | the collector's name, a list of terminals | `layer`, `side`, `spine = None`, `spine_layer = None`, `cuts = None` | a collector: `taps`, `spine`, `accesses` and `buses` |
| `image` | the image's name, a list of things | `kind`, `attach`, `about`, `free = []` | an image, whose `counterpart(thing)` is a thing's |
| `export` | a port's net, a segment or a terminal | `run = False` | None |
| `left_of`, `above` | two things or more | `layers = []`, `name = None` | None |

- **`contacts` and `gate` are Stick's words:** they name the same contacts and
  write the same pins as Stick's expansion, each named by its source, a
  transistor's contact `AUTO` and a passive terminal `OFF` (stick_expansion's
  `contact_pin`); a contact is one terminal however many calls name it. A part
  of a set, `inner` and `outer`, and halves, `left(row)`, aren't given until a
  script needs them: a list's slice does it.
- **`terminal` is `Design.pin`,** a node at a placed source, whose native area
  is off unless it says, as Stick names a rail's pins (`rail_pin`). Its source
  is one of `rows.pins`, and a source that the rows lack fails, naming the
  nearest.
- **`segment` is `Design.wire`:** one straight segment between two points, the
  IR's own. Stick's `wire` is a run on a track with its joins, which its
  expansion makes into segments, a different thing, so a script doesn't use its
  word (the user's decision 15).
- **`access` and `collect`** are `Design.access` and `Design.collect`, named and
  checked as they are: an access's via rises from its terminal's own layer, as
  placed, where `Design.access` took `bottom = "m1"`, which every caller left; a
  collector's contacts escape from theirs.
- **`image` is `Design.transform`:** the image of the things in its list under
  `kind`, `"mirror_x"`, `"mirror_y"` or `"half_turn"`, Stick's three words for
  symmetry, each of their terminals attached to its image (`attach`, a dict),
  about the centre of two terminals (`about`), free on the axes in `free`. Stick
  writes every point and states which are images; a script makes one side from
  the other, which is what a program is for. Both write a `Correspondence`. A
  list stands for `Design.group`, whose name no message held.
- **`left_of` and `above` are Stick's,** of two things or more: one
  `SpatialOrder` of them all, left to right, or from the top down, as Stick's
  expansion writes `above` (`TOP_TO_BOTTOM`). Stick has no `below` nor
  `right_of` ("exchange the names"), so `Design`'s `"bottom_to_top"` order is
  `above` of its items reversed, which the lowering reads alike: its `edges`
  reverse a top-to-bottom order's items into the same pairs in the same order
  (routing/lowering/values/routing_ir.rs). An order is named `name`, or else by
  its text, the word and its items' names, as Stick names one. Its things are
  nodes, segments and bounds.
- **`export`** is `Design.export`, without the name that no message held.

What `Design` and its helpers had that no word has: `path` and its `Leg`s, and
`half_turn`, conveniences that a function of the script's writes; `group`, a
list; `obstacle(name)`, of which `bound` gives the rows' bounds, and other
objects when a script needs them; `Bundle`'s `first`, `last`, `middle` and
`only`, a list's `[0]`, `[-1]` and `[len(ts) // 2]` and the assignment
`[t] = gate(...)`, which Starlark refuses where the list doesn't hold one,
though `middle` refused an even count, which `[len(ts) // 2]` doesn't, so a
script that needs the guard writes it, `fail` where `len(ts) % 2 == 0`; and
`MatchedNets.terminals`, which is `matched_nets` and a `gate` of each net. And
`finish`, `Routing.graph`, `Routing.python`, `lower`, `objects_of` and
`Layout.apply`, which the host and the drawing step do.

### Names, handles and records

**A thing is a handle; its name is a string.** Each word that makes a thing
gives a handle, a value of the host's type (`terminal`, `junction`, `via`,
`boundary`, `segment`, `access`, `collector`, `bound`, `image`), whose
attributes are its parts and what the IR holds of it: a terminal's `name`,
`source`, `net`, `layer` and `rect`; a segment's `name`, `layer`, `start`, `end`
and `direction`; an access's `landing` and `escape`; a collector's `taps`,
`spine`, `accesses` and `buses`. A word takes handles where `Design` took its
objects, so a misspelt variable fails at its use as a name that nothing binds, a
composite's parts are its attributes rather than names built from its own, and a
word checks the kind that it takes (a segment's ends are points). A handle
compares and hashes by its thing, so it keys a dict, as `attach` and
`_supplies`' `joints` do.

Each thing that the graph names takes its name first, as `Design`'s methods did
and as a schematic script names a part: the IR is keyed by names, which a
statement (a single cut's `at`) and a test (the double tail's branches, by its
segments' names) read. A composite names its parts after its own, as `Design`
did: an access's `<name>.via` and `<name>.escape`; a collector's
`<name>.via<i>`, `.escape<i>`, `.access<i>`, `.bus<i>` and `.spine`; an image's
`<image>.<thing>`. Those are counts, which Stick's naming refuses
(decisions/routing.md, "The expansion names what it makes of the graph and the
statements from the diagram's labels, never from a count, ..."): a diagram's
things are written, and a collector's contacts aren't, as their number follows
from the sizes. A name stated twice fails at the second call, naming the first's
line, and one that begins with `$`, the lowering's own, is refused, as `Design`
refuses both.

**A record is a dict.** The dialect has no `struct`, as a schematic script's
hasn't (decisions/schematics.md, "A schematic in code is a script, ..."), and
needs none: the double tail's two records, `OutputDrains` and `DummyClocks`, are
dicts of handles by name, `drains["turns"][0]`, whose missing key fails at its
place in the crate's words, as a misspelt attribute would; a function that gives
a few things gives a tuple.

**The graph's order is the calls'.** The lowering breaks its ties in the graph's
order (decisions/routing.md, "The metric solve breaks its ties in the graph's
order"), so the order is part of what a script states: each thing is written at
the call that makes it; a composite's parts as `Design` made them (a collector's
vias in its contacts' order, its spine's among them, then its escapes, then its
buses); and an image's copies in the order in which its things hold their parts,
each once, as `Design`'s `contents` traverses a group today (a segment, then its
ends; a via, then its `at`; an access, then its envelope and its own; a
collector, then its contacts, then its accesses), which step 3 ports with a test
on the double tail's images.

### Statements

A script states the layout's other statements with Stick's words, which write
what Stick's expansion writes, the graph's spacings, widths and same metals
named by their text and the layout's statements beside them (stick_expansion's
`written` and `stated`): `spacing`, `width`, `same_metal`, `least_spaces`,
`clear`, `shield`, `allow_unrelated_conductors`, `abut`, `pins_at` and
`cut_choices`, each Stick's signature with a row named by its name. `require` is
`fail`.

**Every choice of the lowering's can be stated exactly.** The lowering's input
is a contract in which every discrete choice can be stated
(decisions/routing.md, "The lowering's input, the IR and the statements, and its
definition of optimality are a stable contract with the blocks, ..."): a via's
room for its cuts and its axis, an order, a pad's side and a gap. A script
states each, with Stick's words where Stick has them:

- **A via's room for two cuts,** `cuts = "two_x"` or `"two_y"`, Stick's keyword,
  on the words that make vias: `via`, `land`, `access` (its via) and `collect`
  (each of its vias). The host writes a `two_cuts` statement for each axis, at
  its vias in the order of their calls, as Stick's expansion writes one for each
  axis in the order of its joins. An image's copy of a via takes the via's
  `cuts`, as a via and its mirror image say the same of their cuts in a diagram
  (stick_format.md, "Symmetry").
- **An order that the graph leaves open,**
  `order(first, second, relation, layers = [])`, Python's statement, which isn't
  a graph's order: the value of a choice that the lowering reports as it took
  it, which routing/pins.py's `pinning` states. A graph's own orders are
  `left_of` and `above`. Stick has no word for it.
- **A pad's side,** `side(via, other, relation, layer =, shape = None)`,
  Python's statement: a via's pads on a layer beside a node's, a segment's, a
  bound's or "existing geometry"'s shapes. Stick has no word for it.
- **A gap,** `exact_gap`, among the rows' words.

A via's room for one cut is a single-cut exception, which the block's sign-off
lists with its reason: a script's block states its single cuts in its
parameters, which the host states, found by their type, as a layout generator
states a Python layout's (the user's decision 9). So `single_cuts(nets)` and
`cuts = "one"` have no word, and the first ports keep their variants' exceptions
as they are. Two cuts' orientation and a pad's side aren't exceptions, need no
reason, and are the script's to state.

**Each statement is checked at its call as `Layout.state` checks it.** A
statement's arguments alone are checked by `statements::checked`, which passes
`spacing(["typo"], ["vss"], times = 2)`; what `Layout.state` refuses beyond them
is checked against the layout and the other statements, by `_state_problem`
(ledare/layout/layout.py) and its helpers, Python's today:

- against the circuit: a net or a device that it lacks, a shield by what is no
  supply or ground port, a statement of the same metal over what is no matched
  group that asks for it (`block_same_metal_problem`), matched devices' least
  enclosures named in part of a group, or on a PDK that holds no figure for
  them, unrelated conductors allowed over what is no group;
- against the rows: a rows' statement, `least_spaces` of `"poly"` or `"diff"`,
  or matched devices' least enclosures, after the rows; a technique that states
  something of routing on the rows, as `spacing`, before them ("state techniques
  after place_rows"); `clear` of rows that it can't hold; gaps held alike that
  aren't the rows';
- against the other statements: a net shielded twice, a spacing from a shield's
  net, a width that another sizes otherwise (`block_width_problem`), a net's
  single cuts stated twice or both whole and by its vias, a via's two cuts
  stated twice, a second cuts' mode, a side stated twice, and a relaxation over
  lines that another covers;
- against all of them: a net's single cuts or relaxation whose image under the
  schematic's symmetry isn't stated alike (`_single_images_problem`,
  `_relaxation_images_problem`), which a script may state after it.

Step 2b moves that check into the statements' Rust, one implementation, which
`Layout.state` and `Snapshot.state` then call through `ledare.layout._core`,
some of whose helpers it calls already (`block_width_problem`,
`spaced_from_shield`, `block_same_metal_problem`). The host calls it at each
statement's word, with the layout as it stands there: the circuit, the rules,
the rows placed or not, nothing drawn before them, the statements before it, the
parameters' first, and no lowering; and the checks against all of them after the
run, at the word of the statement that they refuse. So a statement that
`Layout.state` would refuse fails at its place, in `Layout.state`'s words, and
the drawing step, which states the same statements on the same layout, refuses
none of them. The parameters' statements, which the host states before the
script runs, are checked so too, and refused at no place of the script's, naming
their field. The host's fixtures hold a statement that passes alone and fails
against the circuit, the rows or another statement, each at its place.

### Formatting and lint

Buildifier formats every `.star` file in `//:format` and checks it in
`//:format.check` with `-warnings=all` (tools/format/BUILD.bazel), as it does a
schematic script. A layout script has functions, which none of the five
schematic scripts has, and the lint asks a public function's docstring for a
summary line, `Args:` and `Returns:`, as Ledare's `.bzl` files write them, and a
private one's for its summary line alone. So a script's functions are private,
`_feed`, as a Python module's helpers are, and each docstring opens with a
summary line; the two sketches above pass `//:format.check` as written, which
was tried on them at the pinned Buildifier.

## The host

A program of a crate in `ledare/layout/procedural/`, `procedural_layout`,
protobuf in and out, as the schematic's host and Stick's programs are:

- **In:** the script; the block's built parameters, in binary and as text, whose
  header names the message, with the descriptor set of its protos,
  `name_parameters_descriptors`, as Stick's programs read a variant's; the
  circuit from the block's schematic, a binary `ledare.Package`; the PDK's
  descriptor, binary.
- **Out:** what Stick's first three steps write, so that the drawing step reads
  a script's as it reads a diagram's: the rows' declarations
  (`ledare.rows.Declarations`); the statements that the rows draw by
  (`ledare.Statements`), the parameters' first; the placed rows
  (`ledare.rows.Rows`, as `rows_of` writes them); and the `Expanded`
  (`ledare.stick.Expanded`): the graph, each name's provenance, the layout's
  statements, the abutting edges and the pins' places, its frames' index and
  `freed` empty, in binary and as text. Or the script's errors at their places,
  and a failed action.
- **Its own checks:** each word's, at its call, and after the run, the placement
  once, every row's and gap's value taken, and every terminal met by something
  of the graph, which the lowering refuses too, but at no place of the script's.

It shares with the schematic's host what both are: the dialect, the bounds and
the run, the places and the diagnostics, and `p()` and `value_in`, their reading
and values, with the call and the refusals of an argument that their words read
their calls by, which step 1 moved into a crate of their own ([Steps](#steps),
1). The evaluator's `extra` is the run's `Host`, every host's, which holds the
host's own state, its inputs and its recorder, behind `AnyLifetime`, and gives
it to the host's words by its type (`Host::state`): `p()` and `value_in` are
`#[starlark_module]` functions, which can't be generic over a host's state. A
place's conversion to a message is each host's, as the schematic's
`Declarations` and the layout's `Expanded` hold places in messages of their own.
It shares with Stick the IR, the rows' crate and the `Expanded`'s message and
its text's writer, never the front end's or the expansion's code: it links
neither the front end, with Ruff's parser, nor the expansion
(decisions/routing.md, "Stick's expansion depends on its front end, never the
reverse, ..."). The expansion's package lets the host's see its message and the
writer, which step 3a moves out of the expansion's crate into one of its own
there.

| Crate | Depends on | Is |
| -- | -- | -- |
| `procedural_host` (`ledare/procedural/`) | `starlark`, `allocative`, `buffa-descriptor`, `file_format`, `quantity_rust`, `quantity_rust_proto` | the dialect, the run, the bounds, places, diagnostics, `p()`, `value_in`, and the call and the refusals of an argument that their words share |
| `procedural_schematic` | `procedural_host`, the circuit's protos | the schematic's host, as today |
| `procedural_layout` (`ledare/layout/procedural/`) | `procedural_host`, `rows_rust`, `rows_inputs_rust`, `stated_parameters`, `tech_rust`, `statements_rust`, `circuit_rust`, `expanded_text`, the rows', graph's, statements' and `Expanded`'s protos | the layout's host |

**Provenance.** Each name that the graph holds has its place in the `Expanded`,
as a diagram's has (`Origin`): the byte range of the call of the word that made
it, which `place` reads from the evaluator's call stack as the schematic's host
does, and what it is in the script's words, "the via `fn_input.collect.via2`, at
contact 2 of the collector `fn_input.collect`". `Origin` gains `callers`, the
ranges of the script's own functions' calls that made that call, the innermost
first, which Stick's expansion leaves empty: the double tail's `_feed` makes
five collectors by one line. The drawing step's `located` renders them after the
place, `called here`, as the host renders its own errors.

## The placement

The rows' placement is Rust, but what its request holds beside the declarations
is derived in Python today, by `Layout` and rows/inputs.py, from the layout's
statements and the schematic's intents. The host can't call Python, so step 2
moves the derivation to Rust, one implementation, which Python's `place_rows`
then calls through the rows' extension, as it calls the placement
(done/lowering_in_rust.md, Decided, 3: "any other has one implementation, in
Rust, which Python's other callers call through PyO3").

| `PlaceRequest` | Derived today | Derived after step 2 |
| -- | -- | -- |
| `rules` | `Tech.pdk.descriptor` (rows/native.py, `request`) | the PDK's descriptor |
| `least_rows` | `Tech.least_rows`, with `inputs.least_rows`: the layout's `least_spaces` of `"poly"` or `"diff"` | `rows_inputs::least_rows`, of the statements before the rows |
| `declarations` | `_REQUESTS.request` of Python's rows, already Rust | the script's, by the rows' crate's constructors |
| `circuit` | `Layout.schematic.module` | the circuit's top module |
| `matched` | `inputs.matched`: `circuit.intents.enclosed_as_matched`, the matched groups' members and the devices that carry a resistance-critical net's current, less `inputs.declined_cuts`, the `no_matched_enclosures` statements' devices, every matched device where one names none | `rows_inputs::matched`, on `circuit::intents`, which gains `matched_members`, `resistance_critical`, `enclosed_as_matched` and `asking` beside its `carrying` |
| `current` | `inputs.current`: `circuit.intents.asking(module, CURRENT_DIRECTION)` | `rows_inputs::current`, on `circuit::intents::asking` |
| `single` | `inputs.single`: `statements.single_nets`, already Rust | the same |
| `rail_widths` | `place_rows`' legacy mapping by tap row | none: a script states a rail's height on its rail, `width`, as a diagram does; the mapping stays Python's legacy |
| `again` | the gaps that a lowering found, placing again | none: the host places once, and the drawing step places again |

And around the request:

- **The statements before the rows:** the parameters' single cuts and matched
  devices' least enclosures, which `LayoutGenerator.draw` states before a Python
  layout draws (`parameters_single_cuts`, `parameters_no_matched_enclosures`),
  found by their messages' types, `ledare.SingleCuts` and
  `ledare.NoMatchedEnclosures`, a message with two such fields refused, as
  `_stated_field` refuses it; then the script's statements that the rows draw
  by. The host reads the parameters' fields by `file_format::fields`, which
  reads a message's fields by their descriptor.
- **The pairs' check after the rows,** rows/inputs.py's `check_pairs`, with
  `_turned` and `_undeclared_symmetry`, about 250 lines, on
  `circuit::symmetry`'s `pairs`, `mirrored`, `partial` and `complete`, which the
  procedural schematics' step 7c ported, and the rows' crate's `images`.
- **The rows' problems in words,** `DeclarationError.invalid_native`'s rendering
  of a `Problems` with its rows, in Rust, so that the host's error says what
  Python's says.

Python keeps what its other callers call, as thin wrappers of the Rust through
the rows' extension, so that no logic is in both languages (layout_library.md,
"The layout's geometric core moves to Rust in stages, ..."): `inputs.matched`,
which `Layout._matched` calls for the resistors that `Layout.resistors` draws
directly as well as for the rows; `inputs.least_rows`, which `Layout.state`
calls; and `inputs.with_least_rows`, which `Snapshot.state` calls.

The host's placement costs nothing beside the lowering. On the double tail, with
its dummy switches, measured on the scratch probe of this proposal: the Rust
placement alone, `_placement.place` on the request's bytes, takes 1.6 ms on
gf180mcuD and 2.6 ms on sky130A; Python's `place_rows`, request and view
included, 3.7 and 6.6 ms; and the whole `Design` construction, with its
`graph()`, 1.9 and 2.0 ms, a graph of 152 and 168 nodes, 126 and 138 segments
and 72 and 88 orders, 26 and 29 KB as a message. A lowering of it takes seconds
(Ledare's test that lowers it six times took 49 s, framework_tests/BUILD.bazel).
So an edit of a script's routes places its rows again in a few milliseconds of
the host's run; Stick keeps its rows step apart because it is a Python process,
whose start costs more than the placement.

## The build

- **`ledare_block(layout = "<block>.stk.star")`,** the attribute that names a
  diagram today, told apart by its extension, as a later format of schematic is
  `schematic`'s. A script, as a diagram, draws a leaf block: the macro fails at
  analysis beside `layout_py` or `children`, saying why. stick_blocks.md's
  Decided 7, "a block's layout is its diagram or Python, never both", becomes a
  block's layout is its diagram, its script or its Python, one of them.
- **LedareBlockInfo's `layout_script`,** beside `diagram`: the script, the
  descriptor set of the block's protos, the block's PDKs, its label and the
  host; `layout` is the script's short path, so that every rule that asks
  whether a block has a layout treats it as one that has.
- **The actions,** `block_layout`'s for a script's block on a process:

| Action | Mnemonic | Program | Reads | Writes |
| -- | -- | -- | -- | -- |
| The host's | `LedareScriptLayout` | `script_layout` | the script, `name_parameters_descriptors`, the built parameters in binary and as text, the schematic's circuit, the PDK's descriptor | the declarations, the rows' statements, the rows, the `Expanded` in binary and as text |
| The drawing | `LedareLayout` | `stick_layout draw` | the host's outputs, the script, the parameters, the circuit, the PDK's descriptor | the drawn GDS, the cells, the Drawing, LVS's netlist and the circuit |
| The fill | `LedareFill` | as today |  |  |

A diagram's chain is `LedareStickDeclarations` → `LedareStickRows` →
`LedareStickExpand` → `LedareLayout` → `LedareFill`; a script's,
`LedareScriptLayout` → `LedareLayout` → `LedareFill`. The drawing step is
Stick's own: it places the rows again in a `Layout` of the variant's circuit,
fails where they differ from the host's, states the statements, the edges and
the pins, lowers the graph once, locates a conflict at the script's places,
finishes and writes what a Python layout's action writes (decisions/routing.md,
"A block's stick diagram is drawn by a chain of build actions, ..."). For a
script it states the host's rows' statements, which hold the parameters', where
for a diagram it refuses the parameters' single cuts and states their least
enclosures itself. `name_<pdk>_layout_script` shows the host's outputs, as
`name_<pdk>_stick` shows Stick's steps'.

- **Caching:** the host's action reruns on every edit of the script, and places
  the rows again in a few milliseconds ([The placement](#the-placement)). The
  drawing reruns where any input that it declares changes, and it reads the
  script itself, to place a conflict at the script's lines, as a diagram's
  drawing reads the diagram (`_stick_actions`), so every edit of the script
  reruns it, even one whose host's outputs are the same bytes; each row's source
  and each name's provenance hold the script's places too. Its outputs are what
  the fill and the checks read, so an edit that draws the same cells reruns
  nothing after the drawing. Stick's separate rows step saves a Python process
  where an edit declares the same rows; the host saves the process outright.
- **Tools at parameters that no target declares,** the sweep, the size variants'
  golden tests, a test that draws a variant and the double tail's inspection,
  get the block's layout as a reference, `script:`, which `_drawer_reference`
  writes as it writes a diagram's `stick:`, and draw it through `ScriptLayout`
  (ledare/layout/procedural/script_layout.py), which writes the variant's files,
  runs the host and the drawing step in its process, and gives the layout and
  the lowering's result, as `DiagramLayout` draws a diagram
  (decisions/routing.md, "A tool that draws a diagram block at parameters that
  no target declares runs the same steps in its process, ...").
- **Formatting:** `//:format` formats the script with every `.star` file
  ([Formatting and lint](#formatting-and-lint)).

## Errors and where they stand

- **The script's own,** Starlark's and each word's refusal at its call, a
  statement's by `Layout.state`'s check among them, and the host's checks after
  the run at what they name, rendered as the schematic's host renders them, by
  `file_format::render`: `path:line:column:`, the message, the line with carets,
  and each caller with `called here`. The host's action prints them with the
  block, its process and the step, and nothing that reads the layout builds.
- **The placement's,** at the `place_rows` call: the rows' problems, each after
  its row's line, from the declaration's source, a passive row's too after step
  2a, as Stick's rows step names a diagram's line today; the pairs' check; a gap
  of no neighbours.
- **The lowering's conflicts,** in the drawing step, each name of the script's
  in a conflict followed by its place,
  `fn_input.collect.via2 (double_tail.stk.star:28:17)`, and after the notes each
  place's line, what it is, and its callers, as `located` does for a diagram
  (decisions/routing.md, "What fails in a diagram is reported at the diagram's
  places, ..."). The lowering's other failures, unproven, unanchored or at a
  work limit, keep its own words, as for a diagram, and `finish`'s are of nets
  and shapes.
- **A difference between the host's rows and the drawing step's,** which share
  one implementation after step 2, is a fault of Ledare's, and the drawing step
  says so: "the rows that the host placed differ from those placed again".

## Steps

01. **What the hosts share,** a crate of their own, `procedural_host` in
    `ledare/procedural/`: the dialect, the bounds and the run, whose `Host`, the
    evaluator's `extra`, holds the host's own state, the places, the
    diagnostics, and `p()` and `value_in`, their reading and values, and the
    call and the refusals of an argument that their words read their calls by,
    moved out of `procedural_schematic`, which depends on it, as step 2a of the
    procedural schematics moved what the schematic's host and Stick's front end
    share into `file_format`. Done when the schematic host's fixtures' golden
    file is unchanged, and `//ledare/...` and `//framework_tests/...` pass.

02. **The rows' placement and the layout's statements in Rust.** 2a:
    `rows_inputs_rust` (`ledare/layout/rows/inputs.rs`), the request's
    derivation and the pairs' check, with `circuit::intents`' four new
    functions, the rows' problems in words and passive rows' sources; Python's
    rows/inputs.py calls them through the rows' extension, keeping thin wrappers
    for its other callers and no derivation of its own. 2b: `Layout.state`'s
    check, `statements::state_problem`, which Python calls through `_core`. 2c:
    Stick's rows step, `LedareStickRows`, runs a Rust program, `place_rows`, in
    place of `stick_layout rows`, with no Python
    ([Step 2 in detail](#step-2-in-detail)). Done when every drawn layout golden
    is unchanged, each block's and Ledare's, `//...` passes, and after 2c
    `stick_chain_test` and every diagram block's drawing pass, the drawing
    step's comparison holding the Rust program's rows to its own.

03. **The host and its words,** with the whole of its output's contract, so that
    the step tests the host alone. 3a: the `Expanded`'s side, `Origin`'s
    `callers` in expansion.proto, which Stick's expansion leaves empty, and the
    `Expanded`'s text writer moved out of `stick_expansion` into a crate of its
    own beside it, `expanded_text`, which the expansion and the host both link,
    the expansion's fixtures' golden unchanged. 3b: the crate
    `procedural_layout` and its program `script_layout`, with the reading
    (`rules`, `pdk`, `matched_nets`), the rows' words and `place_rows`. 3c: the
    routing's words, `image`, the orders, the statements and their checks, the
    checks after the run, and the provenance with its callers. Each with
    fixtures of scripts and their outputs or errors as golden text, as the
    schematic's host's are ([Step 3 in detail](#step-3-in-detail)). Done when
    the fixtures hold every word and every check, and `//ledare/...` and
    `//framework_tests/...` pass.

04. **The build:** the attribute and its checks, `layout_script`, the host's
    action and the drawing step's script mode, the drawing step's rendering of a
    place's callers (`located`), `name_<pdk>_layout_script`, `ScriptLayout` and
    the `script:` reference, and a fixture block in
    `ledare/tests/script_layout_test/` with a variant, a Python parent that
    places it and a sweep, as Stick's fixture has. With it, the format's guide,
    `docs/procedural_layouts.md`, AGENTS.md's row, and the decisions that say
    what a layout in code is, so that no block's layout is a script before they
    say so ([Step 4 in detail](#step-4-in-detail)). Done when the fixture's
    targets build and its tests pass, its golden tests drawn in a test's process
    hold its cells to those that its actions drew, and `bazel test //...`
    passes.

05. **The voltage divider:** 5a, in Python, its authored construction on a row
    of resistors, `place_rows(resistors(...))` as its pictures place the units,
    in place of `Layout.resistors`, its pins on the rows' sources, its `lower`
    given `native.pins` and `objects_of(native)` as the drawing step lowers; its
    goldens change, a drawing change of its own, which DRC, LVS, a parent's
    connections, the area and the suites decide. 5b, the port: the authored
    variants become a block of their own, `voltage_divider_procedural`, with its
    variant `voltage_divider_units2_2_procedural`, whose layout is the script;
    the `routing` parameter goes. Done as [Acceptance](#acceptance) says
    ([The ports in detail](#the-ports-in-detail)).

06. **The double tail:** 6a, in Python, its orders from the bottom up written as
    orders from the top down, items reversed, and `MatchedNets.terminals` as one
    bundle of each net's contact, `a` before `b`, as the script makes them; its
    goldens unchanged, or the MR says what moved. 6b, the port: the authored
    variant becomes a block of its own, `double_tail_procedural`, whose layout
    is the script; the `routing` parameter goes. Done as
    [Acceptance](#acceptance) says.

    Whichever of this proposal's ports and stick_blocks.md's reaches the divider
    or the double tail first splits the block, and its MR updates
    stick_blocks.md at once, its Decided 8 and its step 5, so that it neither
    splits the block again nor keeps the authored constructions on `layout_py`,
    Python's alone (the user's decision 14).

07. **Ledare's tests off `Design`:** each of Ledare's tests that builds a graph
    with `Design` writes it as a script, a fixture of the host's or of the
    fixture block's, where it tests a construction, or as a graph in textproto,
    which graph_messages.py reads, where it tests the lowering
    ([Ledare's tests](#ledares-tests)). Done when no test of Ledare's but the
    pictures' imports `ledare.layout.routing.authoring`, and `//...` passes.

08. **`Design` deleted:** authoring.py (its test went at step 7),
    `ledare.layout.routing`'s exports of it, `MatchedNets.terminals` and
    `TerminalPair`, the purity allowlist's admission of the routing package to
    block code, and the ports' Python, which their parity tests kept until here.
    What the pictures' expansion uses of authoring.py moves into the pictures'
    package, private, and the eight tests of the pictures that compare with a
    `Design` import it there (the user's decision 10). That code goes only with
    the pictures, at stick_blocks.md's step 7, which its deletion depends on;
    step 8 doesn't wait for it. Done when no Python of a block's or a test's of
    Ledare's names `Design`, the pictures' private builder and its eight tests
    aside, and `//...` passes. What the parity tests held beyond the Python, the
    double tail's host run in a test's process against its actions' outputs,
    stays, in the block's layout test ([As built (8)](#as-built-8)).

09. **The scripts' extensions, then the rename,** two MRs, so that the rename of
    the routing's decisions waits for the Stick thread's MRs that edit them. 9a:
    each script's name says its dialect, a schematic script `<block>.schi.star`
    and a procedural layout `<block>.stk.star`, the blocks', the fixture blocks'
    and the hosts' fixtures renamed, and the build refusing a bare `.star` (the
    user's decision 17; [As built (9a)](#as-built-9a)). Done when every circuit,
    cell and the lowering's program are the same bytes, and `//...` passes. 9b:
    "authored routing" becomes "procedural layout" where it names this kind, and
    the files that it names ([The rename](#the-rename)). Done when
    `//tools/lint:markdown_links` and `//...` pass, and no doc names `Design` or
    `docs/routing.md`.

10. **The decisions and guides left:** concepts.md's "Layout", decisions.md's
    entries, writing_a_block.md's "Layout generator", layout.md, and each entry
    of [What it changes of the decisions](#what-it-changes-of-the-decisions)
    that the steps before haven't edited. Done when they say what the code does.

Steps 1 and 2 are independent; 2c needs 2a and 2b, 3 needs 1 and 2, 4 needs 3,
and the ports need 4. Steps 5a and 6a may land any time before their ports.

## Step 2 in detail

### 2a: the derivation and the check

`rows_inputs_rust` is a crate of its own beside `rows_rust`, as inputs.py is
beside native.py, so that the rows' crate keeps no dependency on the circuit's
library or the statements':

```rust
pub fn least_rows(statements: &[Stated]) -> BTreeSet<String>;
pub fn matched(module: &Module, statements: &[Stated]) -> BTreeSet<String>;
pub fn current(module: &Module) -> Vec<BTreeSet<String>>;
pub fn request(
    rules: &Pdk,
    declarations: &Declarations,
    module: &Module,
    statements: &[Stated],
) -> PlaceRequest;
pub fn check_pairs(
    package: &Package,
    module: &Module,
    declarations: &Declarations,
) -> Result<(), Failure>;
```

- `request` fills what the table in [The placement](#the-placement) gives: the
  least rows, `matched`, `current` and `single`, sorted as Python's `request`
  sorts them, each set as its Python reads it. The least rows are the
  statements', where Python's request read `Tech.least_rows`, which
  `Layout.state` fills from the same statements. The legacy rail widths and the
  gaps that a lowering found, which no derivation gives, are the caller's:
  Python's `native.declared` writes them with the declarations, and the
  extension's `request` keeps them.
- `check_pairs` is inputs.py's, with its words, each problem after its row's
  source, a resistor row's turning's too (`_turned`), of the rows of every frame
  of the declarations. It fails as the Python raised: `Failure::Rows`, a
  `RowsError`, or `Failure::Circuit`, the circuit's symmetry's own failure, a
  `SymmetryError` of pairs that are no pairs.
- The statements before the rows, the parameters' and then the script's, are
  their caller's, step 2c's program and step 3's host, which read the
  parameters' statements by their types (`statements_before`, which 2a doesn't
  build, as no caller of it is Python's).
- `circuit::intents` gains the four functions of circuit/intents.py that the
  derivation reads, `matched_members`, `resistance_critical`,
  `enclosed_as_matched` and `asking`, beside its `carrying`. They stay Python's
  too, for the sign-off checks that read them, as the procedural schematics'
  step 7 left the circuit's library in both languages with a parity test
  (decisions/schematics.md, "The circuit's library is Python's and Rust's,
  ..."), whose cases gain these four.
- The extension (`_placement`) gains `least_rows`, `matched` and `request` on
  messages, the statements as statements.proto's, which statements_messages.py
  writes, and `Pairs`, the pairs' check, made with `RowsError` and
  `SymmetryError`, which it raises; not `current`, which no Python calls
  (decisions/rows.md: a stage is called from Python only where a caller outside
  the crate needs it). inputs.py's `place` and `check_pairs` call them, and its
  `least_rows`, `with_least_rows` and `matched` become thin wrappers of them,
  which `Layout.state`, `Snapshot.state` and `Layout._matched` keep calling;
  `current`, `single`, `declined_cuts`, `_turned` and `_undeclared_symmetry` go
  from Python, which nothing else calls.
- The rows' problems in words:
  `rows::messages::rendered(&Problems, &Declarations) -> String`,
  `DeclarationError.invalid_native`'s text, which Python's `_error` then calls,
  so that one renders them, with `numbered`, the problems with their paths among
  all the frame's rows, which `DeclarationError.problems` holds.
- Passive rows' sources: `Resistors` and `Capacitors` gain
  `optional string source` in rows/declarations.proto, which Python's
  `resistors` and `capacitors` take from the stack and Stick's expansion writes,
  and the rows' refusals of a passive row put it before the row's words, as they
  put a transistor row's
  ([The rows and their placement](#the-rows-and-their-placement)).

Done when every drawn layout golden is unchanged, an error entry of a golden
that names a passive row gains that row's source, which the MR lists, and
`//...` passes: every layout of Python's and every diagram's places its rows
through the Rust after 2a, so the goldens hold the move.

### 2b: `Layout.state`'s check

`_state_problem` and its helpers move into the statements' crate, its module
`state` (ledare/layout/statements/state.rs), `statements::state_problem`, which
takes what the Python reads of the layout as data (`statements::Layout`): the
circuit's package and module, the rules, whether the cell is finished, the rows
as placed or none, whether anything is drawn and the lowerings drawn; and the
statements before and those stated. `Layout.state` and `Snapshot.state` call it
through `_core`; the check is Rust's alone, as `block_width_problem`,
`spaced_from_shield` and `block_same_metal_problem` are already. The symmetry
that its images' checks read is `circuit::symmetry::partial`'s. Done when every
test of `Layout.state`'s refusals passes with its words unchanged, every golden
is unchanged, and `//...` passes.

As built:

- **The rows as placed** are what the check reads of them, each row's name, its
  frame's and its kind (`statements::Row`), not the rows' message: the gaps
  alike read the rows' adjacency (`placed::adjacent`, of their frames), and the
  rows kept clear their kinds. techniques.py's `cleared_rows`, which
  `_state_problem` called and the drawn cell's check (`uncleared_rows`) calls
  too, moves with it (`statements::cleared_rows`), its Python a wrapper.
- **The check's semantics are the crate's, on plain values,** as it is the one
  implementation (the user's decision 16): the statements' classes are final and
  their strs plain, so `_core.state_problem` refuses, with a TypeError that says
  what it is, a statement of no class of statements.py's itself, a subclass's
  among them, and a str of a subclass of `str` in a statement's fields or their
  items, where the Python's `isinstance`, `type(...) is` and a str subclass's
  own equality and hash would have read them otherwise.
- **The statements cross through a trait, `statements::Given`,** of the
  statements by their places, before first: each one's kind, its values as
  written (`Written`), its text, and the comparisons by `is`, `==` and `in` that
  the Python made of them. A slice of `Stated` can't say what the Python
  compared of plain values: two widths' layers by `==`, a tuple apart from a
  list and two sets of one value alike (`StatedValuesTest`), and another
  statement of matched devices' least enclosures by `is`. `_core` answers of
  Python's objects, and a host's records by `statements::Typed`. The rows'
  figures, read before a statement's own check, are read as written, by Python's
  sets, as the Python read them.
- **The checks against the other statements read their typed records,** each
  where the check first reads their values, as `block_width_problem` and
  `spaced_from_shield` did already (proposals/done/lowering_in_rust.md,
  Exactness): where a later statement of a call fails its own check, the call is
  refused in that statement's words, where the Python read its values in an
  earlier statement's check, which could raise there. Two checks read no values
  of another statement, and so read one that its own check would refuse by its
  kind, as the Python did: a second cuts' mode, by its text, and another
  statement of matched devices' least enclosures beside one of every matched
  device.
- **`cleared_rows` reads its statement's rows as given,** each a str, with no
  check of the statement's own, as the Python's helper did: `Layout.state`
  checks a statement before `uncleared_rows` reads it.
- **What the check raises,** `statements::Raised`: a statement's value's
  failure, the rules' error of the matched cuts' figure, the IndexError of a PDK
  of no metals, and the circuit's symmetry's lookup of what the package lacks,
  which `_core` raises as the Python's classes; a symmetry that is no symmetry
  is none, as the Python caught its `SymmetryError`.

### 2c: Stick's rows step

`place_rows` (`//ledare/layout/rows:place_rows`), a `rust_binary` on
`rows_inputs_rust`, reads what `stick_layout rows` reads, the declarations, the
rows' statements, the parameters with their descriptors, the circuit and the
PDK's descriptor, and writes the placed rows; it refuses what `diagram.place`
refuses of the parameters (single cuts, two fields of stated pins, a pin's place
that is no whole number of nm, a statement that its own check refuses) in its
words, and states their least enclosures before the diagram's statements, as
`diagram.place` does. Each stating runs `Layout.state`'s check, 2b's
`statements::state_problem`, on an empty layout (no rows, nothing drawn, no
lowering), the parameters' least enclosures and then the diagram's statements,
as `diagram.place` states them, so that what it refuses of them stands at the
rows step in its words, not at the drawing's; 2c so depends on 2b as well as 2a.
`LedareStickRows` runs it; `stick_layout rows` goes. Done when
`stick_chain_test` and every diagram block's drawing pass, the drawing step's
comparison holding the rows, byte for byte, and a fixture holds a refusal of the
parameters' least enclosures at the rows step. The declarations' and the
expansion's steps still run their Rust programs through stick_layout.py, which
they need no Python for either; this proposal doesn't ask it.

## Step 3 in detail

### The output's contract (3a)

Before the host is written, what it writes is complete, so that 3b and 3c test
the host's outputs alone: `Origin` gains `repeated Caller callers`, each the
byte range of a call of the script's own functions that made the word's call,
the innermost first, which Stick's expansion leaves empty; and stick_expansion's
`text`, which writes an `Expanded` from the message alone, with its `problems`,
what an expansion must never give, moves into a crate of its own in the
expansion's package, `expanded_text`, which writes each place's callers on lines
of their own after it, `called at <place>`, and which the expansion's program
and tests and the host link (the expansion's library itself writes no text),
visible to the host's package with `expansion_rust_proto`, extracted early so
that step 3 tests the host's outputs alone (the user's decision 13). Done when
the expansion's fixtures' golden and `stick_chain_test` are unchanged, and every
diagram block's `expanded.binpb` and its text are byte for byte as before. The
drawing step's rendering of the callers is step 4's, with the host's action.

### The crate and its program

`ledare/layout/procedural/` holds the crate `procedural_layout`, whose functions
are `run(&Inputs) -> Result<Outputs, Vec<Diagnostic>>` and
`describe(&Outputs, file, text) -> String`, a line for each declaration,
statement, placed row and pin and graph item, the `Expanded`'s as its text
writes them, with each name's place in the script's text, which the fixtures'
golden holds; and the program:

```text
script_layout --script=<layout.stk.star> --name=<the path that places name>
    --descriptors=<descriptor set> --parameters-text=<parameters.txtpb>
    --parameters=<parameters.binpb> --circuit=<schematic_circuit.binpb>
    --pdk-descriptor=<pdk descriptor.binpb>
    --declarations=<out> --rows-statements=<out> --rows=<out>
    --expanded=<out> --text=<out>
```

It exits 0 with every output written; 1, writing none, with the script's errors
at their places on stdout, as the schematic's host does; and 2 where its inputs
don't read.

### The interpreter

The schematic host's ([procedural_schematics.md](procedural_schematics.md), "The
interpreter"), from step 1's crate: the same dialect, the standard's functions
and none of the crate's extensions, `print`, `struct` and `json` among them; the
host's state, its inputs and its recorder, held by the run's `Host`, the
evaluator's `extra`, which its words read by its type (`Host::state`); the words
as `#[starlark_module]` functions, reading their calls by step 1's `Call` and
refusals (`str_of`, `Keywords`, `known_keywords`), and moving into that crate
any other refusal that both hosts word alike, as the schematic's `bool_of` and
`strs`; and `rules()`' methods and an image's `counterpart` as methods of their
values' types (`MethodsBuilder`), the handles' attributes by `get_attr`, and
each handle's hash and equality by its thing (`get_hash`, `equals`), so that it
keys a dict. A handle holds the index of its thing in the host's recorder, which
holds the IR as Rust data; a word copies what it records at its call.

### The words' checks

Each word takes by position and by keyword what [The routing](#the-routing) and
[The rows and their placement](#the-rows-and-their-placement) give, by position
alone and by keyword alone, and checks its arguments' types itself, as the
schematic's host does. At its call, beside those of
[The rows are placed once](#the-rows-and-their-placement), each word refuses
what `Design`'s method refused, in words of the host's: a name stated twice or
beginning with `$`; an access's layer not above its terminal's; a collector's
layers that don't rise, native, track, spine, a spine without its layer, a spine
gap of two contacts that aren't neighbours, a spine contact outside the list,
sides not one for each contact; a landing's top not above its track; a segment's
width below 0, `continues` from what is neither a rail's terminal nor a segment
that continues one, or on another layer; an image whose `attach` doesn't cover
each of its things' terminals once, with distinct images, a `free` axis that its
kind doesn't reflect, or a landing whose collector isn't among its things; an
export's `run` of a terminal; an order of fewer than two things, or of what is
no node, segment or bound; a statement that `statements::checked` refuses. And
of the placed rows, a source or a row that they lack, naming the nearest. And a
`cuts` that is neither `"two_x"` nor `"two_y"`, `"one"` saying that a script's
block states its single cuts in its parameters; and each statement, as
`statements::state_problem` refuses it ([Statements](#statements)).

### The bounds

The schematic host's, from step 1's crate: 49 nested calls and 1,000,000 steps.
The double tail's sketch makes about 300 things and 90 orders, a few thousand
steps with its loops.

### The fixtures

As the schematic host's: `fixtures/*.stk.star`, each named for its case, left
out of `//:format` by `.gitattributes`; a parameters message of the fixtures'
own with a field of each kind that the words read, its single cuts and matched
devices' least enclosures among them; a circuit of a few rows' transistors with
a matched pair and of a row's resistors, written by hand, and each PDK's
descriptor; and `fixtures_golden.txt`, each fixture's `describe` or its errors.
The cases: every word with its keywords and defaults, `cuts` on each word that
takes it and an image's copy of a via with it, `image` of each kind with its
copies' names and order, an image of an image, every check, the placement's
refusals, a passive row's among them at its line (a row of resistors of two
sizes), a statement that passes alone and fails against the circuit
(`spacing(["typo"], ["vss"], times = 2)`), the rows (`least_spaces` of `"poly"`
after `place_rows`) or another statement (a net shielded twice; a net's
relaxation without its image's, failing after the run), a parameters' statement
that fails (a net's single cuts without its image's, before the script runs),
Starlark's own errors, and the bounds. Beside them, `script_layout_test` runs
the program on a fixture that places and routes, on one that fails, and on
inputs that don't read.

A fixture whose name starts with `each_pdk_` runs on each PDK, with that PDK's
circuit, `circuits/<pdk>.txtpb`; every other on gf180mcuD. A fixture of what a
script reads ends in `fail`, whose words show the values that it read, as the
outputs hold no reading but the rows' declarations.

### As built (3b)

- **The parameters' statements are stated a call for each field,** the single
  cuts' and then the matched devices' least enclosures', where
  `LayoutGenerator.draw` states both in one call, so that what refuses one names
  its field (`` the parameters' `declined`: ... ``). Their finding moved out of
  Stick's rows step into a crate of its own, `stated_parameters`
  (ledare/layout/rows/stated_parameters.rs), which the step and the host link,
  with the header's message (`message_of`) and the pins' places, so that one
  implementation finds them.
- **A stating is `statements::stating`,** `Layout.state`'s addition of a call's
  statements after its check (each that isn't stated already, after those
  before), which Stick's rows step and the host both call; and a record written
  as its message is `statements::to_message`, the inverse of `from_message`,
  which the host writes its statements by.
- **`rules()`' `cut_between` reads the descriptor's `Cut` by pdk.proto's
  descriptors, which the host compiles in,** as its inputs hold no descriptor
  set of the PDK's protos; `enclosure` and `matched_nets` give structs, and the
  placed rows a struct of `pins`, a dict allocated once, at `place_rows`.
- **A row's name is a stick diagram's label,** a name as Python reads one, an
  identifier in Unicode's normal form NFKC and no keyword
  (`file_format::is_name`, which Stick's front end's test holds to Ruff's
  reading of a label), so that the rows' names of its pins, `<row>.<...>`, read
  back; one stated twice is refused at its second word, naming the first's line,
  where the rows' crate refuses rows of one name only across frames. The rows'
  placement takes rows' names of ASCII's letters, digits and `_` alone, as
  Python's `re.fullmatch(r"[A-Za-z0-9_]+", name)` (native.rs's `plain`), so a
  name of Unicode's that the word takes, `rés`, is refused at `place_rows`, as a
  diagram's label `rés` is at Stick's rows step.
- **A keyword given None, written or computed, is as if left out,** its default
  holding, as stick_format.md's signatures say of a keyword that may be left
  out; //ledare/layout/stick:procedural_comparisons_test holds the host's rows
  to Stick's, declarations and placement, on pairs of a script and a diagram
  that say the same thing, None written and computed among them.
- **A gap or a rail that would move the rows past 2^53 nm is refused at
  `place_rows`,** in the rows' crate's words, where its sum passed 64 bits in
  the stacking and the crate's overflow checks ended the program in a panic
  (decisions/rows.md, "The placement moves no row or frame further than 2^53 nm
  from its origin, ...").
- **A row's word's declaration is refused at its word in the rows' crate's words
  after the code of the call that it stands for**, as Stick's expansion words a
  diagram's (`row("M1 | M2 M0", sd="up"): it names 1 device ...`); a ring's and
  the gaps' checks, which need the list, at the word of the rail or the gap that
  they refuse, found at `place_rows`.
- **`bool_of` and `strs` moved into `procedural_host`,** which the schematic's
  words read their arguments by too.
- **`matched_nets`' `covers`** is `circuit::electrical::covers`, held to
  electrical.py's by the circuit parity test, whose answers gain each mirror
  parasitics declaration's coverage of the pairs of the nets that it names.

### As built (3c)

- **The routing's things are Rust records of the host's, each part made before
  its whole,** a collector's vias, escapes, accesses and buses before the
  collector, an image's copies before the image, so that a part's index is below
  its whole's; a handle holds its thing, its attributes read from it (a
  terminal's `name`, `source`, `net`, `layer` and `rect`; a junction's `name`,
  `layer` and `reaching`; a via's `name`, `bottom`, `top` and `at`; a boundary's
  `name`, `layer` and `side`; a segment's `name`, `layer`, `start`, `end`,
  `direction`, `width` and `continues`; an access's `name`, `terminal`,
  `landing`, `escape` and `side`; a collector's `name`, `layer`, `taps`,
  `spine`, `accesses` and `buses`; a bound's `name` and `row`; an image's `name`
  and `kind`), and it compares and hashes by its thing. Every traversal of the
  things, their writing into the graph, an image's copying and a thing's drop,
  walks them with a stack of its own, never Rust's, as a via may stand at a via
  that stands at a via as deep as a script makes them.
- **A thing's name is any str of one character or more that doesn't begin with
  `$`,** as `Design`'s was, not a label's form (`file_format::is_name`), which a
  row's name is: a composite's parts and the ports' graphs hold dots,
  `R0.b.left` and `outp_n.collect.via0`, which the graphs' parity needs. One
  name space holds the graph's names, the collectors' and the rows' bounds', and
  a name given twice is refused at the second call, naming the first's line.
- **`contacts` and `gate` take a row's contacts left to right as Stick's
  expansion selects them,** by their windows' centres, and refuse a net that the
  row places none of, as Stick's does, a tap row's naming its rail's pin, and a
  passive row's gates. A terminal that the script made of a contact's name, at
  the contact, with its native area True or `"auto"`, is the contact's, as
  `Design.bundle` takes it; one of another source or whose native area is off is
  refused. **`bound`** names the rows' bound of the row, the object
  `row.<name>`, whose provenance is the row's word's place, written where an
  order first names it, as Stick's expansion writes a band's.
- **An order is one `SpatialOrder` of its things, each once,** `own` false and
  `label` empty as `Design`'s orders, named `name`, or else by its text,
  `left_of(a, b, c)`, with `, layers = [m2]` where it names layers; a thing that
  it names twice, next to each other or apart, is refused at its call, as Stick
  refuses its statement of one thing twice and the lowering an order of repeated
  objects.
- **An image's copies are written after its correspondence in the order of their
  things' contents,** `Design`'s `contents` of the list, each point's pair among
  the correspondence's; it takes nodes, segments, accesses and collectors, and
  refuses a row's bound, which stays where the rows place it, and an image,
  whose copies are its `counterpart`s.
- **A spacing, a width and a same metal write their graph's item named and
  labelled by the statement's text, as statements.py writes it**
  (`spacing("outp", "outn", times=2)`), beside the layout's statement: a
  diagram's are named by the text that Stick's printer writes of its line, and a
  call of a script's has no such text. `width` of None states nothing, and
  `cut_choices` takes `"heuristic"` alone, as Stick's do; a width's layers are
  as written, one repeated and out of order too, as Stick writes them, where
  `Design.width` wrote them sorted, each once, of the same meaning, a parity
  exception, which //ledare/layout/stick:procedural_comparisons_test pins with
  the statements that the two formats share; `abut` refuses a call of no edge;
  `order` and `side` take handles, a node, a segment or a row's bound, and
  `side`'s `other` the str `"existing geometry"` too. A `least_spaces` of
  `"poly"` or `"diff"` goes among the statements that the rows draw by, and is
  refused after `place_rows` in the host's words.
- **`pins_at` takes the parameters' `ledare.EdgePin`s as `p()` reads them, each
  checked at its call as `Layout.pins_at` checks it,** a port of the module's
  that declares an edge, placed once over every call, its place stated and on
  the grid, by `statements::pin_problem` and `pin_grid_problem`, which
  `Layout.pins_at` now calls through `_core`, one implementation, so that the
  drawing step's refuses none of them at no place of the script's. Two parity
  exceptions with the Python's own check, which no layout meets: a place beyond
  what an i64 of nm holds raises an `OverflowError` at `Layout.pins_at`'s
  boundary with `_core`, where the Python said that `at.um = 1e20` was off the
  grid and took an `at.um` of 2^60 on it (routing/pictures/supplies_test.py pins
  the first); and a grid of 0 nm, which no PDK has, isn't checked, where the
  Python's `%` raised.
- **A script's statements are checked at their calls but for the images' checks,
  which the host makes after the run,** at the word of the statement that they
  refuse (`statements::stating_but_images`, `images_problem`): a script may
  state a net's image after the net. The parameters' statements are checked
  whole before the script runs, as `LayoutGenerator.draw` states them, so a
  parameters' single cuts without its image's is refused there, naming its
  field; and as a script states no single cuts, the fixture that fails after the
  run is a relaxation's.
- **A via's two cuts are checked at the call of the word that makes it,** a
  statement of the via's two cuts on its axis, an image's copy's at the image's,
  so that one that the parameters' single cuts name is refused there; the
  `Expanded` holds one statement of each axis, after the script's others, its
  vias in the order of their calls, where Stick sorts each statement's.
- **The check after the run that something of the graph meets every terminal**
  takes a segment's end, an access's terminal, a via's `at` and an export.
- **The nearest name, `procedural_host::nearest`,** moved out of the schematic's
  host, which names a net so, as the layout's names a row and a rows' pin; and
  `expanded_text` writes an order's and a pad's side's statements, which a
  diagram states none of.
- **The fixtures' circuit's matched pair asks for the same metal and for no
  unrelated conductors,** for `same_metal` and `allow_unrelated_conductors`, its
  outputs' ports declare the cell's top edge and the parameters state their
  pins' places, for `pins_at`; 3b's fixtures give what they gave.

## Step 4 in detail

- **`ledare_block`** takes `layout = "<name>.stk.star"`; `_block` fails at
  analysis where it names `layout_py` or `children` too, or is no `.stk.star` or
  `.stk` file of the package. A `ledare_variant` of the block draws with its
  block's script at its own parameters.
- **`block_layout`** makes `_script_actions` where `info.layout_script` is set,
  as it makes `_stick_actions` for a diagram, and the drawing step's action with
  `--script=` in place of `--diagram=`; stick_layout.py's `draw` takes either,
  its script mode a function of its own, script_layout.py's `drawn_from`, rather
  than a mode of diagram.py's `place` ([As built (4)](#as-built-4)).
- **The drawing side of 3a's provenance:** diagram.py's `located` renders each
  place's callers after it, `called here`, which a diagram's places, without
  callers, render as before.
- **The `Expanded`'s statements are stated in one `Layout.state` call,** as
  `diagram.draw` states a diagram's: the host checks a script's statements'
  images after its run, of all of them (As built (3c)), so a net's relaxation
  and its image's, stated by two calls of the script's, pass `Layout.state`
  together, where the first stated alone would fail.
- **`ScriptLayout`** and the reference `script:`, with its schematic generator,
  label, script, descriptor set, PDKs and the host's path, which
  ledare/layout/references.py gives as what draws (`child_cells.Drawer`); a
  script's block as a child of a Python parent is drawn so too.
- **The fixture block,** `//ledare/tests/script_layout_test:drawn`, on both
  PDKs: a row of transistors with a matched pair, a tap row, collectors, an
  access, an image, orders, exports and a statement, with a spec of no
  simulation; a variant at other sizes that takes another branch of a choice by
  the sizes; a Python parent that places it; and a sweep of it.
- **The decisions and the guide:** a section "Procedural layouts" in
  decisions/routing.md with step 3's and this step's decisions; the entries of
  [What it changes of the decisions](#what-it-changes-of-the-decisions) marked
  step 4; `docs/procedural_layouts.md`, the format's guide, as
  schematic_scripts.md is a schematic script's; and AGENTS.md's row, "Write or
  edit a procedural layout", with the guide and that section.

### As built (4)

- **`ledare_block`'s `layout` names a diagram or a script, told apart by its
  extension when the BUILD file loads,** which fails for a file of neither, as
  before for a non-`.stk` file, or for a script that is the block's `schematic`
  too; `_block` takes either as an attribute of its own, `diagram` or
  `layout_script`, and fails at analysis for a script beside `layout_py`,
  `children` or a diagram. LedareBlockInfo's `layout_script` holds the script,
  the descriptor set of the block's code's protos (`diagram_descriptors`,
  `name_parameters_descriptors`, a diagram's), the block's PDKs, its label and
  the host's program, in the tools' configuration, as `diagram` holds Stick's.
- **The drawing's action reads the host's outputs, the script, the parameters as
  text and in binary, the descriptor set, the circuit and the PDK's descriptor,
  and neither the nets' images nor pdk.proto's descriptors,** which only Stick's
  front end reads: stick_layout.py's `--images`, `--pdk-descriptors` and
  `--diagram` became optional, required of a diagram's every step, and
  `--script` takes the diagram's place in `draw` alone. The diagram's actions
  pass them as before, but every diagram's actions rerun once, as
  stick_layout.py and diagram.py are their program's.
- **The script mode is a function of its own, script_layout.py's `drawn_from`,
  which `stick_layout draw --script=` calls, not a mode of diagram.py's
  `place`,** so that Stick's files, which Stick's own MRs change often, keep
  their code: its `placed` places the rows as `place` does, stating the host's
  rows' statements, the parameters' among them, in one call, and nothing of the
  parameters besides, and refuses no single cuts; `drawn_on` holds the rows to
  the host's and draws by diagram.py's `draw`. diagram.py gains only what words
  and places read: `Diagram.script`, whose `kind` and `writer` word the errors,
  "its procedural layout, drawn.stk.star", "Where the script writes them", and
  `Place.callers`, which `shown` renders after a place, `called here`.
- **`name_<pdk>_layout_script` holds the host's outputs and their text as the
  host writes it, `describe` of them all**
  (`<block>_<pdk>_layout_script_outputs.txt`), the program's `--text` of step 3,
  rather than the `Expanded`'s text alone.
- **`ScriptLayout` writes the variant's files as `DiagramLayout` does, and the
  parameters as text beside them,** their header naming the message, which the
  host reads its name from, and names the script to the host by its block's
  package and its file's name (`name_of`), as the build's action names it by its
  short path, so that an error reads alike in a tool and in a build.
- **A conflict's order is named by its rows' source, which the lowering now
  gives the rows of each of the graph's orders, its name (graph_rows.rs's
  `graph_orders`), and `located` shows the place and callers of an order without
  a label, as a script's are:** the host writes them without a label, as
  `Design` did, which the graphs' parity needs, and the rows named the order
  only in their reason before, which `located` doesn't read. A diagram's orders
  are labelled by their text, which their reasons quote, and show no place, as
  before. It changes the lowering, which every block's drawing reruns once for,
  its drawings the same: a row's source changes no solve, only a conflict's
  words.
- **The fixture's Python parent is on gf180mcuD alone, and joins the pair's
  gates as `in` and its drains as `out`:** `connect` joins each net by a wire
  the width of the cell at its pins' height, and a net and its image stand at
  one height in the child; on sky130A the child's own fill is on m3 and m4,
  where `connect` would join its pins, and a script leaves no layer open. Its
  drawing in a test's process and the sweep's draw the child through
  `ScriptLayout`, the parent's `--child-layout` a `script:` reference. The
  fixture's choice by the sizes is its drains': a drain of several contacts
  collected on m2 and landed on its track, one of a contact reached by an
  access; its variant, of two narrow fingers a transistor, takes the second, and
  states its single cuts in its parameters, which the host and the drawing
  state.
- **The purity allowlist admits the fixture's package,** as Stick's fixture's,
  whose parameters' module its code and its parent's import.

## The ports in detail

### The voltage divider

- **5a, in Python.** `route_authored` places the units with
  `layout.place_rows(resistors(" ".join(names), name="chain", flipped=...))`, as
  `place_divider` places them for the pictures, in place of `Layout.resistors`,
  whose drawing is Python's direct drawing, a passive drawn directly
  (stick_blocks.md, Decided, 7, which keeps passives on `layout_py`; its step 1
  left these variants out of its comparison for it). Its pins' sources become
  the rows' names, `chain.R0.a` and `chain.rail`; `lower` takes `native.pins`
  and `objects_of(native)`. It is a drawing change of its own: the row stands
  centred on the axis, where `Layout.resistors` drew at the origin, the native
  rows' records and objects come with it, and its terminals are the row's, which
  hold a via's pad either way (decisions/routing.md, "A row of resistors'
  terminals hold a via's pad either way"). The review's probe found gf180mcuD's
  units moved alone, the first head 1.02 um wide and 52 native shapes either
  way, and on sky130A the first head 320 nm wide on the row against 230 by
  `Layout.resistors`, and 92 native shapes against its 86, so the MR gives the
  cells' areas, the sign-off tables before and after and a parent's connection
  of each pin. It is accepted as a drawing change of its own, which DRC, LVS, a
  parent's connections, the area and the variants' suites decide (the user's
  decision 11). Its `Design` calls are already in the script's order.
- **5b, the port.** `voltage_divider_procedural`, a block of its own over the
  divider's schematic, spec and parameters' message, its schematic the divider's
  file, `voltage_divider.schi.star`, whose generated module the two blocks
  share, as the low-offset OTA names the OTA's `ota.schi`, and its variant
  `voltage_divider_units2_2_procedural`; their layout is
  `voltage_divider.stk.star`; `routing` goes from the parameters' message, with
  `draw_authored`. `voltage_divider_authored_layout.py` moves to the block's
  test code (`testonly`), where its parity test holds the script's graph to it
  until step 8. Where stick_blocks.md's port of the divider came first and split
  the block, with the authored construction on `layout_py`, 5b makes that
  block's layout the script, and takes the name above.

As built (5b):

- **The split came first, from the Stick thread,** and 5b built on it: the block
  and its variant in the divider's package, their BUILD naming the divider's
  schematic file, spec, parameters' message, files and requirements, `routing`
  reserved, which 6b's MR deleted, as decisions/blocks.md decides, with no
  `reserved` entry; 5b made their `layout` the script and dropped their
  `layout_py`. The helpers that the pictures' layout shares with the Python,
  `units` and `turned`, went back to voltage_divider_layout.py, so that the
  block's layout imports no test code.
- **The parity test reads the block's own actions' outputs,**
  `voltage_divider_procedural_parity_test` in the block's package (where a test
  of a block goes), not a run of the host of its own, as
  `voltage_divider_procedural_test` in framework_tests did, which it replaces:
  the graph that `LedareScriptLayout` wrote, byte for byte, against the
  Python's, drawn by its testonly layout generator as its action drew it, the
  graph and the snapshot that it handed `lower` taken there; the rows'
  declarations but for their sources, which are the script's lines; the rows'
  and the script's statements, against those that the Python had stated when it
  lowered, in their order; and the rows placed, byte for byte. Its reading of
  the `Expanded` needs Stick's `expansion_py_pb2`, which admits the divider's
  package for it until step 8.
- **The block's layout test draws the script, through `ScriptLayout`,** in its
  process: its pins' places, on sky130A each the whole of its segment as the
  lowering drew it, by the script's names (`DrawnGraph.shapes`, which the test
  keeps by wrapping the drawing step's `apply_lowering`, as the Python's test
  read them from its own lowering); a parent's `connect` of each; and a leg
  without units refused at the script's `fail`, its line named.
- **The lowering's request corpus (framework_tests' lowering_requests.py) listed
  the block no longer,** as it listed none of the diagram blocks: its graph is
  written as a message already, which the corpus's round trips tested; its count
  of layouts went from 26 to 22. The corpus has since been removed with the
  pictures' comparisons (stick_blocks.md, step 7, whose first piece came with
  the resistor preamp's port).

### The double tail

- **6a, in Python.** Its orders from the bottom up, 17 of its 27 calls of
  `d.order`, which make 57 of the graph's 72 orders on gf180mcuD and 73 of 88 on
  sky130A with the dummy switches, are written `"top_to_bottom"`, their items
  reversed, as the script states them with `above`: the lowering's `edges` give
  the same pairs in the same order, so the drawing is the same, which the
  goldens hold. `MatchedNets.terminals`' bundle, which makes the pair's two
  contacts in the order that they stand, becomes one bundle of each net's
  contact, `a` before `b`, as the script's `gate` of each net makes them: the
  outputs' gates stand `b` first in `latch_n` and in `latch_p`, so the two
  feedback-gate pairs exchange order within each pair, four of the graph's node
  positions, every field but the nodes the same, which may move a tie of the
  solve; its MR says whether a golden moved, and why, before the port.
- **6b, the port.** `double_tail_procedural`, a block of its own whose layout is
  `double_tail.stk.star`, with the double tail's generator, as the low-offset
  OTA has the OTA's; `routing` goes, with `draw_authored`. The Python moves to
  the block's test code, where the parity test holds the script's graph to it
  until step 8. As for the divider, a split that stick_blocks.md's port made
  first is kept, its block's layout made the script.
- **The tests:** `double_tail_authored_layout_test` reads the rows from the
  cells that the actions drew and the graph from the host's `Expanded`;
  framework_tests' `double_tail_authored_test` reverses the names of the host's
  graph, through graph_messages.py; the inspection's `--layout=procedural` draws
  through `ScriptLayout`, which gives the lowering's result that `inspect`
  reads.

### How the size variants hold the choices

The double tail's routes depend on the sizes through numbers that the host gives
as Python gave them: each supply contact's `rect.cx`, which chooses the ground's
joints; the rails' `rect.x1` and `rules()`' figures, which choose each vdd via's
landing; the gates' `rect.cx` and m2's width and area, which choose the
feedback's branches; and `p().dummy_switches`. Two of Ledare's tests hold the
script to the same choices at sizes that no target declares, after 6b:

- `double_tail_authored_variants_check_test_<pdk>` draws each of its `VARIANTS`
  through `ScriptLayout` in place of `draw_authored`, and reads `branches()`
  from the host's graph, by its segments' names, which the script keeps: each
  variant takes the branches that it is for, and passes DRC and LVS.
- `double_tail_authored_size_variants_golden` draws its 42 entries, 21 size
  variants on each PDK, through the block's reference, `script:`: the 22 that
  draw are unchanged, byte for byte, and the 20 that can't be drawn fail as they
  do, their words naming the script's places where the Python's named its own, a
  row's error its word's line (`double_tail_layout.py: row(...)` today) and a
  conflict each of its things' places.

And the parity test, at the block's declared variants and at each of those size
variants whose rows place, holds the script's graph to the Python's byte for
byte. The two tests take the names of the new block at 6b.

### As built (6b)

- **`double_tail_procedural` is a `ledare_block` over the double tail's
  schematic, spec, parameters' message, parameter files and requirements,** as
  the low-offset OTA is over the OTA's schematic:
  `schematic = "double_tail.schi"`, whose module the double tail makes and it
  shares, its spec the double tail's, `double_tail_spec:DoubleTailSpec` through
  `:double_tail_schematic`, the double tail's code without its layout's, until
  the double tail's port to data, and its spec of data since, so that its
  checks' programs carry no layout code, and the requirements stated once in the
  BUILD for both. Its single cuts are its parameters', the variant's, and its
  listings and `unsimulated` the variant's. Its cells are the variant's at
  `e2bd5be42`, byte for byte, on both PDKs: the cells, the drawing, the circuit,
  the GDS and the SPICE. `routing` and its enum went from double_tail.proto with
  no `reserved` entry (decisions/blocks.md, "A parameter that no layout of the
  block draws is deleted from its proto, ..."), `draw_authored` from
  double_tail_layout.py, and `route_authored` and `AuthoredDoubleTail` from
  double_tail_authored_layout.py, a testonly library now, whose one entry point
  is `routing`, the `Design` that the parity test writes as a message.
- **The parity test places the Python's rows after the parameters' statements,
  as the layout generator states them before the layout draws, which 3c's
  didn't:** the host states the parameters' single cuts and matched devices'
  least enclosures before it places the rows, and sky130A's
  `no_matched_enclosures` moves the matched devices' contacts, which at its
  `tail1 fingers*2` moved latch_n's vss contacts off the input row's x, so that
  two of the ground's joints were the Python's alone. It holds the graph, the
  rows' declarations but for their sources (rows/declared.py's `normal`) and the
  statements, the rows' and the `Expanded`'s, in their order, and the rows
  placed, byte for byte, to the Python's at 51 cases: the block's on each PDK
  with the dummy switches and without, the 42 size variants of the golden, and
  the variants check's five; 43 compared, and 8 that the Python's rows or
  construction refuse, which the host refuses too. The other 12 of the golden's
  20 failures are the lowering's, of rows that place, which are among the 43.
- **A tool or a test reads what the host writes at parameters that no target
  declares, or what the lowering drew, from `ScriptLayout`:** `written`, the
  host's run alone, its outputs read (`Outputs.read`, `Written`), and `drawn`,
  the layout with the `Expanded` and the `DrawnGraph` (`Drawn`), which
  diagram.py's `draw` now gives (decisions/routing.md, "A tool that draws a
  diagram block at parameters that no target declares runs the same steps in its
  process, ..."). It changes diagram.py, the drawing step of every diagram's
  actions, which rerun once, drawing the same. The block's tests read the
  actions' `Expanded` too, by Stick's `expansion_py_pb2`, which admits the
  double tail's package beside the divider's until step 8; at the block's own
  parameters the parity test holds the host's run in its process to the
  `LedareScriptLayout` actions' outputs, byte for byte.
- **`double_tail_procedural_layout_test` reads the rows from the cells that the
  actions drew, their transistor and tap rows as the cells record them, the
  pictures' as the double tail's actions drew them but for where they stand up
  and down, and the host's rows, which draw nothing on m2 and above;** its
  mirror images are drawn in its process through `ScriptLayout.drawn`, as what
  the lowering drew of each thing is in no action's output, the graph held to
  the one that the host's action wrote; and it draws without the dummy switches,
  which the picture's test did of the variant.
- **framework_tests:** `double_tail_authored_test` is
  `double_tail_procedural_test`, the host's graph lowered on the script's rows
  placed as the drawing step places them;
  `double_tail_procedural_variants_check_test_<pdk>` and
  `double_tail_procedural_size_variants_golden`, with its arguments' test of the
  `script:` reference; `derived_gaps_test` keeps the procedural layout among its
  layouts, drawing it on rows that it places itself (`_Script`), as the drawing
  step holds its rows to the host's, which its pinned gaps would part; and
  `lowering_requests.py` left it out, as it lowers in no Python layout, 16
  layouts on their PDKs after the inverter's port, which its three counting
  tests held, until step 7 of stick_blocks.md removed the corpus with the
  pictures' comparisons.
- **The size variants' golden keeps its 22 drawn entries byte for byte; its 20
  failures name the script's places:** the 12 conflicts in the same words, each
  thing's name followed by its place and the script's lines after them; the 4
  rows' errors in the same words at the row's word, `double_tail.stk.star`,
  where the Python's named `double_tail_layout.py`; and the 4 of the precharge's
  clk gates, which the Python refused as "clk_precharge: expected one contact",
  refused by the script's `fail` in its words, with the count that the rows
  place ("... but the rows place 2"). golden.py's `failed` keeps a script's
  row's source, `x.stk.star:35`, which has no column, without its line, as it
  keeps a place of a line and a column, so that a comment above the rows changes
  no golden; every layout action, whose program it is, reran once, drawing the
  same, and no other golden changed.
- **The inspection's `--layout=procedural`** draws the block's script through
  `ScriptLayout.drawn`, at the block's parameters, given the script, the
  descriptor set and the host by its BUILD.
- **The tables** are the variant's but for the block's name and its
  `unsimulated` reason, which names the procedural layouts' example where it
  named the authored routing API's.

### Ledare's tests

| Test | What of `Design` | Becomes |
| -- | -- | -- |
| routing/authoring_test.py | every method, the graph and its lowering | the host's fixtures for the words; graphs in textproto for the lowering's cases |
| routing/native_access_test.py | collectors lowered on native metal that the test draws | graphs in textproto for the lowering's cases; the host's fixtures for the words |
| routing/assistance_test.py, assistance_case.py | `MatchedNets.terminals` | the host's `matched_nets` fixtures; `MatchedNets` itself stays for the inspection; the specimen's graph, which the inspection's and the checks' tests lower, in textproto |
| lowering/capacitor_edges_test.py, lowering/site_bounds_test.py | graphs for the lowering | graphs in textproto |
| lint/purity_test.py | `Design` in a fixture's text | another public name |
| framework_tests' `double_tail_authored_test` | the routing's graph | the host's graph (6b) |

As built (7):

- **authoring_test.py goes at step 7, not step 8:** its lowering's cases are
  routing/lowered_graphs_test.py's, on graphs in textproto (routing/testdata/),
  and its words' the host's fixtures, so nothing of it stays for step 8 to
  delete. What it tested of `Design` alone, which no script can state, goes with
  it: the generated Python's replay (`Routing.python()`), `Path` and `Leg`,
  whose leg a handle keeps through an insertion and whose open end `half_turn`
  asks for, a `Group` nested in one, a handle of another `Design`, and an
  image's `about` read back. A script writes its segments one by one, an image
  takes a list and an image of one (`image_of_image`), and one run has one
  graph.
- **A graph in textproto is the message that `Design` wrote, byte for byte,**
  read by graph_messages.py's `graph_of_message` (routing/graph_texts.py), and
  each of the host's fixtures that takes a construction's case writes the graph
  that `Design` writes of it on the fixture's names, byte for byte but a
  spacing's name and label, which the host gives as its text (As built (3c)).
- **The specimen of assistance_case.py keeps its graph in textproto,** of either
  net of each pair, which the inspection's test and the specimen's DRC and LVS
  lower, as `Design` wrote it with its terminals selected explicitly or by
  `MatchedNets.terminals`, the same graph; a script's selection is
  `matched_nets_terminals`, which selects the outputs by `matched_nets` and the
  inputs by their names, as the fixtures' circuit's mirror parasitics select the
  outputs alone. Its orders from the bottom up are orders from the top down,
  items reversed (`above`), as step 6a writes the double tail's.
- **routing/native_access_test.py's collectors are graphs in textproto
  (routing/testdata/native\_\*.txtpb), not scripts drawn through
  `ScriptLayout`,** as its lowering's cases are of no rows: they lower on native
  metal that the test draws by hand, move another net's metal under them,
  compare the graph with one of explicit orders and one reversed, and read what
  the lowering drew of each thing (`DrawnGraph`), which neither a script on the
  fixture block's rows nor `ScriptLayout`'s finished layout gives. Its
  constructions' cases are the host's fixtures (`collect_*`,
  `image_collector_*`); `Bundle.middle` and `.only` go with `Design`.

The eight tests of the pictures that build a `Design` for a comparison
(routing/pictures/\*\_test.py) and the pictures' expansion
(routing/pictures/expansion.py, 4,524 lines), which builds its graph through
`Design`, take what they use of authoring.py from the pictures' package, where
step 8 moves it, private, and go with the pictures at stick_blocks.md's step 7
(the user's decision 10).

### What stays of the routing's Python

`Design` takes with it only what is its alone: authoring.py, and
`MatchedNets.terminals` and `TerminalPair`. The rest isn't `Design`'s:
graph_messages.py is the drawing step's (diagram.py's `graph_of_message`) and
the lowering's caller's (lowered.py, lowering/messages.py); orders.py is
lowered.py's and the lowering's Python; transforms.py is graph_messages.py's and
the pictures'; pins.py is the pictures' derived gaps' and the lowering's tests';
renaming.py is the pictures' tests' and the double tail's; `MatchedNets` is the
inspection's. Each goes when its last user does: the drawing step's Python, or
the pictures.

### As built (8)

- **The pictures' private builder, `ledare/layout/routing/pictures/_design.py`
  (842 lines), is authoring.py moved, less what neither the expansion nor the
  eight tests use:** `Routing.python()`, `Path` with `Design.path` and the `Leg`
  alias (graph.py's `Leg` stays, segment_cases' and the lowering's tests'),
  `Design.half_turn`, `Derived.counterpart`, and `Bundle.middle` and `.only`. It
  keeps `group` and `transform`, which the expansion doesn't call, for
  `track_landings_test`'s image of a landing on a track, which calls them,
  rather than rewriting a test that goes with the pictures. The expansion
  imports it in place of authoring.py, and its `_members` lost the branch for a
  `Path`, which it never made; the eight tests changed their imports alone. The
  pictures' library holds it; the purity check refuses it to block code, a path
  below the package. Every picture golden and test is unchanged.
- **`ledare.layout.routing` exports the lowering and `MatchedNets` alone:**
  `lower`, `objects_of`, `DrawnGraph`, `Lack`, `Unproven`, `ConstraintError`,
  `UnspecifiedGeometry` and `Object`. `MatchedNets` lost `terminals`,
  `TerminalPair`, and the schematic and fingerprint that only `terminals` read;
  the inspection reads its pair and images, as before.
- **The purity allowlist admits `ledare.layout.routing.pictures` alone**
  (purity.py's `PUBLIC_PACKAGES`), and the exception for the routing's `Path`
  went with it; its test refuses the routing package, its modules and the
  pictures' private builder.
- **The ports' Python and their parity tests went:**
  voltage_divider_authored_layout.py (281 lines),
  voltage_divider_procedural_parity_test.py (183),
  double_tail_authored_layout.py (708) and the block's
  double_tail_procedural_test.py (299), with their targets. Each held the
  script's outputs to the Python's: the graph byte for byte, the rows'
  declarations but for their sources, the statements in their order and the rows
  placed, the divider's at its two targets on each PDK, the double tail's at 51
  cases, of which the Python refused 8, as the host did. The scripts are the
  blocks' only layouts now, which their goldens, DRC, LVS, sign-off and specs
  hold, and the double tail's size variants' golden holds the host's refusals in
  its failures, at the script's places. The parity tests' check that each row's
  source names the script's line goes with them, as the host's own test holds it
  (rows_tests.rs, `each_rows_source_is_the_scripts_file_and_its_words_line`).
  What the double tail's held beyond the Python stays: at the block's parameters
  on each PDK, the host's run in the test's process (`ScriptLayout.written`)
  writes what the block's `LedareScriptLayout` actions wrote, byte for byte, its
  four outputs, now `double_tail_procedural_layout_test`'s
  `test_writes_in_its_process_what_its_actions_wrote`. That test reads the
  actions' outputs through `script_layout.Outputs.read`, so no block's package
  reads Stick's `expansion_py_pb2`, whose visibility entries for the two blocks
  went.
- **The guides and decisions** that named `Design` as current say that it is
  deleted: docs/routing.md opened with it, its `MatchedNets` section showed the
  query alone, and its links to the deleted files went; layout.md's table lost
  its row, and layout_coverage.md, pictures.md, concepts.md, decisions.md,
  blocks.md, AGENTS.md's table and authored_routing.md's entries that
  [What it changes of the decisions](#what-it-changes-of-the-decisions) names
  for this step name a script's words. The rest of docs/routing.md's account of
  `Design`, and the name "authored routing", are step 9's.

### As built (9a)

- **The names:** the five blocks' schematic scripts, `cdac.schi.star` and the
  others, the two procedural layouts, `double_tail.stk.star` and
  `voltage_divider.stk.star`, the fixture blocks' scripts (`ledare/tests/`;
  `drawn_layout.star` became `drawn.stk.star`, its block's name), and the hosts'
  fixtures, `fixtures/*.schi.star` and `fixtures/*.stk.star`, and Stick's
  comparisons' scripts, moved with `git mv`. The tests' own names of a script
  that no file holds follow their host, `test.schi.star` and `test.stk.star`,
  but for the shared host's, `procedural_host`'s, which runs either dialect and
  keeps `test.star`.
- **The build:** script.bzl's kinds are `.schi` and `.schi.star`, and
  `ledare_block`'s `layout` takes `.stk` or `.stk.star`; each refuses a bare
  `.star`, saying that a script names its dialect, and the other dialect's
  extension, saying which attribute takes it.
- **The names that a file's name gives:** the module's, which the schematic host
  takes of the file's name without `.schi.star` (host.rs), the generated
  module's file and its module, `blocks.cdac.cdac` (script.bzl,
  generated_module.py; `Path.suffix` sees `.star` alone), so every circuit, net
  image and cell is the same bytes, as `cmp` of the five blocks' circuits and
  the two procedural blocks' layouts before and after held, and the lowering's
  program too, whose sources the MR doesn't touch. What names the file changed
  with it alone: the rows' sources in the host's declarations, the generated
  modules' docstrings, the hosts' fixtures' goldens, and the double tail's size
  variants' golden, whose failures' words name the script.

### As built (9b)

- **The names:** docs/decisions/authored_routing.md is
  docs/decisions/routing.md, the routing IR and its clients, its sections
  "Routing on placed terminals" (the principles, "Authored routing" less what
  was `Design`'s), "Native rows and frames", "The lowering", "Routing
  statements", "Routing pictures", "Stick diagrams" and "Procedural layouts",
  into which "Adoption and assistance" folded, its assistance `matched_nets` and
  the inspection. docs/routing.md is docs/lowering.md, the lowering for every
  client, its account of `Design` gone, as docs/procedural_layouts.md is the
  guide to a construction in code; its "Native transistor rows" joined
  layout.md's "Rows". "Authored routing" as the kind of a layout is the client's
  name, a picture's, a diagram's or a script's; the principle, routing authored
  on placed terminals, keeps its words.
- **Every link and mention followed,** in the docs, AGENTS.md's table, the
  finished proposals' citations, and the Python, `.bzl`, BUILD, proto,
  textproto, Rust and C++ comments, the Rust and C++ ones with each file's line
  count kept, so that the lowering's program and every Rust binary are the same
  bytes. Four files of the `_core` extension's crates keep their citations of
  decisions/authored_routing.md, core_extension.rs, end_pads.rs, rows/facing.rs
  and tech.rs: the extension's build isn't byte-reproducible, and every drawing
  loads it, so an edit of them draws every layout again.

### As built (10)

- **The decisions and guides:** concepts.md's "Layout" says what the layout IR
  is and the kinds of a block's layout over it, Python's direct drawing among
  them, and its table of a block's parts names the part "Layout"; decisions.md's
  generated module is a schematic's, and a procedural layout complements
  diagrams where they can't state a construction; layout.md opens with the three
  kinds, of which a Python layout alone mixes `Layout`'s ways to draw, and
  writing_a_block.md's "Layout" and "BUILD" name procedural layouts; and
  lowering.md's examples, blocks.md's voltage divider's entry and its default
  layout's rejected alternatives, and layout_library.md's two mentions call the
  ported constructions procedural layouts, not authored constructions.
  routing.md's specimen of assistance no longer claims an equivalence of
  explicit and assisted construction, which went with `Design` at step 7, and
  its first entry of procedural layouts leaves a layer open by a diagram's
  `leave_open` too, not by Python's alone. Every other entry that
  [What it changes of the decisions](#what-it-changes-of-the-decisions) names
  was edited at its step, as the MR's description lists entry by entry.
- **The proposal is in proposals/done/,** and its citations follow, but in the
  sources whose edit would draw layouts again
  ([What stays open](#what-stays-open)): every Rust binary, cdylib and extension
  is the same bytes, and no layout's drawing ran again.

## The rename

- **What it names.** "Authored routing" names two things today: the principle,
  that routing is authored on placed terminals, chosen rather than found, which
  pictures, diagrams and scripts all follow; and the Python API. The principle
  keeps its words, a verb; the API goes at step 8, and "procedural layout" names
  what replaces it.
- **docs/decisions/authored_routing.md** becomes `docs/decisions/routing.md`:
  the routing IR and its clients. Its sections: "Routing on placed terminals",
  the principles, today's "Authored routing" less what was `Design`'s; "Native
  rows and frames"; "The lowering"; "Routing statements"; "Routing pictures",
  until they go; "Stick diagrams"; and "Procedural layouts", step 4's, into
  which "Adoption and assistance" folds what stays of it (`matched_nets` is the
  assistance now).
- **docs/routing.md** goes: its account of `Design` becomes
  `docs/procedural_layouts.md`, written at step 4, and what it says of the
  lowering for every client, "Wire widths", "Single cuts", "The lowering's
  choices and their statements", "Lowering boundary and limits" and "Lowering a
  request", becomes `docs/lowering.md`, which each client's guide links; its
  "Native transistor rows" joins layout.md's "Rows".
- **The blocks' names:** the split blocks are named for the kind from the start,
  `double_tail_procedural`, `voltage_divider_procedural` and
  `voltage_divider_units2_2_procedural` (the user's decision 8), so nothing of
  theirs is renamed here.
- **The `Expanded`:** a script writes Stick's message, `ledare.stick.Expanded`,
  until a move to a neutral package and name, an MR of its own, never one that
  changes what the graph's parity compares, so that a difference is never a
  rename's and a port's at once (the user's decision 13).
- **Its reach:** `authored_routing` is named in 169 files, 499 times, 55 of them
  Rust sources, 42 the lowering's, and `docs/routing.md` linked from 64 files.
  The links and Markdown move in one MR, with the Python, `.bzl`, BUILD and
  proto comments; the Rust comments keep their lines, so that the lowering's
  program, which every layout's drawing reads, stays the same bytes, which the
  MR checks, and otherwise reruns every drawing once.

## Acceptance

- **A port's drawing is unchanged:** each ported layout's goldens are those of
  its preparatory MR, byte for byte, in every declared variant on each PDK; its
  DRC, LVS, sign-off and spec pass with the same shortfalls; its tests pass.
- **Its graph is the Python's:** the host's `Expanded.graph` equals
  `graph_messages.message_of(routing.graph())` of the Python after its
  preparatory MR, byte for byte, at every declared variant and, for the double
  tail, at each of its size variants whose rows place; and the rows'
  declarations and the statements are the Python's, but for the rows' sources,
  the script's lines. Not today's Python, for the divider, whose units move onto
  a row at 5a, and for the double tail's two changes at 6a, each said where it
  is made.
- **The choices by the sizes:** the double tail's variants check passes on the
  script, each variant taking its branches, and its size variants' golden keeps
  every drawn entry, its failures' words naming the script's places
  ([How the size variants hold the choices](#how-the-size-variants-hold-the-choices)).
- **No Python of the block's:** after 5b and 6b, `bazel aquery` of a script
  block's `LedareScriptLayout` actions shows no Python interpreter among their
  inputs; the drawing step's is the framework's, shared with a diagram's.

## Risks

- **A script's block can't leave a layer open for a parent's routing.** A block
  carries its own fill on every layer that its PDK fills, m3 and m4 among them
  on sky130A, and a script draws nothing directly, so it has no
  `Layout.leave_open`; a Python parent whose `connect` crosses such a child
  there fails `finish`, as step 4's review reproduced, which is why the
  fixture's parent is on gf180mcuD alone. A port whose block has a parent that
  routes over it checks that composition on each of the parent's PDKs before it
  splits the block; where it fails, the parent routes otherwise, or the block's
  layout stays Python's until a level that draws directly can leave a layer open
  (the user's decision 1). Since built: a script's `leave_open`, Stick's word
  (commit 2aab208a0), which the fixture's script states on sky130A, its parent
  on both PDKs.
- **The preparatory MRs' goldens.** 5a's change, which a level-2 port can't
  avoid; 6a's matched gates, the two feedback-gate pairs each in the other
  order. The lowering's tie rules make a moved tie possible, and its MR reviews
  it before the port.
- **The image's traversal.** `Design`'s order of an image's copies follows
  `contents`, a pre-order with each thing once, through ends, `at`s, envelopes
  and contacts: the host ports it rule for rule, and the parity test holds it on
  the double tail's five images at every variant.
- **The derivation's and the statements' check's moves.** One implementation
  each after 2a and 2b, which every golden and `Layout.state`'s tests hold;
  `circuit.intents`' four functions, `matched_members`, `resistance_critical`,
  `enclosed_as_matched` and `asking`, stay in both languages for sign-off, held
  by the circuit's parity test. The statements' check is about 480 lines of
  Python with its helpers, the larger of the two; its MR may split, the checks
  against the circuit and the rows, then those against the other statements.
- **`Design` and the pictures.** The pictures' expansion builds its graph
  through `Design` until stick_blocks.md's step 7 removes it, so what it uses of
  authoring.py lives on in the pictures' package, private, after step 8, and
  goes only at that step (the user's decision 10).
- **A block's schematic shared.** The split blocks name their sibling's
  schematic. Settled at 5b: the divider's procedural block names the divider's
  file, `schematic = "voltage_divider.schi.star"`, as two blocks of one package
  may (schematic_format.md, "The BUILD"), and the low-offset OTA does, so no
  check refused it.
- **The rename's reach,** above.

## What stays open

Not designed here, each for a change of its own:

- **Old citations in sources whose edit would draw layouts again,** in `_core`'s
  crates and the extensions' sources (9b, 10), were updated after the proposal,
  with the dead code that the ports left, so that every drawing ran again once
  and every cell stayed the same bytes (commit 7fcc3a5c5).
- **A script's `leave_open`,** which a parent's `connect` over a script's child
  on sky130A needs, was built after the proposal, Stick's word (commit
  2aab208a0; [Risks](#risks), the first).
- **No bound on the counts that a word asks for.** The host bounds a script's
  steps and the depth of its calls, but `row(..., dummies = 10000)` is one step,
  and the rows' declarations take any whole number from 0, so a script that asks
  for 10,000 dummies hangs in the placement, which no bound stops.

## What it changes of the decisions

No entry is edited by this proposal; each step edits those that it changes, in
place, in the MR that changes what the entry governs (AGENTS.md, "Recording
decisions").

- Step 2a:
  - [decisions/rows.md](../../internal/decisions/rows.md#rows), "The rows'
    placement is a package of its own, its stages modules of the Rust library,
    ...": its "What stays Python's" loses inputs.py's logic, whose derivation
    and pairs' check are `rows_inputs_rust`'s, leaving the wrappers that
    `Layout` calls; and its rejected alternative "the pairs' check in Rust"
    goes, as its reason, the circuit's symmetry in one language, has lapsed: the
    procedural schematics' step 7c put it in both, held by the circuit's parity
    test. "Native placement's problems are plain data, which `DeclarationError`
    renders." (the Rust renders them, which `DeclarationError` calls). "A row's
    declaration records the line of code that made it." (a passive row's too).
  - [decisions/layout_library.md](../../internal/decisions/layout_library.md#the-layout-library),
    "The layout's geometric core moves to Rust in stages, ..." (the rows' inputs
    and their problems' words are further stages, and the rows' checks' problems
    are rendered in Rust), and "A ported piece's Python holds its Rust value and
    keeps its API, ...", where it says what rows/inputs.py gathers.
  - [decisions/schematics.md](../../internal/decisions/schematics.md#circuits-and-drawings),
    "The circuit's library is Python's and Rust's: the crates `circuit` and
    `pdk_classes` copy what a script's finish calls of it, ...": the copies
    reach what the layout's placement calls too, `circuit::intents`'
    `matched_members`, `resistance_critical`, `enclosed_as_matched` and
    `asking`, which the parity's cases hold.
- Step 2b: layout_library.md's "The layout's geometric core moves to Rust in
  stages, ..." (`Layout.state`'s check is a stage of it), and "A ported piece's
  Python holds its Rust value and keeps its API, ..." (the check reads its
  statements through `statements::Given`, Python's own answers of them, and
  every check against the others of the call reads their typed records).
- Step 2c:
  [decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams), "A
  block's stick diagram is drawn by a chain of build actions, ...": the rows
  step runs a Rust program, and its rejected alternative's reason that "the
  rows' placement are Python's" goes.
- Step 3: schematics.md's "The circuit's library is Python's and Rust's, ..."
  (`circuit::electrical` copies `covers` for `matched_nets`);
  [decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams),
  "The expansion names what it makes of the graph ..." (`Origin.callers`, 3a)
  and "Stick's expansion depends on its front end, never the reverse, ..." (the
  host sees the expansion's message and the text's crate, never its code, 3a).
- Step 4:
  - [decisions.md](../../internal/decisions.md): "Python for block code, but a
    schematic in code is a Starlark script, ..." (a layout in code is a script
    too); "Strict scope, enforced by the build" (a script's purity is its
    host's); "Protobuf for Ledare's own data formats" (a layout script is no
    protobuf); "Routing is authored on placed terminals, ..." (a block's layout
    is a diagram, a script or Python; a procedural layout complements diagrams
    where Python did).
  - [decisions/blocks.md](../../internal/decisions/blocks.md#all-blocks): those
    four's entries; "A block's layout is its stick diagram or Python, never
    both: ..." (or its script, `layout_script`); "A block's layout code is apart
    from its other code, ..." (a script's block has no layout code, as a
    diagram's); "A block's default layout is a routing picture wherever pictures
    can draw it; authored routing is a complement, kept as examples." (the
    complement, where a diagram can't state a construction, is a procedural
    layout).
  - [decisions/routing.md](../../internal/decisions/routing.md#routing-on-placed-terminals):
    "Routing is authored on placed terminals, ..." (a script names the things
    that layout Python named); a new section, "Procedural layouts"; "A tool that
    draws a diagram block ..." and "What fails in a diagram is reported at the
    diagram's places, ..." (a script's alike, `located` rendering callers).
  - [decisions/rows.md](../../internal/decisions/rows.md#rows), "Blocks write
    their rows in Python." (a script writes them with Stick's words, as a
    diagram does), as scripts are supported from this step.
- Step 5a: blocks.md's "A block's default layout is a routing picture ..." (the
  divider's example is on a row of resistors, no longer "without rows") and
  [Voltage divider](../../internal/decisions/blocks.md#voltage-divider), "The
  voltage divider's layout is its picture, ...; its authored construction stays
  beside it, ..." (its construction places its units on a row, not by
  `Layout.resistors`).
- Steps 5b and 6b: those two entries, and
  [StrongARM and double tail](../../internal/decisions/blocks.md#strongarm-and-double-tail),
  "The double tail keeps its authored construction beside its picture, ...":
  each example a block of its own whose layout is a script, no longer "beside"
  its block's pictures, the default layout's entry rejecting no longer "one
  style per block" (a block's layout is one, stick_blocks.md, Decided, 7 and 8),
  and the double tail's rejected alternative "a `ledare_block` of its own" gone;
  and stick_blocks.md, in the MR that splits a block, its Decided 8 and its step
  5, which then neither repeat the split nor keep the construction on
  `layout_py` (the user's decision 14).
- Step 8:
  [decisions/routing.md](../../internal/decisions/routing.md#routing-on-placed-terminals),
  "Allow block authors to import the public routing package." (removed, with the
  allowlist's admission) and "Block code imports the pictures package as it
  imports the routing package." (the pictures alone, until they go);
  [Routing statements](../../internal/decisions/routing.md#routing-statements),
  "Export a native terminal as a port without a wire." and "An authored
  transform frees any axis that it reflects." (`export` and `image`);
  [Adoption and assistance](../../internal/decisions/routing.md#procedural-layouts),
  "Keep intent assistance optional and bound to the authoring context."
  (`matched_nets`).
- Step 9: the file's name and its sections, AGENTS.md's table, and every link.
- Step 10: [concepts.md](../../concepts.md), "Layout"; decisions.md's entries
  that steps 4 and 8 left.

## Not chosen

- **Two scripts, or a script with two entry points,** the rows and the routing
  apart, so that a routing's edit places no rows: the user's decision 2; and the
  placement costs milliseconds ([The placement](#the-placement)).
- **The script calling the lowering,** or reading its result: the user's
  decision 3; a lowering is a CP-SAT solve, which an action of its own caches.
- **Placement found lazily,** the rows placed where a word first reads them: the
  call is where the placement's errors stand and what a reader looks for.
- **Things by their names, strings,** as a schematic's nets: a misspelt name
  would be a second thing until the lowering refused it unmet, and a composite's
  parts names built from its own; a net is a string because a bench, a spec and
  an intent name it, and a thing of the routing is named by the script alone.
- **Stick's words for the routing too,** tracks, columns and joins: a script's
  things are the IR's; a track's run with its joins is Stick's abstraction,
  which its expansion compiles, and a block that wants it writes a diagram.
- **`Design`'s `pin` and `wire`:** Stick's `pin` makes a pin of a net and its
  `wire` is a track's run, which a shared vocabulary can't let mean otherwise.
- **`order(name, direction, items)`:** Stick's `left_of` and `above` say it,
  `"bottom_to_top"` being `above` reversed.
- **`struct`, or a record word of the host's:** a dict does it, and a second way
  to group values would differ from the schematic's dialect.
- **`path`, `half_turn` and `group` as words:** a function of the script's, an
  `image` of `"half_turn"`, a list; none of the ports uses the first two.
- **`obstacle(name)` of any name:** the objects are the placed rows', and
  `bound` names them by their rows.
- **The host's own derivation of the request,** beside Python's: two to keep
  alike, which the drawing step's comparison would find apart only in a build.
- **A statement checked alone at its call** (`statements::checked`), the
  layout's refusals left to the drawing step: an unknown net would fail in the
  drawing action, at no place of the script's; and a copy of `_state_problem` in
  the host would be a second check to keep alike with Python's.
- **`turned` on a capacitor row taken, as Stick's front end takes it:** the
  placement has no turning, and an option whose effect disappears is worse than
  a refusal.
- **A source on passive rows found by the host alone,** from a problem's path to
  the row word's span: the rows' refusals of a passive row carry no path today,
  and a source on the declaration serves Python's and Stick's errors too.
- **The divider kept on `Layout.resistors`,** through a passive word: that is
  Python's direct drawing (the user's decision 11).
- **A message of the script's own** for the IR: the drawing step reads an
  `Expanded`, which holds what a script writes.
- **The host on Stick's expansion crate,** for its text: it would carry the
  front end, Ruff's parser among it, into a layout script's program.
- **A generated Python module,** as a schematic script's: no Python imports a
  layout's construction; a tool draws a script from its reference, as a diagram.
- **`Design` kept as a front end beside scripts:** the user's decision 5.
- **`load`,** for a function that two scripts share: neither port needs one.

## The user's decisions

Of 2026-11-19, but the sixteenth and the seventeenth, of 2026-11-20. The first
seven set the proposal's scope and form before it was written; the eight after
them settle the questions that it left open, each as it recommended, after the
independent commit fb1088c9e; the sixteenth settles what the independent review
of Commit ad9a2ea68, step 2b, found; the seventeenth names the scripts' files,
step 9a.

01. **Level 2 only:** procedural layouts that write the layout IR. Children,
    passives drawn directly and direct drawing such as `leave_open` stay
    Python's direct drawing (`layout_py`), as sign-off handles today only what
    the lowering can draw, and no Starlark dialect is planned for them (the
    user's direction of 2026-11-20).
02. **One script, one file.** It declares its rows, calls the rows' placement in
    the middle, reads the placed rows, and states its routes; two entry points,
    or two files, were judged heavy-handed. The placement is the Rust library's
    call on messages, `rows::place(&PlaceRequest) -> PlaceResult`
    (`//ledare/layout/rows:rows_rust`, `messages.rs`), which the host links; a
    word, `place_rows`, gives the placed rows as a value, as `child("dac")`
    gives a built circuit to a schematic script.
03. **The lowering is invoked later,** as a build action of its own, as Stick's
    chain invokes it: the script writes the IR and never lowers or reads a
    lowered result. Neither layout needs one: each calls `lower` once, on its
    whole graph, and applies what it drew; only their tests and the double
    tail's inspection read the lowering's result, the rows placed again and the
    drawn graph, which they read from the layout's outputs, or from
    `ScriptLayout`'s drawing, after the port.
04. **Shared words:** wherever a procedural layout and a stick diagram say the
    same thing, they share words and write the same IR.
05. **`Design` goes:** the two layouts become scripts, Ledare's tests that use
    it move to scripts or to graphs as textproto, and the authoring Python is
    deleted, not kept as a second copy.
06. **"Procedural layout"** names this kind, in place of "authored routing".
07. **Starlark,** with the schematic scripts' conventions: `p()` read through
    the shared front end's code, errors at their places, the bounds, no `load`,
    no PDK object beyond what the host gives, and Buildifier's formatting.
08. **The split blocks are named for the kind from the start:**
    `double_tail_procedural`, `voltage_divider_procedural` and
    `voltage_divider_units2_2_procedural`. A split makes the blocks anyway, so
    their targets, golden files and tables are named once, and `*_authored`
    named the API that goes.
09. **A script's block states its single cuts in its parameters for the first
    ports,** which the host states as a layout generator states a Python
    layout's. It keeps the variants' exceptions as they are, their reasons
    beside their figures, and keeps the language's port apart from a change of
    policy. Two cuts' orientation and a pad's side are no exceptions, and the
    lowering's contract asks that each can be stated, so a script states them,
    `cuts = "two_x"` or `"two_y"` and `side`.
10. **What the pictures' expansion uses of authoring.py moves into the pictures'
    package, private, and is deleted with the pictures.** The eight tests of the
    pictures that compare with a `Design` take it from there, and its deletion
    depends on stick_blocks.md's step 7, which removes the pictures. No public
    `Design` stays and no second copy is kept, and no code that is going is
    rewritten onto graph messages.
11. **The divider's move onto a row of resistors, step 5a, is a drawing change
    of its own,** whose acceptance DRC, LVS, a parent's connections, the area
    and the suites decide. Level 2 can't draw `Layout.resistors`, a passive
    drawn directly, and the move changes the row's centring, its native records
    and objects, and on sky130A a head's width, so it is judged as a drawing,
    not held to the old goldens.
12. **Stick's rows step runs in Rust, step 2c, in this proposal.** It then runs
    no Python, by the derivation that the host links, so that a diagram's and a
    script's rows are placed by one program.
13. **A script writes Stick's `Expanded` now.** The drawing step reads it
    already. A move of the message to a neutral package and name is an MR of its
    own, never one that changes what the graph's parity compares, so that a
    difference is never a rename's and a port's at once; and its text's writer
    is extracted early, at step 3a, so that step 3 tests the host's outputs
    alone.
14. **Whichever proposal's port reaches the divider or the double tail first
    splits the block,** this one's or stick_blocks.md's, so that neither waits
    for the other; and its MR updates stick_blocks.md at once, its Decided 8 and
    its step 5, so that it neither splits the block again nor keeps the
    construction on `layout_py`, Python's alone, against what this proposal
    builds.
15. **`segment` and `terminal`** for `Design`'s `wire` and `pin`, so that
    Stick's `wire`, a track's run with its joins, and its `pin`, which makes a
    pin of a net, keep their meanings across the vocabulary that the two formats
    share.
16. **`Layout.state`'s check defines its semantics, on plain values,** as the
    one implementation, rather than reproducing Python's dynamic semantics: the
    statements' classes are used as they are, with no subclassing, and names are
    plain `str`; a statement of another class, or with a str of a subclass of
    `str`, is refused.
17. **Each script's name says its dialect:** a schematic script is
    `<block>.schi.star`, a procedural layout `<block>.stk.star`, so that a
    reader, an editor or an agent can tell which host runs a file. The double
    extension pairs each by role and keeps `.star` last for every tool: a
    `.schi.star` gives a block what a `.schi` gives it, its circuit and its
    intents, as a netlist with no drawing; a `.stk.star` writes what a diagram's
    expansion writes, the layout IR, and is no diagram.
