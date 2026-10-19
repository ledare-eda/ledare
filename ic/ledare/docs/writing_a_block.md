# Writing a block

A walkthrough of the files of a block, using the inverter in
[ic/blocks/inverter](../../blocks/inverter) as the example. Read
[concepts.md](concepts.md) first.

```text
ic/blocks/inverter/
  BUILD.bazel             how to build and test it
  README.md               what it is
  inverter.proto          the type of its parameters
  inverter.py             schematic generator
  inverter_layout.py      layout generator
  inverter_layout_golden.textproto
                          hashes of what the layout generator draws
  inverter_bench.py       measurements
  inverter_spec.py        requirements
  params/sky130A.textproto
  params/gf180mcuD.textproto
```

## Parameters

The parameters are a proto message, so parameter files are type checked:

```proto
edition = "2023";

message InverterParams {
  ledare.Length wn = 1 [features.field_presence = LEGACY_REQUIRED];
  ledare.Length wp = 2 [features.field_presence = LEGACY_REQUIRED];
  ledare.Length l = 3 [features.field_presence = LEGACY_REQUIRED];
}
```

Parameter protos use protobuf editions rather than proto3, so that fields can be
required (a parameter file without them is an error) or have defaults
(`int32 fingers = 3 [default = 1];`). In proto3 an unset number reads as 0.

Use `ledare.Length` and the other unit messages of
`ic/ledare/units.proto` for physical values, and `ledare.MosfetSize`
(`ic/ledare/parameters.proto`) for transistor sizes. There is one
parameter file per supported PDK:

```text
# proto-file: ic/blocks/inverter/inverter.proto
# proto-message: ic.blocks.inverter.InverterParams

wn { um: 0.84 }
wp { um: 2.1 }
l { um: 0.15 }
```

## Schematic generator

A drawing for the topology, and a function that returns the parts placed in it:

```python
@schematic(
    params=InverterParams,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
    drawing="""
               [vdd]
                |
                s
          *---gMPb---[vdd]
          |     d
   [a]----*     *----[y]
          |     d
          *---gMNb---[vss]
                s
                |
               [vss]
""",
)
def inverter(p: InverterParams, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    return {"MP": core.pmos(w=p.wp, l=p.l), "MN": core.nmos(w=p.wn, l=p.l)}
```

* The drawing syntax is in [schematic_syntax.md](schematic_syntax.md). Ports
  are labeled nets.
* Devices come from a device class (`core`, `thick_oxide`) rather than a PDK
  cell, so the generator works on every PDK. `w` is the total width; `fingers`
  splits it into fingers, and `multiplier` puts that many copies in
  parallel. Layouts draw all the fingers of all the copies in a row, sharing
  source and drain diffusion, and netlists give the transistors the junction
  capacitance of that diffusion. The PDK checks minimum sizes and the grid.
* Other blocks are parts too: place the result of calling another generator,
  and connect its ports by name (in a drawing, with a pin list such as
  `X1(a y vdd vss)`).
* Use a drawing when its arrangement and wires help a reader follow the
  topology. If every pin only connects to a named net, including bracketed
  pins, write the connections in Python with `Netlist.add` or
  `Netlist.place`: an aligned list of net labels adds no topology.
* For structure that follows from parameters (arrays, chains), or wiring
  that only connects pins to named nets, write the generator as code with
  `@generator` and a `Netlist`; see
  [ic/blocks/voltage_divider](../../blocks/voltage_divider). If the ports
  follow from the parameters too, give `ports` a function of them, as
  [ic/blocks/cdac](../../blocks/cdac) does for its bits.
* Generators are pure functions: the framework caches them and checks that
  they are deterministic.
* A symmetric block (a differential pair, a comparator) declares which parts
  are each other's mirror image: `symmetric=[("M1", "M2"), ...]` in
  `@schematic`, or `netlist.symmetric("M1", "M2")`. The pairs must be a
  symmetry of the circuit (each net gets one mirror image, paired parts have
  the same size), and after layout the mirror images of nets must have the
  same parasitics; see `ic/blocks/strongarm/strongarm.py`. A block that
  isn't symmetric, but whose layout mirrors pairs to match them, declares
  them as mirrored pairs: `mirrored=[("M1", "M2"), ...]`, or
  `netlist.mirrored("M1", "M2")`. They must be alike too, and in no symmetry
  of the circuit with resistors, capacitors or blocks around them, such as a
  differential pair's loads (validation names the symmetric pairs to declare
  instead); after layout, the nets that they give a mirror image must have
  the same parasitics as it; see `ic/blocks/ota/ota.py`, whose
  current-mirror load has its diode on one side, so that its output has no
  mirror image, but its inputs do. A row's axis (`"M1 | M2"`) must
  mirror both kinds of pairs, and the schematic must declare every pair
  that the rows mirror: as symmetric pairs if they are a symmetry of the
  circuit, with those of parts drawn elsewhere that the symmetry needs, and
  otherwise as mirrored pairs (the error says which, and names them).
* Parts that must match, and how well, are matched groups:
  `matching={("M1", "M2"): "precise", ("M6", "M5"): "minimal"}` in
  `@schematic`, or `netlist.match("M1", "M2", level="precise")`. A group
  is two or more parts of one kind and one unit (MOSFETs of one polarity,
  cell, finger width and length; resistors or capacitors of one cell and
  size; instances of one module), so members of different multipliers or
  numbers of fingers state a ratio, as a current mirror's do; and a level,
  minimal, moderate or precise, chosen by how much the group's mismatch
  matters to the block (see
  [Symmetry and matching](concepts.md#symmetry-and-matching) for what each
  level is for and asks of the layout). A part may be in several groups.
  Groups say nothing about which parts are mirror images, so a pair that
  the rows mirror is still declared as a pair, and may be in a group too.
  Variants of one schematic that need other levels, such as the OTA's for a
  low offset, set them in their parameters, as fields of type
  `ledare.MatchGroup.Level`, with `matching=` a function from the
  parameters to the groups that turns each field into a level with
  `level` (see `ic/blocks/ota/ota.py`); `ic/blocks/cdac/cdac.py` declares
  a group in code. The layout's matching test checks each group of
  transistors against the rules of its level that the drawn geometry
  shows (see [Checks](layout.md#checks)), and after layout, the symmetry
  test compares the members of groups of MOSFETs by those that extraction
  shows, the drops in their wiring and the coupling to their drains (see
  [BUILD](#build)); groups of resistors and capacitors aren't checked yet.
  Say in the block's README which level each group has and why, and what
  its layout meets, as the blocks' "Matching" sections do.
* A port whose parent joins it at the cell's top or bottom edge says so:
  `out("y", edge="top")`, `inp("a", edge="bottom")`. That is intent, like
  the pairs: the layout's pins must reach that edge (`finish` checks), and
  only then may a plan make them reach no further than it (see
  [Pins and the edges a parent joins](layout.md#pins-and-the-edges-a-parent-joins)).
  A port without an edge may be joined anywhere along the cell's height.
  The edge is part of the circuit, so declaring one changes the module's
  hash, and so its cell's name: a block declared with other edges is
  another module, with a cell of its own.
* Nets that a drawing doesn't label are named after a device's terminal
  (`M1.d`). Label the ones benches probe or that you will read about in
  reports.

## Bench

A bench measures the block at a condition. It builds a testbench with the
block as `DUT`, ideal sources and loads, and simulates it with
`condition.simulator`. When every pin connects directly to a named net,
use Python, keeping each part's value and connections on the same call:

```python
from ic.ledare.circuit import circuit_pb2
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import GROUND, Block, Netlist, ground


class InverterBench:
    def __init__(self, dut: Block, condition: Condition) -> None: ...

    def _bench(self, vin: parts.IdealPart, load_farads: float) -> Block:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="vdd", n=GROUND)
        netlist.add("VIN", vin, p="in", n=GROUND)
        netlist.add("DUT", self.dut, a="in", y="out", vdd="vdd", vss=GROUND)
        netlist.add("CL", parts.capacitor(load_farads), a="out", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def transfer_curve(self) -> TransferCurve:
        vdd = self.condition.vdd
        bench = self._bench(parts.vsource(0), 0)
        result = self.condition.simulator.dc(bench, "VIN", 0, vdd, vdd / 200)
        ...
```

* `Netlist.add(name, part, **nets)` connects each named pin to its net.
  Use `Netlist.place(name, part, mapping)` for a pin whose name is a Python
  keyword, such as the RC low-pass filter's `in`:
  `netlist.place("DUT", self.dut, {"in": "in", "out": "out", "vss": GROUND})`.
* Ideal elements require `Netlist(kind=circuit_pb2.Module.TESTBENCH)`.
  Finish with `netlist.build("testbench", [ground(GROUND)])`;
  `GROUND` is `"gnd"`, the simulator's ground net.
* If a bench's drawing shows topology through its wires and arrangement,
  use `testbench(drawing, parts)` instead. Its ground is the net labeled
  `[gnd]`. Choose by what the drawing communicates, as for generators.
* `Simulator` runs `op`, `dc`, `ac` and `tran`, or several analyses in one
  session with `run`. Results give voltages by net (`result.v("out")`) and
  currents through voltage sources (`result.i("VDD")`). Identical simulations
  are cached.
* Transient analyses default to trapezoidal integration. Select Gear with
  `Tran(step_s=1e-12, stop_s=50e-9, method="gear")`, or the same `method=`
  keyword on `Simulator.tran`. Each analysis selects its own method, so a
  Gear run cannot change a later default analysis in the same session.
  Choose the method and refine the internal step against the quantity
  being measured; selecting Gear alone does not establish convergence.
* To measure several operating points with one model load and mismatch
  realization, pass analyses such as `Op(sources={"VIN": 0.5})` and
  `Op(sources={"VIN": 1.0})` to one `Simulator.run`. The same `sources=`
  keyword is available on `Simulator.op`. Keys are exact top-level bench
  device names, without adding SPICE prefixes; only independent voltage and
  current sources are accepted. Values are finite DC volts or amperes.
  Mappings are copied and immutable. Updates persist for later analyses
  in that seed until overwritten; AC magnitudes and transient waveforms
  retain their definitions. Each seed reload and each separate run starts
  from the schematic source values. Write every relevant control at each
  code to make a transfer independent of the preceding code.
* Nets inside the block are saved only if a simulation probes them, by path:
  `probes=["DUT.mid"]` (or `"DUT.X1.mid"` inside a block of the block), then
  `result.v("mid", inside=["DUT"])`. The same probe works after layout: the
  extracted netlist names nets as the schematic does, and a net that wire
  resistance splits into a network is probed at one point of it.
* `ic/ledare/analysis.py` has measurement helpers: crossings, cutoff
  frequency, settling time.

For switching and multi-code measurements, the
[current-steering DAC bench](../../blocks/current_dac/current_dac_bench.py)
and its [tests](../../blocks/current_dac/current_dac_bench_test.py) give
reusable examples:

* State the receiver and driver impedances, edge times and current signs
  from the declared physical interface. The DAC's finite 100 Ω receiver
  and drivers are chosen example assumptions; they do not specify a
  receiver bandwidth. Diagnose numerical ringing with the raw-sample and
  step/method checks below. Include external driver energy separately
  when it is outside static power; a nonrecovering driver gets no
  supply-energy credit for discharge to ground.
* For recovery to a new commanded state, simulate the final DC target
  independently with the same loads and source levels. Do not use the
  transient's last sample as its own target. Check the complete loaded
  DC transfer too, so a code-dependent static error cannot disappear into
  that target.
* Retain raw samples. Check every sample after the deadline and use
  last-excursion settling (`analysis.settling_time`), with infinity when
  the waveform ends outside the band. Interpolation at one sampling time
  can conceal alternating errors.
* Refine the internal time step for the quantity being claimed: sampled
  recovery, initial band entry, fast peaks and integrated energy may need
  different resolutions. Compare integration methods at a refined step
  where damping could hide a response. State the netlist and conditions
  checked: schematic convergence does not establish convergence of a
  stiff extracted RC network. The DAC's automated refinement tests use
  schematic DUTs; its nominal extracted characterization states its own
  method and step separately.
* Keep one physical mismatch realization across all operating points of
  a transfer. Reapply all bench sources after each seed's circuit reload,
  then update them between points without resampling the devices. Check
  agreement with independent decks at the same seed, and verify that a
  different seed changes the result. Independent arrays at each code
  measure a different quantity.

## Spec

The requirements, as test methods run at each of their conditions:

```python
class InverterSpec(Spec):
    @spec(corners() * temperatures(-40, 125) * supplies(0.9, 1.1))
    def test_static_levels(self, condition: Condition) -> None:
        curve = InverterBench(self.dut, condition).transfer_curve()
        expect(curve.high, "output_high", "V").at_least(0.95 * condition.vdd)
```

* Conditions combine with `*`: `corners()`, `temperatures(...)`,
  `supplies(...)` (fractions of the nominal supply), `sweep(name, ...)` (read
  as `condition[name]`) and `monte_carlo(n)`.
* `expect(value, label, unit)` followed by `at_least`, `at_most`, `between`,
  `within` or `within_relative`; `expect_true(...)` for functional checks.
  Keep labels stable: reports track them over time.
* `self.dut`, `self.pdk` and `self.params` are the block under test, its PDK
  and its parameters, and `self.layout_size()` the size of its layout (see
  [What the block costs](#what-the-block-costs)). Limits that differ
  between PDKs go in a dict keyed by `self.pdk.name`.
* For statistics over Monte Carlo samples, declare a named measurement with
  `@spec(measurements=MonteCarlo("measure_offset", n))`, and take
  `values: MeasuredValues` as the test's second argument (see
  [Running](#running)). `evaluate(measure, condition.monte_carlo(n))`
  also remains available for callbacks within a process. Measure the effect
  of gradients across the die with `per_gradient(measure, condition)` (see
  [Gradients across the die](#gradients-across-the-die)).
* A block with matched groups of MOSFETs at moderate or above names a
  typical DC operating point, a testbench of one of its benches at the
  inputs its tests use, by overriding `operating_point`. A bench that
  builds its testbench inside the method that simulates it gets a method
  that builds it, which both call, as the current mirror's
  `CurrentMirrorBench.testbench` is for its `output_current`:

  ```python
  def operating_point(self, condition: Condition) -> Block:
      # 10 uA in and the output at half the supply, as test_mismatch
      # simulates the mirror.
      bench = CurrentMirrorBench(self.dut, condition)
      return bench.testbench(10e-6, condition.vdd / 2)
  ```

  The symmetry test simulates it at the nominal condition, with the
  schematic under test, for each device's current, and compares the drops
  in the groups' wiring at those currents. A block that has no DC
  operating point, such as a clocked comparator, leaves it out, and lists
  the drops of each such group in `known_mismatches` with why (see
  [BUILD](#build)); otherwise its symmetry test fails, as it does when the
  operating point leaves a group's members off.

### Gradients across the die

Monte Carlo mismatch is random per finger; nothing in it depends on where
a finger is. What common centroids, interdigitation and cross-coupled
quads cancel is a gradient across the die: a threshold voltage or a
current factor that changes steadily with position. A spec whose block
draws them for an offset, or whose offset a gradient across its layout
would move, measures its offset under gradients with `per_gradient`:

```python
@spec()
def test_gradient(self, condition: Condition) -> None:
    gradient = per_gradient(lambda c: self._bench(c).offset(), condition)
    budget = _GRADIENT_SHARE * _MAX_OFFSET_3SIGMA
    expect(gradient.threshold.worst, "offset_per_threshold_gradient", "m").at_most(
        budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
    )
    expect(
        gradient.current_factor.worst,
        "offset_per_current_factor_gradient",
        "V/(%/mm)",
    ).at_most(budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name])
```

`per_gradient(measure, condition)` measures at sixteen conditions, each
with a `Gradient` of threshold or current factor, of NMOS or PMOS
fingers, along x or y, both ways, about the centre of the block's cell,
and returns the measurement's change per V/m of threshold gradient (a
measurement in volts gives metres: 1 µm is 1 µV per mV/mm) and per %/mm
of current factor, for each polarity along x and along y. `worst` adds
the two polarities' worst directions. `per_gradients` does the same for
several measurements that one simulation gives, by key, such as the
mirror bank's four outputs' ratios. Neither PDK publishes a gradient, so
the size is an assumption about the process, which every spec reads from
`ic/blocks/process.py`, per PDK (10 mV/mm and 1 %/mm), so that the blocks
of one die assume one process. The limit is the spec's: the share of its
budget that it gives each gradient over the gradient assumed, a tenth of
its budget for the random offset at 3 sigma in every spec so far, said
beside it ([the blocks' table](../../blocks/README.md#gradients) lists
each block's). The measurement should be cheap and precise to well below
the effect: the OTA's offset from an operating point (`OtaBench.offset`),
not a step search. A clocked comparator has no operating point to give
it, and its step search over decisions is good to its step, 2 mV, where
a gradient moves its offset by microvolts: its bench finds the offset
from where the latch's regeneration starts instead
(`StrongArmBench.regeneration_offset`, from
`analysis.regeneration_offset`), with cycles centred on it, and a test
of the bench checks that under gradients, and with an offset 5 mV from
zero, the decisions change within a microvolt of it
(`strongarm_bench_test.py`).

The block needs a layout generator: the framework draws its layout in the
test's process and recognises its fingers (`fingers.py`), and after layout
finds each extracted device in that cell, so the test runs on both
netlists. Under a gradient the netlister writes the schematic's MOSFETs a
finger at a time at their drawn places, each with a source at its gate
for the threshold, or its instance multiplier scaled for the current
factor, and shifts the extracted netlist's fingers alike. A block
without a layout generator fails the test, saying so. Don't compare a
Monte Carlo sample under a gradient with the same sample without one:
before layout, a device of several fingers written a finger at a time
draws other random values, and so do the devices named after it.

### What the block costs

A sweep, or an agent's search, ranks variants by the spec alone, so the
spec states what the block may cost as well as what it must do: without
limits on its area and power, the biggest variants tend to win. Every
block's spec has both. Derive them, like the other limits, from where
the block is used, as its README describes it: the room that a parent
or a floorplan leaves it, what its load needs, or the current that its
design is for. Where nothing gives a budget, the limit is what the block
takes, the worst over the spec's conditions before and after layout,
with a quarter more, and its comment says so, so that a change that
needs more raises it with its reason. [The blocks'
table](../../blocks/README.md#area-and-power) lists each block's limits
and where they come from.

* **Area.** `self.layout_size()` is the size of the layout that the
  block's layout generator draws from `self.params`: its cell's bounding
  box, over every shape, pin and placed block, as a parent places it, in
  meters (`width`, `height`) and square meters (`area`). The framework
  draws it in the test's process when a test first asks, in milliseconds,
  and it is the same before and after layout, so a layout that outgrows
  its limit fails the spec test before DRC and LVS run. The StrongARM
  stands on the capacitor array's top edge, so it is no wider than the
  array's column, and no floorplan gives it more room than its cell had,
  with a quarter more (`ic/blocks/strongarm/strongarm_spec.py`):

  ```python
  @spec()
  def test_area(self, condition: Condition) -> None:
      size = self.layout_size()
      expect(size.width, "width", "m").at_most(COLUMN_WIDTH_M[self.pdk.name])
      expect(size.area, "area", "m^2").at_most(_MAX_AREA_M2[self.pdk.name])
  ```

  Where a limit is room that another block gives, both blocks' specs read
  it from one place, and the giver's spec holds it too: the capacitor
  array's spec holds its cell to at least `COLUMN_WIDTH_M`
  (`ic/blocks/cdac/sar_adc.py`), so that a narrower array can't leave
  the comparator a column that it no longer has. Datasheets and sweeps'
  tables give the limits in µm and µm². A block without a layout
  generator has no layout to measure: `layout_size()` raises.
* **Power.** A bench measures it, and the spec bounds it with a fixed
  limit: the supply current where the block idles (`OtaBench` reads the
  current of the testbench's supply source, `-op.scalar_i("VDD")`); for
  a block that switches, the energy that a cycle takes from the supply,
  its current (`result.i("VDD")`) over the cycle of a transient
  (`analysis.integral`) at the supply's voltage, and for a clocked block
  from its clocks' drivers too, the charge that each clock's source
  drives in (`StrongArmBench`); and for a block without a supply, what
  it costs what drives it, the current that it draws through its ports
  or the capacitance that it presents. A limit relative to the
  parameters, such as the OTA's supply current within 20 % of its bias
  current times 1 + `tail_ratio`, checks that the bias works, but a
  variant with twice the bias passes it; keep it for that, and add the
  budget, as `ic/blocks/ota/ota_spec.py` does:

  ```python
  expect(follower.supply_current, "supply_current_budget", "A").at_most(33e-6)
  ```

  A budget bounds a measurement only from above, so a broken measurement
  (a current's sign, an integral's window) passes it. Where a bench
  measures a cost that nothing else checks, bound it from below too, by
  what physics gives: a gate's cycle takes at least its load's C V², as
  the supply charges the load once, and a comparator's decision more
  than its output's load's (`inverter_spec.py`, `strongarm_spec.py`).

Label them `area`, and `width` where a floorplan gives the room;
`supply_current_budget` and `energy_budget`; and for a block without a
supply, `current_budget` and `capacitance_budget`, so that they read
alike across blocks. A floor that checks a cost's measurement has the
measurement's plain name, as `supply_current` checks the OTA's bias:
`energy`, `capacitance`.

## Layout generator

A function from the block's parameters to its layout, drawn with
`ic.ledare.layout.layout`. For transistors, rows written in Python, from
the top down:

```python
@layout(schematic=inverter)
def inverter_layout(p: InverterParams, layout: Layout) -> None:
    """The PMOS above the NMOS, each next to the tap of its bulk."""
    layout.rows(
        tap("vdd"),
        "MP",
        "MN",
        tap("vss"),
    )
```

* Each row string names the schematic's devices in a row, left to right;
  sizes come from the schematic. `tap("vdd")` rows tie the transistors'
  bulks. `|` makes a symmetric layout whose two halves are mirror images,
  as in `ic/blocks/strongarm/strongarm_layout.py`. `tap`, `row` and
  `crossing` come from `ic.ledare.layout.layout`, and the rest is Python:
  comments, and helpers that return rows.
* Rows place and route everything by net and give every port a pin. A
  layout error names the nets of a short or an open, and shows the rows'
  description; see [When a layout fails](layout.md#when-a-layout-fails).
* Where the rows engine decides something otherwise than the block needs,
  the layout generator states it: which way a row is turned in its item
  (`row("M1 | M2", sd="up")`), and in which channel a pair of nets crosses
  the axis by a `crossing("inp")` item between two rows (see
  [Where a pair crosses](layout.md#where-a-pair-crosses)); the rest (the
  order of a channel's tracks, which net of a pair that crosses the axis
  has its pin on which side, how far a port's pin reaches) by editing the
  plan that the engine completes from the items (`layout.plan_rows`), or
  in a plan of its own, drawn with `layout.rows(plan)`; see
  [Plans](layout.md#plans).
* A port's pin spans the cell's height unless the schematic says at which
  edge a parent joins the port (`out("y", edge="top")`) and the plan
  makes the pin reach only that edge, from what its column joins; see
  [Pins and the edges a parent joins](layout.md#pins-and-the-edges-a-parent-joins).
* `layout.instance` and `layout.connect` place and join other blocks' layouts
  (see [Blocks of blocks](#blocks-of-blocks)); `layout.resistors` and
  `layout.capacitor` draw PDK resistors and MIM capacitors (see
  [ic/blocks/rc_lowpass](../../blocks/rc_lowpass)); `layout.add`, `via` and
  `pin` draw shapes directly.
* The layout is one cell named after the schematic's module, with the cells
  of the blocks it places. Its GDS labels every net with its schematic
  name, so the extracted netlist has the schematic's net names; extraction
  checks them: each extracted transistor must be on the nets its schematic
  device is on.

[layout.md](layout.md) describes all of it, with the row string's syntax.

### Looking at a layout

DRC and LVS say whether a layout is right, but not why it is big, where a
wire runs or what a fix would change. Look at it: every block with a layout
has a target per PDK that renders it as a PNG, with the PDK's layer colours
and every level of the hierarchy:

```sh
bazel build //ic/blocks/inverter:inverter_sky130A_render
# writes bazel-bin/ic/blocks/inverter/inverter_sky130A.png
```

The targets are tagged `manual`, so `bazel build //...` skips them; build
them by name. They also work for blocks that fail DRC, LVS or their
post-layout spec, but not for one that fails the checks of `finish` (a
short, an open, a missing pin), which has no GDS; its error gives the
places in um, in the cell's frame, and the rows' description.

To zoom in, or to render another layout, run the tool directly. It prints
the cell's extent in micrometers, the coordinates `--window` takes, and the
cells it instantiates:

```sh
bazel run //ic/ledare/layout:render -- \
    --gds=bazel-bin/ic/blocks/strongarm/strongarm_sky130A.gds --pdk=sky130A \
    --out=scratch/strongarm.png --window=0,0,8,8 --size=1200
```

`--cell` renders another cell of the GDS, such as an instantiated block's.
Relative paths are relative to where `bazel run` was invoked. Labels, such
as pins' net names, are too small to read unless zoomed far in.

## BUILD

```python
ledare_block(
    name = "inverter",
    srcs = [
        "inverter.py",
        "inverter_bench.py",
        "inverter_layout.py",
        "inverter_spec.py",
    ],
    generator = "inverter:inverter",
    layout = "inverter_layout:inverter_layout",
    spec = "inverter_spec:InverterSpec",
    params = {
        "gf180mcuD": "params/gf180mcuD.textproto",
        "sky130A": "params/sky130A.textproto",
    },
    deps = [":inverter_py_pb2"],
)
```

This creates the library `:inverter`, a spec test per PDK
(`:inverter_sky130A`, `:inverter_gf180mcuD`) and `:inverter_purity`, which
checks that the block's code has no side effects. With a layout generator,
the spec tests get it, for tests that measure the layout
(`self.layout_size()`), and it also creates, per PDK, the layout
(`:inverter_sky130A_layout`, which builds `inverter_sky130A.gds`) and its
DRC and LVS tests
(`:inverter_sky130A_drc`, `:inverter_sky130A_lvs`), the netlist extracted
from the layout with its wiring's capacitance and resistance
(`:inverter_sky130A_extraction`), the spec test with that
netlist as the block under test (`:inverter_sky130A_postlayout`), which
fails without simulating if the layout doesn't pass LVS, a symmetry test
(`:inverter_sky130A_symmetry`, below), a test that the layout does what
the levels of the schematic's matched groups ask of it
(`:inverter_sky130A_matching`; it passes trivially without groups; see
[Checks](layout.md#checks)), and an image of the layout
(`:inverter_sky130A_render`, tagged manual; see
[Looking at a layout](#looking-at-a-layout)).

The symmetry test checks that the mirror images of nets have the same
parasitics: it lists each capacitance or resistance that differs from
its mirror image's, and the nets that the mirrored pairs give no mirror
image. `known_asymmetries` records why a layout is known to fail it, and
tags it manual. The test also compares the members of each matched group
of MOSFETs by the parasitic rules of the group's level: the drops in
their wiring at the operating point that the spec names (see
[Spec](#spec)), from moderate up, and their drains' coupling to the nets
that they share, at precise. It passes if the groups fall short of, or
leave unchecked, exactly the parasitic rules that `known_mismatches`
lists (below), by PDK, group and rule, each with why:
`known_mismatches = {"sky130A": {"M0/M1/M2": {"same coupling": "why"}}}`.
Without symmetric or mirrored pairs, or matched groups, it passes
trivially.

Once for all PDKs, `:inverter_layout_golden` checks that what the layout
generator draws from the parameters has the hashes in
`inverter_layout_golden.textproto`; for a
block whose parameters have `ledare.MosfetSize` fields, such as the OTA, it
checks variants of those sizes too (the inverter's sizes are
`ledare.Length`s, so it has none). It also recognises the transistors'
fingers in each layout it draws, from the shapes
(`ic/ledare/layout/fingers.py`), and fails if they aren't the schematic's
devices'. A new block writes that file with
`bazel run //ic/blocks/inverter:inverter_layout_golden -- --update`, and a
change that draws something else updates it (see
[Changing what layout code draws](layout.md#changing-what-layout-code-draws)).
These targets are private to the block's package; elsewhere, the layout is
`:inverter_sky130A_gds`. If a block is known to fail its spec post-layout on a
PDK, `known_postlayout_failures` records why, tags that test manual, and makes
`:<block>_<pdk>_gds` fail to build with the reason (see
`ic/ledare/known_failure_test`).
Other blocks can't use such a block either: `:<block>` then fails to build
with the reason, and the library is `:<block>_library`, which only the
block's package and scratch code can use.
Every block also gets `:inverter_sweep`, for exploring its parameters (see
[sweeps.md](sweeps.md)).

A layout that falls short of its matched groups' levels on purpose (a
StrongARM's input pair drawn side by side, because the quad is too slow)
lists the rules that it falls short of in `known_mismatches`, by PDK, group
and rule, with why:

```python
    known_mismatches = {"sky130A": {"M1/M2": {
        "interdigitation": "a plain pair: the quad decides too slowly (README.md)",
        "common centroid": "a plain pair, as for interdigitation",
        "dummies": "the pair's row ends on the tail: its dummies' gates would be routed (README.md)",
        "no unrelated metal": "the clock's and vdd's columns run over the pair's gates",
    }}},
```

A group is named by its members joined by `/`, in any order, and a group
of a block placed in this one by its instance's path, `X1:M1/M2`; the rules
are those of `RULES` in `ic/ledare/layout/matching.py`, which the matching
test reads, and the parasitic rules, `same drops` and `same coupling`
(`RULES` in `ic/ledare/layout/mirror.py`), which the symmetry test reads,
of the block's own groups; every rule needs a reason. Each test then
passes if the rules that it reads that fall short (or, for the symmetry
test, that the block leaves unchecked, such as the drops without an
operating point) are exactly those listed, and names any other one that
does, and any listed one that doesn't. Unlike `known_asymmetries`, they
aren't tagged manual: the group's other rules, and the other groups,
stay checked, so that a change that draws the pair otherwise is still
caught. A reason says why this group falls short of this rule, as the
StrongARM's and the double tail's `BUILD.bazel` do: a missing dummy at a
row's end, which the block can put there with `row(..., dummies=1)` (see
"Dummies" in [layout.md](layout.md#dummies)), or one at the axis, where
the two sides' nets differ, which dummies at the row's ends don't reach,
is fixed differently.

A placed block's group falls short in this block's test of what its cell
falls short of by itself, unless the cell is the one that the placed
block's own matching test draws, from its parameters: then that test
reports it, and this block lists only what its own shapes add (see
[Checks](layout.md#checks)). A block placed at sizes of the parent's, as
the buffer's second inverter is, is drawn by no test of its own, so its
shortfalls are listed here.

## Blocks of blocks

A block can be built from other blocks; [ic/blocks/buffer](../../blocks/buffer)
is two inverters. Its parameters are the inverters' parameters:

```proto
import "ic/blocks/inverter/inverter.proto";

message BufferParams {
  ic.blocks.inverter.InverterParams first = 1 [features.field_presence = LEGACY_REQUIRED];
  ic.blocks.inverter.InverterParams second = 2 [features.field_presence = LEGACY_REQUIRED];
}
```

so that one parameter file sizes both:

```text
first { wn { um: 0.84 } wp { um: 2.1 } l { um: 0.15 } }
second { wn { um: 2.52 } wp { um: 6.3 } l { um: 0.15 } }
```

A generator may also compute the parameters of the blocks it uses, e.g. from
a ratio. The schematic places the blocks its generator returns, connected by
pin lists, whose bracketed pins are on the nets of their names:

```python
@schematic(
    params=BufferParams,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
    drawing="""
    X1([a] y [vdd] [vss])     X2(a [y] [vdd] [vss])
           |                     |
           *--------[mid]--------*
""",
)
def buffer(p: BufferParams, pdk: Pdk) -> dict[str, Part]:
    return {"X1": inverter(p.first, pdk), "X2": inverter(p.second, pdk)}
```

The layout places the inverters' layouts with `layout.instance`, which makes
each with the inverter's layout generator from the parameters the schematic
gave it, so they aren't written again, puts them side by side, and joins
their pins by net:

```python
@layout(schematic=buffer)
def buffer_layout(p: BufferParams, layout: Layout) -> None:
    layout.side_by_side(
        layout.instance("X1", inverter_layout),
        layout.instance("X2", inverter_layout),
    )
    for net in ("vss", "a", "mid", "y", "vdd"):
        layout.connect(net)
```

* Every instance of the schematic is placed once, with the layout generator
  of the generator that made it.
* `layout.side_by_side(...)` places instances from left to right, their
  bottoms level, each as close to the ones before it as the design rules
  between their shapes allow. To place an instance yourself, use its `move`
  and `place` (by the edges of its `bbox`), in nanometers.
* `layout.connect(net)` joins the pins of `net` on the placed blocks with a
  horizontal "m4" wire and vias down to the pins, at the lowest height where
  it keeps clear of other nets (or at `y`; `width` widens it). A block's pins
  are the "m3" columns of its rows, which span its cell's height, so blocks
  side by side can be joined anywhere along them, or reach the edge where its
  schematic says that a parent joins them, so that they can be joined where
  they overlap. The wire of a port of the block spans the whole cell and is
  its pin, so connect ports after placing every block.
* The GDS has a cell per module: the buffer's, with references to the
  inverters' cells (one cell, if both are the same size). LVS compares each
  cell with its subcircuit, so an error is reported in the block where it is.
  DRC checks the whole hierarchy, and post-layout simulation extracts it flat.
* A module has one layout: a layout may depend only on its block's circuit,
  not on parameters that don't change it.
* `BUILD` depends on the other block's library (`//ic/blocks/inverter`). A
  block that is known to fail post-layout can't be used this way.

## Running

```sh
bazel test //ic/blocks/inverter:all
```

Each spec test runs method/condition cases across eight Bazel shards by
default (`ledare_block.shard_count`). Each shard uses one CPU by default,
prints the worst value and margin among its conditions, and writes its partial report
as `spec_report_<shard>.textproto` to its undeclared outputs under
`bazel-testlogs/ic/blocks/inverter/inverter_sky130A/shard_<n>_of_8/`.
Simulating on SKY130 takes seconds per ngspice session, mostly loading models;
GF180MCU is much faster.

If the default shards don't balance the work, declare the expensive methods
in the block's `BUILD.bazel`:

```starlark
load("//ic/ledare:ledare.bzl", "gradient_test", "ledare_block", "spec_test")

ledare_block(
    # ... generator, spec, parameters, layout and dependencies ...
    name = "amplifier",
    shard_count = 8,
    test_schedule = {
        "test_output_swing": spec_test(shard_count = 16),
        "test_offset": spec_test(batches = 16),
        "test_matching": spec_test(batches = 64, shard_count = 5),
        "test_gradient": gradient_test(),
    },
    symmetry_batches = 16,
)
```

Use `shard_count` for independent method/condition cases: the sixteen
output-swing shards each use one CPU and can run concurrently with other
Bazel actions. Use `batches` for Monte Carlo or gradient methods with an explicit plan:

```python
from ic.ledare.spec.spec import MeasuredValues, MonteCarlo, expect, spec

def measure_offset(self, sample: Condition) -> float:
    return self._bench(sample).offset()

@spec(measurements=MonteCarlo("measure_offset", 100))
def test_offset(self, condition: Condition, values: MeasuredValues) -> None:
    offsets = np.array(values.scalars())
    expect(3 * float(np.std(offsets, ddof=1)), "offset_3sigma", "V").at_most(5e-3)
```

The named method takes a sampled condition and returns a number, or a
string-keyed mapping of numbers (read with `values.mappings()`). Keep
expectations in the check, which receives all its samples in sample order.
Every sample contributes to the original full statistic. The sample count,
seeds and mismatch/process flags (`MonteCarlo(..., mismatch=True,
process=False)`) are independent of the BUILD batch count.

Every method with `@spec(measurements=...)` must have an explicit scheduling
choice in `test_schedule`: `spec_test(batches=N)`, `gradient_test()` for
gradient measurements, or `spec_test(workers=N)` for in-process evaluation.
`batches=1` and `workers=1` are valid deliberate choices. A bare
`spec_test()` or an entry that only sets `shard_count` or `size` doesn't
choose how to run measurements. The Bazel runner fails before building or
simulating the circuit if the choice is missing, naming the methods and
the BUILD entries to add. Only the methods selected by that target need
scheduling; the default group excludes methods with their own targets.
Sweeps and standalone `run_spec` callers still evaluate plans in process.

`batches=64` creates 64 single-CPU build actions across all of this method's
outer conditions, followed by its single-CPU check shards. Bazel chooses how
many actions run locally or remotely; the batch count has no eight-action
limit. Keep samples that share an ngspice session in the same batch:
SKY130's 100 samples have 13 sessions of eight (the final session also
simulates its unused seeds), so at most 13 batches do useful work per outer
condition. GF180MCU has one sample per session. Choose enough batches for the
available workers without creating many empty actions. A batch is
`:<block>_<pdk>_test_offset_samples_<index>`, with a declared `.binpb` output
and a 512 MB memory estimate. Each has a finite timeout, defaulting to the
test size's usual timeout; set `batch_timeout=600`, for example, to change
it. Failed simulations fail their action, so they can be retried. The check
rejects missing, duplicate and inconsistent samples or batches.

These measurements are build dependencies of the check. Building that test
also computes its samples; `--test_filter` filters the check after its inputs
are built. Select the method's target to avoid building unrelated sample
groups. Tests with `batches` require `workers=1`. Sweeps and other in-process
callers run the same plan through their explicit worker budget.

For gradients, name the measurement and keep the original sensitivity check:

```python
from ic.ledare.spec.spec import Gradients, MeasuredValues, expect, spec

def measure_gradient(self, condition: Condition) -> float:
    return self._bench(condition).offset()

@spec(measurements=Gradients("measure_gradient"))
def test_gradient(self, condition: Condition, values: MeasuredValues) -> None:
    gradient = values.gradient()
    expect(gradient.threshold.worst, "offset_per_threshold_gradient", "m").at_most(32e-6)
```

`Gradients` measures threshold and current factor, NMOS and PMOS, x and y,
positive and negative: sixteen cases per outer condition. Declare the method
in BUILD with `"test_gradient": gradient_test()`. The helper derives its
default batch count from the same case definition that Python uses, giving
one case per action for a nominal-only method. Blocks do not repeat the case
count. For more outer conditions or different startup costs, override the
scheduling with `gradient_test(batches=N)`; it still measures every required
case at every outer condition. This does not set the number of symmetry
calibration samples or batches, which are a separate Monte Carlo plan.
`values.gradient()` uses the same reference gradients, signed finite
differences and units as `per_gradient`. For a keyed measurement, use
`values.gradients()` to get one
sensitivity per key. Seeds stay unchanged; case IDs are not Monte Carlo
sample numbers. Within a case, adaptive simulation steps remain sequential.
Sweeps also support these declarations using their explicit worker budget.

`symmetry_batches` chooses the number of single-CPU calibration actions per
symmetry target, across all its distinct unit geometries and bias currents;
its default is one. Blocks that previously used eight workers use sixteen
batches. One single-CPU planning action first computes the operating point
and identifies the required calibrations. Each calibration keeps its original
100 mismatch samples, with SKY130 sessions kept together. All batches then
feed a single-CPU symmetry check that computes the full standard deviations
and applies the original limits. Units that are off or not compared require
no samples. Increase `symmetry_batches` to distribute more sessions over
remote workers. `symmetry_batch_timeout` bounds both planning and each batch
in seconds (default 300); the final check has the medium test timeout.

For calculations that still use callbacks within a process, `workers=8`
bounds the worker pool and reserves eight CPUs per shard. Nested evaluations
share its budget. Callback-based `evaluate` remains serial unless the
target explicitly reserves more workers. The optional `size` in `spec_test`
changes the check's timeout and memory estimate independently of the CPU
count.

The CPU reservation is a scheduling estimate. The pinned
[Bazel resource manager](https://github.com/bazelbuild/bazel/blob/9.3.0/src/main/java/com/google/devtools/build/lib/actions/ResourceManager.java#L647-L664)
deliberately permits some overallocation: it admits a CPU request when 60 %
of that request fits, then records the full amount. Thus
`--local_resources=cpu=N` is a soft budget; each action's worker pool still
has the declared bound. Choose worker counts that fit the machines and
resource budgets where the tests run.

The same schedule applies before and after layout, on every PDK. Scheduled
methods get their own targets, e.g. `:amplifier_sky130A_test_offset`; other
cases run in `:amplifier_sky130A_conditions`. The public
`:amplifier_sky130A` label becomes a test suite containing all these groups,
so testing it still checks every method. Misspelled or removed method names
fail the runner rather than silently dropping coverage. Reports live under
each group's target directory, with an extra `shard_*` directory for targets
with multiple shards. Pass reports from all the groups to the datasheet;
it merges groups and shards into one column per block, PDK and netlist.

For a standalone Python test that uses `evaluate` or `map_conditions`, use
`parallel_py_test` from `//ic/ledare:parallel.bzl` with `workers = N`. It sets
the worker limit and Bazel's `cpu:N` tag together. Don't create a second
pool inside a measurement: it would bypass the shared budget. Standalone
sweep binaries choose their own limits; `test_schedule` controls Bazel tests.

To explore changes to the parameters, sweep them: `:inverter_sweep` checks
many variants at once, through layout and post-layout simulation, and
prints a table of every expectation before and after layout. See
[sweeps.md](sweeps.md).

To compare a block across PDKs, render the reports as a datasheet:

```sh
bazel run //ic/ledare/spec:datasheet -- \
    bazel-testlogs/ic/blocks/inverter/inverter_{sky130A,gf180mcuD}/shard_*/test.outputs/spec_report*.textproto
```

The datasheet combines a block's group and shard reports into one column,
summing evaluation and failure counts and keeping the worst margin across them.
