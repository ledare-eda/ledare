<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Writing a block

A walkthrough of the files of a block, using the inverter in
[blocks/inverter](../blocks/inverter) as the example. Read
[concepts.md](concepts.md) first.

```text
blocks/inverter/
  BUILD.bazel             how to build and test it
  README.md               what it is
  inverter.proto          the types of its parameters and requirements
  inverter.schi           schematic, drawn
  inverter.stk            layout, a stick diagram
  inverter_layout_golden.txtpb
                          optional hashes of what its layout draws (when
                          `layout_golden` is set)
  inverter.bench          measurements, as data
  inverter.spec           what it must do, as tests, as data
  parameters/sky130A.txtpb
  parameters/gf180mcuD.txtpb
  requirements/sky130A.txtpb
  requirements/gf180mcuD.txtpb
```

The inverter's bench calls Ledare's types alone. A block that measures with a
type of its own keeps it in `measurements/`, its module, its proto and its
tests, as the RC low-pass keeps InputCapacitance:

```text
  measurements/input_capacitance.py
  measurements/input_capacitance.proto
  measurements/input_capacitance_test.py
```

## Parameters

The parameters are a proto message, so parameter files are type checked:

```proto
edition = "2023";

message InverterParameters {
  ledare.Length wn = 1 [features.field_presence = LEGACY_REQUIRED];
  ledare.Length wp = 2 [features.field_presence = LEGACY_REQUIRED];
  ledare.Length l = 3 [features.field_presence = LEGACY_REQUIRED];
}
```

Parameter protos use protobuf editions rather than proto3, so that fields can be
required (a parameter file without them is an error) or have defaults
(`int32 fingers = 3 [default = 1];`). In proto3 an unset number reads as 0. A
number field that means something only within a range states it, so that a value
outside it is an error naming the field wherever the parameters are built, a
file, a variant or a sweep's variant, rather than another circuit:
`int32 top_units = 2 [(ledare.at_least) = 1];`, with `(ledare.at_most)` for the
most: on integer and double fields. Import `ledare/parameters.proto`, with
`@ledare//ledare:parameters_proto` in the block's `proto_library`'s deps.

Use `ledare.Length` (`ledare/units.proto`), whole nanometers, for the sizes that
the layout draws, `ledare.MosfetSize` (`ledare/parameters.proto`) for transistor
sizes, and a `ledare.Quantity` (`ledare/quantity/quantity.proto`) for any other
figure, as a bias current, whose field states its dimension
(`ledare.Quantity reference_current = 4 [(ledare.dimension) = "A"];`, see
[Requirements](#requirements)). There is one parameter file per supported PDK:

```text
# proto-file: blocks/inverter/inverter.proto
# proto-message: blocks.inverter.InverterParameters

wn { um: 0.84 }
wp { um: 2.1 }
l { um: 0.15 }
```

Values that several blocks share, or that BUILD composes from a `.bzl` file's
constants, reach a block as a file too, which `ledare_values` writes from a dict
over the block's own file (see [BUILD](#build)).

## Requirements

What a use requires of the block, the conditions under which its spec measures
and the limits that the spec holds the measurements to, are a message beside the
parameters' (in `inverter.proto`), with a file per PDK:

```proto
message InverterRequirements {
  ledare.Quantity load = 1 [
    features.field_presence = LEGACY_REQUIRED,
    (ledare.dimension) = "F"
  ];
  ledare.Quantity max_delay = 2 [
    features.field_presence = LEGACY_REQUIRED,
    (ledare.dimension) = "s"
  ];
  ledare.Quantity max_energy_per_load_cv2 = 3 [
    features.field_presence = LEGACY_REQUIRED,
    (ledare.dimension) = "1"
  ];
  ledare.Quantity max_area = 4 [
    features.field_presence = LEGACY_REQUIRED,
    (ledare.dimension) = "m^2"
  ];
}
```

```text
# proto-file: blocks/inverter/inverter.proto
# proto-message: blocks.inverter.InverterRequirements

# The load of the delay test, 10 fF.
load { value: 10e-15 unit: "F" }

# The longest delay, ... No use gives the inverter one: 1.25 times the
# 57.7 ps that its cell took after layout, at the worst corner (ss), ...
max_delay { value: 72.125e-12 unit: "s" }

# A cycle's energy, in units of the load's C V^2: the load's, and as much
# again for the inverter's own, ...
max_energy_per_load_cv2 { value: 2.0 unit: "1" }

# No use gives the inverter room: 1.25 times the 24.4 um^2 (3.64 x
# 6.71 um) that its cell took when the limit was set, a quarter more, ...
max_area { value: 30.5e-12 unit: "m^2" }
```

- The comments say where each value comes from: the use that gives it, or where
  no use gives one, what the block took when the limit was set (see
  [What the block costs](#what-the-block-costs)).

- What a use sets is a requirement: its conditions, such as the load or the
  range of voltages at which a receiver holds the outputs, and the bounds that
  the spec checks the block's figures against. How a test measures, and the
  physical checks of the circuit (the conditions over which it measures, the
  output levels at 0.95 of the supply, the switching threshold's window, a check
  that a current is what the parameters' bias sets, beside the budget on it),
  stay in the spec's code. So do the conditions that a test declares with
  itself, such as the current mirror's sweep of its input currents, as they are
  declared when the class is defined, before there are requirements.

- A limit that depends on what the spec varies stays derived: the file holds the
  energy per load C V², not an energy, and the spec multiplies it by the load
  and the supply's square at each condition. A limit that is a constant per
  process is one value, with where it comes from in its comment, as `max_area`
  is.

- Every figure is a `ledare.Quantity`, a value and its unit, whose field states
  its dimension and its kind (`(ledare.dimension) = "F"`): a linear unit, as
  `"F"`, `"1"` for a fraction or `"V/V"` for a signal's gain; `"dB"` for a gain
  that the use states in decibels, as the OTA's `min_dc_gain`; a level, as
  `"dBm"`; or a compound with a logarithmic part, as `"dB/K"`. A field takes
  units of its kind alone: one of `"V/V"` takes `mV/V` and not `dB`, one of
  `"dB"` takes `dB` alone, and one of `"dBm"` takes `dBW` and not `mW`. Within
  its kind a file states each in the unit most common for it,
  `{ value: 10 unit: "fF" }` as well as `{ value: 10e-15 unit: "F" }`; the
  loader refuses a quantity without its value or its unit, or of another
  dimension or kind than its field's, wherever a file, a variant, a sweep or a
  BUILD file states it, and a spec reads it in the unit that it names,
  `value_in(required.load, "F")` (`ledare/quantity/quantity.py`). Its report
  states a figure in the unit of the limit that the requirement states. A count
  that configures a block, as a converter's bits, stays an integer.

- A budget that one use gives several blocks is a constant of a `.bzl` file,
  which each block's BUILD file loads, so that each number is written once: the
  SAR ADC's column width and stage load are `SAR_ADC`
  (`blocks/cdac/requirements/sar_adc.bzl`), and the StrongARM's `max_width` is
  its column width on each of its processes, so that a process that the budget
  lacks is a KeyError naming it. The values reach the block as a file on each
  process, which `ledare_values` (`@ledare//ledare:values.bzl`) writes: a dict
  per process, `json.encode`d, as no attribute holds a nested dict, merged over
  the block's own requirement file by the message's descriptor (see
  [BUILD](#build)):

  ```starlark
  load("//blocks/cdac:requirements/sar_adc.bzl", "SAR_ADC")
  load("@ledare//ledare:values.bzl", "ledare_values")

  ledare_values(
      name = "values_strongarm_requirements",
      files = {
          "gf180mcuD": "requirements/gf180mcuD.txtpb",
          "sky130A": "requirements/sky130A.txtpb",
      },
      kind = "requirements",
      message = "blocks.strongarm.StrongArmRequirements",
      values = {
          process: json.encode({"max_width": SAR_ADC[process]["column_width"]})
          for process in _PARAMETERS_FILES
      },
      deps = [":strongarm_proto"],
  )

  ledare_block(
      name = "strongarm",
      ...
      parameters_files = _PARAMETERS_FILES,
      requirements_files = {
          process: ":values_strongarm_requirements_" + process
          for process in _PARAMETERS_FILES
      },
  )
  ```

  Such a file holds data and simple composition, never sizing logic.

- Make every field required: if the file, and the dict that `ledare_values`
  merges over it, leave one out, the build fails, where a limit of 0 would pass
  or fail without a word. So does a quantity without its value or its unit,
  `max_area {}`.

- A sweep varies the parameters only: every variant has the block's
  requirements.

- A block whose spec declares a DC state or an activity (`dc_states`,
  `activities`, see [Spec](#spec)) gives its message a field of type
  `ledare.Lifetime`, of any name, `ledare.Lifetime lifetime = 7;`, where each
  use states where its chip runs for its lifetime, the junction temperature and
  the supplies, as fractions of the nominal supply: the electromigration test
  holds the layout's wires and cuts to the PDK's limits at that temperature,
  with the currents of each of those supplies at every MOSFET corner with every
  passive corner, and the voltage test the block's devices to the PDK's voltage
  figures there; each finds the field by its type. Every use states it (125 °C
  on gf180mcuD and 90 °C on sky130A, the temperature of SKY130's own limits, but
  for the inverter's 125 °C, against Ledare's rough estimate of them there, at
  supplies of 0.9, 1.0 and 1.1 on gf180mcuD and of 0.9, 1.0 and 1.083 on
  sky130A, whose models of its 1.8 V devices hold to 1.95 V, each value's source
  in its comment, as `SAR_ADC` states the SAR ADC's blocks'), or the tests fail,
  naming the target, the PDK and the field, and a child's no cooler than its
  parent's (see [Blocks of blocks](#blocks-of-blocks)):

  ```text
  lifetime {
    temperature { value: 125 unit: "degC" }
    supply_scales: [0.9, 1.0, 1.1]
  }
  ```

  The temperature is a quantity in `degC`, which the build refuses without its
  unit or in another dimension; a BUILD file states it, as any quantity, as
  `{"unit": "degC", "value": 125.0}`.

  How often an activity's input cycles is the use's too, a requirement such as
  the inverter's `rate` or the comparators' `clock_period`, with its source in
  its comment.

- Every block with a spec has a message of its own, possibly empty, where its
  use's requirements go. `NoRequirements` is for a spec that requires nothing,
  such as Ledare's fixtures', which need no requirement files (see
  [Spec](#spec)).

### Looking at parameters and requirements

Every block (with a schematic file or a spec) and every variant declares a
manual target `<name>_<pdk>_parameters_view` on each of its processes:

```sh
bazel build //blocks/strongarm:strongarm_four_tracks_sky130A_parameters_view
# writes bazel-bin/blocks/strongarm/strongarm_four_tracks_sky130A_parameters_view.html
bazel build --output_groups=fragment //blocks/strongarm:strongarm_four_tracks_sky130A_parameters_view
# writes bazel-bin/blocks/strongarm/strongarm_four_tracks_sky130A_parameters_view_fragment.html
```

It renders a standalone interactive HTML page (or composable fragment) of the
target's effective parameters and requirements on that PDK, with structured
treatments for Ledare's built-in types (`ledare.MosfetSize`, `ledare.Lifetime`,
`ledare.SingleCuts`, `ledare.NoMatchedEnclosures`, `ledare.Ratio`,
`ledare.MatchGroup.Level`, `ledare.Length`, `ledare.Quantity`), recursive child
block cards, per-field provenance (`file`, `BUILD`, `variant`, `default`, child
target), inline fold drawers with `.proto` docstrings and derived values, a
**Diff** tab for variants, and a **.txtpb** tab with the canonical merged
textproto sources. From the PDK descriptor it adds nominal supply voltages to
`Lifetime`; from the block's elaborated circuit protobuf
(`<name>_<pdk>_schematic_circuit.binpb`, and for schematic-file parents its
existing `children_circuits` hierarchy) it validates device references; and when
a block or child has a drawn `.schi` schematic it adds MOSFET polarity and part
names (cross-probing with other views under the same `data-probe-group`) and
dummy-switch parts on `Ratio`. It runs no layout or simulation action and works
on schematic-file blocks without a layout or spec as well.

## Schematic

A block's schematic is drawn, or, where its parts follow from its parameters, a
script ([schematic_scripts.md](schematic_scripts.md)). A drawn one is a file,
`<block>.schi` ([schematic_format.md](schematic_format.md)): its ports, an
optional block symbol, placed parts sized by the parameters `p()`, and explicit
`wires` and `labels` on an integer grid. The inverter's, `inverter.schi`:

```python
schematic(
    ports = [
        inp("a", at = (4, 9)),
        out("y", at = (14, 9)),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "MP": pmos("core", w = p().wp, l = p().l, at = (10, 6)),
        "MN": nmos("core", w = p().wn, l = p().l, at = (10, 12)),
    },
    wires = [
        wire(net("a"), [port("a"), x(6), term("MP.g")]),
        wire(net("a"), [(6, 9), term("MN.g")]),
        wire(net("y"), [term("MP.d"), term("MN.d")]),
        wire(net("y"), [(10, 9), port("y")]),
    ],
    labels = [
        label(net("vdd"), at = term("MP.s")),
        label(net("vdd"), at = term("MP.b")),
        label(net("vss"), at = term("MN.s")),
        label(net("vss"), at = term("MN.b")),
    ],
    doc = "A CMOS inverter.",
)
```

The build reads the file in a build action and writes the block's generator file
from it, `inverter_generator.binpb`, which the tests read through the block's
description
([schematic_format.md, The Python that builds its schematic](schematic_format.md#the-python-that-builds-its-schematic)).

- The format's syntax is in [schematic_format.md](schematic_format.md) and its
  grid and block-symbol conventions are in
  [schematic_symbols.md](schematic_symbols.md). Ports are named nets. A port's
  role is a claim that checks read: `supply(...)` and `ground(...)` mark the
  highest and the lowest potential, on whose nets the sign-off test's well bias
  holds each PMOS's n-well and each NMOS's and resistor's substrate (see
  [Checks](layout.md#checks)).
- Devices come from a device class (`"core"`, `"thick_oxide"`) rather than a PDK
  cell, so the schematic works on every PDK. Schematics can place, and
  pre-layout benches can simulate, any MOSFET class that a PDK's descriptor
  defines, including `"thick_oxide"`. Layout rows draw `"core"` (thin-oxide)
  transistors on every PDK and gf180mcuD's `"thick_oxide"` (6 V) ones, classes
  mixed by rows within a frame, each row of one class, or in frames side by
  side; sky130A's `"thick_oxide"` is refused ([layout.md, Rows](layout.md#rows);
  [layout_coverage.md, Isolation](layout_coverage.md#isolation)). `w` is the
  total width; `fingers` splits it into fingers, and `multiplier` puts that many
  copies in parallel; `size = p().input` takes the four from a
  `ledare.MosfetSize` parameter. Layouts draw all the fingers of all the copies
  in a row, sharing source and drain diffusion, and netlists give the
  transistors the junction capacitance of that diffusion. The PDK checks minimum
  sizes and the grid.
- Other blocks are parts too: `instance(child("first"), at = (10, 9))` places
  the circuit of the child that the BUILD names for that field, and `wires` and
  `labels` connect its ports, such as `port("X1.a")` and `port("X1.y")`
  ([Blocks of blocks](#blocks-of-blocks)).
- Use a drawing when its arrangement and wires help a reader follow the
  topology. For structure that follows from parameters (arrays, chains), or
  wiring that only connects parts to named nets where a picture adds no
  topology, write the schematic as a script, `<block>.schi.star`
  ([schematic_scripts.md](schematic_scripts.md)), as
  [blocks/voltage_divider](../blocks/voltage_divider) does, and
  [blocks/cdac](../blocks/cdac), whose ports follow from its bits. A block's
  code builds no schematic in Python otherwise, with a `Generator` of its own,
  which is Ledare's, for blocks' generator files and its tests.
- A net that is no port joins two connections at least, and a port one: the
  build refuses a net that joins one, naming the module's nearest net, as a
  mistyped name is a second net. A script leaves a connection open on purpose
  with `no_connect()` in its net's place: `outn = no_connect()` among the ports
  of an instance `XC` puts its port `outn` on a net of its own, `XC.outn`, and
  `outn = no_connect("spare")` on the net `spare`; a drawing can't, so a
  schematic that must is a script. A port that joins no connection says so, as
  the capacitor array's substrate: `ground("vss", no_connect = True)`. Neither
  changes the circuit. A bench's netlist isn't held to it.
- No two of a module's nets, and no two of its parts, differ only in case, as
  `en` and `eN` do: SPICE reads them as one, so the schematic's build refuses
  them where they are written.
- No net's first name, all of it before its first `.`, is `x` or `X` and a
  number without a leading zero, as `x2`'s and `X1.y`'s are (`x2a`, `x01` and
  `xx1` pass): the extraction names its devices `X0`, `X1`, ..., and the nodes
  of a net `x2`, `x2.t0`, ..., which ngspice would read as nodes inside the
  device `X2`. The schematic's build refuses them where they are written. A part
  named `X1` is fine, but a net named after its port, `X1.outn`, isn't.
- A schematic is pure by construction: a file is data, and a script calls only
  what its host gives it, so the build caches the circuit that it makes.
- Declare schematic requirements in the file's `intents`, a list of the
  vocabulary's words
  ([schematic_format.md, Intents](schematic_format.md#intents)).
  `symmetric(part("M1"), part("M2"))` names two parts related by a symmetry of
  the circuit. `mirrored(part("M1"), part("M2"))` names alike parts the layout
  mirrors even in an asymmetric circuit, as an OTA's load is. Rows must mirror
  declared pairs, and every pair the rows mirror must be declared.
  `differential_pair(part("M1"), part("M2"))` names two same-polarity
  source-coupled MOSFETs independently of symmetry — useful for an intentionally
  mismatched input pair — without requiring layout mirroring, and may overlap
  with `symmetric` or `mirrored`. Add `parasitic_symmetry()` to require their
  mirror-related wiring capacitances and resistances to agree; structural
  declarations alone do not impose electrical equality.
- Use `precise_match([part("M1"), part("M2")])`, `moderate_match(...)` or
  `minimal_match(...)` in `intents` for the standard matching combinations, each
  of which expands into explicit requirements. Moderate includes
  `wiring_drop_match`; precise also includes `equal_coupling_per_unit`. To keep
  precise geometry but ask only for matched wiring drops, write
  `precise_match([part("M1"), part("M2")], electrical = ["wiring_drop_match"])`.
  Omitting the argument uses the preset; `electrical = []` contributes no
  electrical requirements. Requirements contributed elsewhere still apply.
- A matched group has two or more parts of one kind and one unit: MOSFETs of one
  polarity, cell, finger width and length; resistors or capacitors of one cell
  and size; or instances of one module. Different counts state a ratio. Groups
  can overlap. They do not imply structural symmetry. Choose presets according
  to the group's role and document the choice in the block's README, including
  deliberate refinements.
- A drawn schematic's intent that only some variants have takes a `when`, as the
  double tail's dummy switches do (`blocks/double_tail/double_tail.schi`;
  [schematic_format.md, What only some variants have](schematic_format.md#what-only-some-variants-have)).
  Where `MatchGroup.Level` parameter fields choose the presets, a drawn
  schematic's file states `preset_match(members, level = p().input_matching)`,
  as `blocks/ota/ota.schi` does
  ([schematic_format.md, Intents](schematic_format.md#intents)); the circuit
  stores the expanded intents, not those grades. A script states them as one
  list, `intents([precise_match(members), ...])`, as the CDAC and current DAC
  do. Inspect `block.intents` or print `block.describe_intents()` to see exactly
  what the declarations require and where each intent came from. See
  [Schematic intents](intents.md).
- Geometry checks measure the declared properties from the drawn layout.
  Electrical checks measure the declared parasitic properties after extraction;
  wiring drops additionally use the typical DC state that the spec declares and
  unit mismatch calibration. These declarations add no new Spec runs. Existing
  spec tests remain mandatory before and after layout. Geometric/electrical
  checks of resistor, capacitor and instance matching are still unimplemented
  and reported as unchecked where applicable.
- Edge reach and mating sides are declared on the layout's physical interface
  (`interface(...)`, `reaches(...)`, `continuable(...)`), not on schematic ports
  (see
  [Pins and the edges a parent joins](layout.md#pins-and-the-edges-a-parent-joins)).
- Nets that a drawing doesn't label are named after a device's terminal
  (`M1.d`). Label the ones benches probe or that you will read about in reports:
  a probe of `DUT/M1.d` reads M1's drain itself, the mean of its fingers' after
  layout
  ([A terminal's or a port's voltage](bench_format.md#a-terminals-or-a-ports-voltage)).
- Every gate needs a path to a port through MOSFET channels (an off switch
  counts) and resistors: the circuit is refused when it is built if a gate's net
  has none, as one that only a capacitor feeds, in the block or in what it
  places
  (`no port reaches net n through MOSFET channels or resistors, so the gate of M3 on it floats`).

## Bench

A block writes its bench as data, `<block>.bench`: its fixtures, drawn, and its
instances of measurement types, each a type of Ledare's library or of the
block's own, in its `measurements/` ([bench_format.md](bench_format.md),
[measurement_types.md](measurement_types.md#declaring-it)), as every block does,
the folded cascode's
([folded_cascode.bench](../blocks/folded_cascode/folded_cascode.bench)) and the
double tail's ([double_tail.bench](../blocks/double_tail/double_tail.bench))
among them. A fixture is a testbench of the block, `DUT`, drawn with its ideal
sources and loads, its values expressions of the requirements, the condition and
its own parameters, which an instance gives where it places it, as the double
tail's decisions place its clocked comparator at the condition's common mode:

```python
"decisions": comparator_cycles(
    testbench(
        clocked,
        difference = q("0 V"),
        common_mode = decided_common_mode,
        clkb_delay = q("0 s"),
    ),
    positive_source = source("VINP"),
    negative_source = source("VINN"),
    positive_input = net("inp"),
    negative_input = net("inn"),
    positive_output = net("outp"),
    negative_output = net("outn"),
    supply = source("VDD"),
    clock = source("VCLK"),
    other_clocks = [source("VCLKB")],
    precharged = [net("DUT/fn"), net("DUT/fp")],
    differences = [smallest, -smallest, -smallest, smallest, smallest],
    commit_fraction = 0.1,
    ...
),
```

An instance binds its type's roles to the fixture's sources, nets and probes by
their names, and gives its parameters, which the checker types against the
type's description; the type plans the simulations and reads their results, its
figures quantities in the exact units that its result message states
([measurement_types.md](measurement_types.md)). A type's plan may give several
independent simulations, and a search its stages, each from the last's results,
with its state a message of its own; the check's pool plans, compiles and
simulates them ([Declared simulations](simulations.md)).

In a simulation, `Op(sources={"VIN": voltage})` changes named top-level sources
before an operating point. Updates preserve AC/transient definitions, persist
within the ordered session, and start afresh for every Monte Carlo seed. Use
exact schematic source names, not SPICE prefixes. `Tran(..., method="gear")`
selects Gear; the default is `"trapezoidal"`, selected explicitly for each
transient so that one analysis cannot change a later analysis's integration
method. Both options are part of the declared `Simulation` request.

For switching and multi-code measurements, the current-steering DAC's
measurement types,
[CodeTransfer](../blocks/current_dac/measurements/code_transfer.py) and
[CodeTransition](../blocks/current_dac/measurements/code_transition.py), give
reusable examples:

- State the receiver and driver impedances, edge times and current signs from
  the declared physical interface. The DAC's finite 100 Ω receiver and drivers
  are chosen example assumptions; they do not specify a receiver bandwidth.
  Diagnose numerical ringing with the raw-sample and step/method checks below.
  Include external driver energy separately when it is outside static power; a
  nonrecovering driver gets no supply-energy credit for discharge to ground.
- For recovery to a new commanded state, simulate the final DC target
  independently with the same loads and source levels. Do not use the
  transient's last sample as its own target. Check the complete loaded DC
  transfer too, so a code-dependent static error cannot disappear into that
  target.
- Retain raw samples. Check every sample after the deadline and use
  last-excursion settling (`analysis.settling_time`), with infinity when the
  waveform ends outside the band. Interpolation at one sampling time can conceal
  alternating errors.
- Refine the internal time step for the quantity being claimed: sampled
  recovery, initial band entry, fast peaks and integrated energy may need
  different resolutions. Compare integration methods at a refined step where
  damping could hide a response. State the netlist and conditions checked:
  schematic convergence does not establish convergence of a stiff extracted RC
  network. The DAC's automated refinement tests use schematic DUTs; its nominal
  extracted characterization states its own method and step separately.
- A transient's step bound, `max_step_s`, and its method are the accuracy
  controls that a measurement type states. Its tolerances are the same for every
  transient, `reltol=1e-3` and `trtol=1`. ngspice's step control shortens the
  step where the circuit moves fast, choosing each step so that its estimate of
  the step's local truncation error stays near the tolerance, not seven times it
  as by default; the estimate is no bound on the result's error. A bound coarser
  than a fast event, such as a latch's decision, can still step over it without
  a warning. Check a result against a finer bound at the condition where the
  circuit is fastest, such as the fast corner, as well as at the typical one.
- Keep one physical mismatch realization across all operating points of a
  transfer: give each point its own testbench at the sample's condition, with
  the DUT at one path of instances in each, as the DAC's transfer does each
  code. Each device's values in a sample depend on its seed and identity, its
  path, alone. The compile program simulates the points of a seed on one reading
  of the circuit where they are operating points or AC analyses whose
  testbenches differ only in their own sources' DC values; any other point takes
  a session of its own each chunk of seeds. Verify that a different seed changes
  the result. Independent arrays at each code measure a different quantity.

## Spec

A block writes its spec as data, `<spec>.spec`: its hooks and its tests, each of
conditions, the bench's instances that it measures and expectations of their
figures ([bench_format.md](bench_format.md#a-spec)), as the folded cascode's
([folded_cascode.spec](../blocks/folded_cascode/folded_cascode.spec)) and the
double tail's ([double_tail.spec](../blocks/double_tail/double_tail.spec)) do:
what the block must do, as tests run at each of their conditions, with the
requirements' conditions and limits:

```python
decisions = (
    corners() * temperatures(-40, 125) * supplies(0.9, 1.0, 1.1)
    * sweep("common_mode", q("0.5 1"), q("0.8 1"))
)

spec(
    ...
    tests = {
        "decisions": test(
            conditions = decisions,
            measures = [cycles := bench().decisions],
            expect = [
                is_true(worst(cycles.cycles.decided), label = "correct_decisions"),
                at_most(
                    worst(cycles.cycles.decision_time),
                    r().max_decision_time,
                    label = "decision_time",
                ),
                ...
            ],
            ...
        ),
        ...
    },
)
```

The notes below say what each part of a spec states
([bench_format.md, A spec](bench_format.md#a-spec) gives the format whole).

- Conditions combine with `*`: `corners()` (the MOSFETs'), `passive_corners()`
  (the resistors' and capacitors': "tt", "ll", "hh", "hl", "lh", the
  resistance's letter first, each moving both together, as SKY130's library
  pairs them: "hl" raises the resistances and lowers the capacitances),
  `temperatures(...)` in °C, `supplies(...)` (fractions of the nominal supply)
  and `sweep(name, ...)`, an axis of the block's own, of quantities of one
  dimension written in place, a current in A, a fraction of the supply or an
  index in `1` (`sweep("iin", q("5e-6 A"), q("20e-6 A"))`), which an expression
  reads as a quantity, `condition()["iin"]`, and a report records and prints in
  the sweep's unit, `iin=2e-05 A`
  ([bench_format.md](bench_format.md#axes-of-the-blocks-own)). A dimension that
  a test doesn't name takes its nominal value: the typical corners, 27 °C and
  the nominal supply; so a test whose figure a resistor or a capacitor moves
  names the passive corners that it measures at. A supply above the highest that
  the PDK's voltage figures allow the core devices is simulated at that, whether
  stated by a test's `supplies(...)` or by a bench measurement instance's
  explicit `at = pvt(supply = ...)`: `supplies(1.1)`'s 1.1 of nominal at 1.95 V,
  1.083 of it, on sky130A, where its models are valid, and at 3.63 V, 1.1, on
  gf180mcuD; the spec's report and its tables say so whenever either is lowered.
  A use's supplies (`lifetime`, above) aren't capped: the voltage test holds
  them to the figures.

- An expectation is `at_least(value, limit, label = ...)`, `at_most`, `between`,
  or `within`, or `is_true(...)` for a functional check. Its value is a
  quantity, a measure's figure or an expression of figures:
  `at_least(amplitude_db(dc_gain.dc_gain), r().min_dc_gain, label = "dc_gain")`
  holds a gain, as a ratio of amplitudes in dB, to a limit that is a quantity,
  and records it in the limit's unit, dB where the requirement states dB. A type
  gives its figures as quantities in the units of its result message, a gain in
  `V/V`, a fraction in `1`, which the spec holds to their limits, converting a
  ratio to dB where it says so
  ([bench_format.md](bench_format.md#ratios-in-decibels)); a limit that the spec
  computes is an expression of quantities, `0.95 * condition().vdd`. `within`
  states its band's kind by one keyword: `absolute = ...`, a tolerance in any
  unit of its target's differences,
  `within(curve.offset, q("0 LSB"), absolute = r().max_offset, label = "offset")`;
  `relative = ...`, a fraction of the target's magnitude; or `factor = ...`, the
  target over and times a factor, and about a target in dB or a level the target
  ± a tolerance in dB, `factor = q("0.05 dB")`
  ([bench_format.md](bench_format.md#bands)). The checker types every value and
  limit by its dimension — and by its exact unit where the run's unit is known,
  including a measure's quantity figures — and refuses a mismatch, naming what
  to write. A label is recorded in one unit, the checker's where its limits'
  units differ ([bench_format.md](bench_format.md#a-labels-unit)). Keep labels
  stable: reports track them over time. A label names what is measured, not a
  requirement's value (the inverter's `delay`, not `delay_10ff`), as a variant
  measures at its own.

- Hold several values to one limit with `worst`, never `max` or `min`:
  `at_most(worst(cycles.cycles.decision_time), r().max_decision_time, label = "decision_time")`
  holds every one to the limit and records the one nearest failing, which the
  limit picks, with a map's key or a position, a slice keeping the positions in
  the whole list (`worst(cycles.cycles[1:].energy)`), so that the report says
  which cycle it was and keeps every member's key and value (and point estimate
  for a statistic) in `Measurement.every`;
  `is_true(worst(cycles.cycles.decided), label = ...)` holds every condition
  true.

- State a requirement on values that the report names apart with `each`, never
  an expectation for each:
  `within(each(point.ratios), each(point.weights), relative = r().max_ratio_error, label = "ratio_{}")`
  records a measurement a key, `ratio_outa` to `ratio_outd`, its label naming it
  by its key in `{}`. A limit is a quantity, the same for every key, or each
  key's own, `each(...)` with the value's keys; and the value may be a dict
  written in the file,
  `each({"low": low.phase_margin, "high": high.phase_margin})`
  ([bench_format.md](bench_format.md#a-spec)).

- A spec reads the block's parameters, `p()`, and what its use requires on the
  PDK, `r()`, from its requirement file, by their fields, typed by the messages
  that its verification names (`ledare_verification`'s `parameters_message` and
  `requirements_message`), so the checker refuses a field that they lack; and
  `layout()`, the size of its layout (see
  [What the block costs](#what-the-block-costs)) and its wiring's coupling,
  `pdk()`, the PDK's descriptor, and `schematic()`, its source schematic
  ([bench_format.md](bench_format.md#a-spec)).

- Limits, and conditions of the use such as a load, go in the requirements, not
  in constants of the spec.

- A block's spec is its own: another use states its limits in a variant's
  requirements, and other tests are a spec of their own, as the low-offset OTA's
  (`ota_low_offset.spec`) beside the OTA's, of one bench.

- A test names each instance of the bench that it reads, labelled where it
  stands, `measures = [cycles := bench().decisions]`, and reads its result by
  that name, which is the test's own, so that two results of one type stay
  apart. An instance whose parameters a value of the requirements or the
  condition gives binds it in the bench, `testbench(fixture, level = ...)` or a
  parameter of the instance's, so that the spec restates nothing that the bench
  measures ([bench_format.md](bench_format.md#measurements)).

- For statistics, a test measures a population of an instance,
  `monte_carlo(bench().offset, samples = 50)` or `gradients(bench().offset)`,
  and reads it through a statistic. There are no inline simulation or condition
  sampling callbacks. See [simulations.md](simulations.md#populations).

- Reduce Monte Carlo samples with `sigma` and `mean`:
  `at_most(3 * sigma(offsets.offset), limit, label = "offset_3sigma")` checks
  the 95 % upper bound of the standard deviation, which is 1.2 times the
  estimate at 50 samples, so a limit met by less than that margin needs more
  samples or more margin. A statistic is in its samples' normative unit, and its
  arithmetic carries units as a quantity's does: divided by a target of its own
  dimension, `3 * sigma(gains.gain) / r().target`, it is their ratio, and by a
  resistance, `3 * sigma(drops.voltage) / r().sense_resistance`, a current,
  whatever the resistance's prefix ([bench_format.md](bench_format.md#a-spec)).
  A spread by ratio, as a gain's in dB, is `geometric_sigma(...)`, a factor, and
  three of it `geometric_sigma(...) ** 3`; the centre by ratio is
  `geometric_mean(...)`
  ([bench_format.md](bench_format.md#statistics-by-ratio)).

- Where the spread that a statistic bounds is the one that the block's
  resistors' mismatch gives what its use requires, as the voltage divider's
  ratio, say so with the limit, `holds = "RESISTOR_SIZE"`
  ([bench_format.md](bench_format.md#a-spec)): it holds a guideline of the PDK's
  on resistors' size, as a resistor's spread falls as its area grows, which the
  sign-off table rates by it. Keep the label that names the measurement, as the
  voltage divider's spec does:

  ```python
  at_most(
      3 * sigma(dividers.voltages["out"] / condition().vdd) / target,
      r().max_ratio_3sigma,
      label = "ratio_3sigma",
      holds = "RESISTOR_SIZE",
  )
  ```

  State it only where the resistors set the statistic, not on an offset that a
  resistor without DC current leaves alone, and with every evaluation of the
  limit, before and after layout and at every condition, as the table reads one
  that states it at only some as holding nothing. The checker refuses it on a
  value that is no spread, `sigma(...)` scaled, multiplied, divided, converted
  or its absolute value, as a mean or a spread shifted, and on a geometric
  spread, `geometric_sigma`, and the expectation core alike, and on a limit
  without an upper bound (`at_least`). A spread is never negated, by a negative
  target either (take `abs`; [bench_format.md](bench_format.md#a-spec)), so it
  can't pass a limit by its sign. The upper bound of `at_most`, `between` or
  `within` is what holds the guideline.

- Every spec says whether its block has DC states, which checks of its layout
  read: `dc_states`, each a testbench of one of its bench's fixtures at the
  inputs its tests use, exactly one of them, a lone one too, `typical = True`;
  or `no_dc_state = "why"`, as the inverter's does (CMOS logic, no current at
  rest but leakage). The checker refuses a spec that says neither, or both, or
  doesn't mark exactly one state typical. The mirror bank's typical state holds
  the reference current in and the outputs at the middle of their range, as its
  ratios' test simulates the bank:

  ```python
  "nominal_outputs": dc_state(
      testbench(bench().held, level = middle),
      typical = True,
  ),
  ```

  The symmetry test simulates the typical state at the nominal condition, with
  the schematic under test, for each device's current, and compares the drops in
  the wiring of the block's matched groups of MOSFETs at those currents; the
  electromigration test simulates every state at its use's temperature and
  supplies, at every MOSFET corner with every passive corner, as wear follows
  the largest current that a block sustains (declare the states that carry it,
  as the current DAC declares full scale both ways); the children test checks
  the blocks that every state's testbench places. A block that has no DC
  operating point, such as a clocked comparator, refuses, and its exceptions
  file, where a group asks for the drops, names them in an `unchecked` entry
  with why (`check: "drops"`, see [BUILD](#build)); otherwise its symmetry test
  fails, as it does when the typical state leaves a group's members off, unless
  its exceptions file lists the group under `drops`.

- Every spec also says whether its block switches, which the electromigration
  test reads: `activities`, each a period of its activity,
  `activity(fixture, stop = ..., step = ..., period = ...)`, a testbench of one
  of its bench's fixtures driven as its use drives it without pause, the
  transient that simulates it and its period, the transient's last, or
  `no_activity = "why"`, as a block biased at DC does
  ([bench_format.md](bench_format.md#a-spec)). The inverter cycles its input at
  its use's rate, two periods, the first from the initial operating point:

  ```python
  "cycling": activity(
      testbench(bench().cycling, period = period),
      stop = 2 * period,
      step = q("1e-12 s"),
      max_step = q("5e-12 s"),
      period = period,
  ),
  ```

  Declare the activities that carry the most current that the use sustains, each
  wire's, as the comparators declare a run of one decision of either sign at
  either end of their input range. The test simulates each at its use's
  conditions with the block's devices placed in the testbench, each terminal
  through a 0 V source, and holds each wire over the period to the PDK's limits;
  the children test checks the blocks that every activity's testbench places.
  ngspice simulates the whole transient but stores it only from two greatest
  steps before the period, all that the checks read. It stores the whole
  transient instead where `max_step` is unstated and `step` isn't below a
  fiftieth of `stop` by more than rounding (ngspice's default greatest step,
  which the deck otherwise states as the step), where the two steps reach back
  to 0 or are within rounding of the period's start, where a time is outside
  1e-250 to 1e250 s, and where a line of the PDK's startup file isn't
  `set ngbehavior=<word>`. A logic input, which a use drives from a gate, is
  driven in the activity by gates, `COPIES` copies of the gate that it drives,
  between the bench's ideal source and the input, a fixture's element
  `driver(dut())`, as the inverter's `cycling` places it, or of a child of the
  block that the input drives, `driver(dut(), child = part("X1"))`, as the
  buffer's places its first stage's. A gate of several inputs names the input
  that the activity cycles, through which its copies are chained,
  `driver(dut(), input = "a")`, and its fixture holds each copy's other inputs
  with the block's own, on one net, at the level where the cycled input decides
  the output: a NAND2's `b` high, a NOR2's low
  ([bench_format.md](bench_format.md#fixtures)). The tests' benches keep their
  ideal edges, from which their limits are stated.

- A block whose schematic has a differential pair at its inputs, two input ports
  on the gates of a source-coupled pair that its `symmetric`, `mirrored` or
  `differential_pair` intents pair with each other (directly, in a block on its
  axis, or through a placed child whose explicit `differential_pair` connects
  directly to two inputs), says which of its states and activities hold each
  input above the other, which puts the pair's whole tail through one side, or
  why its use holds neither: `steered = port("inp")` in the hook's declaration,
  `dc_state(...)` or `activity(...)`, with the input that it holds high, or
  `no_steering = "why"` in `spec(...)`
  ([bench_format.md](bench_format.md#a-spec)). The preamplifiers' DC states hold
  their inputs half the supply apart, as a SAR holds them while its residue is
  large; the comparators' activities run a large input of each sign; the
  switched-capacitor stage's amplifiers' activity slews up and down in turn, as
  their use does, marking both inputs; a follower whose use states no rate
  refuses. The preamplifier's ([preamp.spec](../blocks/preamp/preamp.spec))
  holds inp half the supply above inn, the whole tail through outn's load:

  ```python
  large = r().large_input_per_supply * condition().vdd

  spec(
      dc_states = {
          "steered_outn": dc_state(
              testbench(bench().inputs, held = large),
              steered = port("inp"),
              doc = "...",
          ),
          ...
      },
      ...
  )
  ```

  as the double tail's activities of a large input of either sign do,
  `steered = port("inp")` and `steered = port("inn")`.

  The electromigration test fails, whatever its check measured, where an input
  of a pair is held high by no marked hook and the spec doesn't refuse, and
  where a mark or a refusal has no pair to answer for; its report says how the
  pair splits its current at each steered DC state. A steered state that is the
  typical state's testbench with its inputs' DC values moved shares its
  simulator sessions.

### Extracted wiring coupling

Classify victims with `sensitive(net("net"))` and switching nets with
`aggressor(net("net"))` in the schematic's `intents`; bias ports and clock ports
supply those defaults. A spec reads a victim's coupling as
`layout().coupling["ibias"]`, a pure query, with no declared solver work, as the
mirror bank's spec adds its aggressors':

```python
"coupling": test(
    expect = [
        at_most(
            sum(abs(layout().coupling["ibias"])),
            r().max_ibias_coupling,
            label = "ibias_coupling",
        ),
    ],
),
```

It gives extracted wiring capacitance in farads by aggressor; for a mirrored
victim each aggressor's signed coupling difference to the two sides. The victim
and its image are excluded as aggressors. Before layout each value is zero; an
unknown or unclassified victim is still an error. The spec supplies swings,
weights and limits, as the double tail weighs each aggressor's coupling by its
swing, a formula's dict by key (`sum(abs(layout().coupling["inp"]) * swings)`);
the classification alone adds no acceptance target or routing constraint. State
whether a limit is application-derived or a fixed regression ceiling, and retain
the behavioral checks that measure the effect. See
[intents.md](intents.md#sensitive-nets-and-aggressors) and the mirror bank and
double tail for checked examples.

### How much of the wiring a simulation has

The spec check after layout and the sign-off checks, such as the voltages',
simulate the netlist extracted from the layout, where a wire can be hundreds of
resistors and capacitors. `pex`, of a `ledare_block`, a `ledare_variant` or a
`ledare_sweep`, states how much of that wiring its simulations have:

| `pex` | What the simulations after layout have |
| -- | -- |
| `"full"` | The whole extraction. The default with a layout. |
| `"reduced"` | Smaller passive circuits in place of parts of the wiring, which keep the contacts that matching depends on. |
| `"aggressively_reduced"` | Coarser ones, which can move those contacts too. |
| `"capacitance_only"` | All the capacitance between wires, and no resistance: each wire is one node. |
| `"none"` | No extracted wiring: the only level without a layout. `pex_overrides` can then name blocks below it ([Variants](#variants)). |

To explore sizes faster, state it on the sweep, and confirm the candidates in a
sweep without it:

```python
ledare_sweep(
    name = "widths",
    block = "//blocks/power_switch",
    pdk = "sky130A",
    pex = "reduced",
    variants = grid(...),
)
```

All three are approximations. Use `"reduced"` for sizing,
`"aggressively_reduced"` to compare more candidates in the same time, and the
full extraction for a decision that is close or that rests on the difference
between two matched outputs. On a 12-bit SAR converter, simulation took 19 %
less CPU time at `"reduced"` and 30 % less at `"aggressively_reduced"`, which
changed 3 of 97 output codes by one count each. A large buck stage took up to 65
% less at `"reduced"`, and small blocks save little: a block that isn't worth
reducing keeps its full extraction. Nothing bounds the error of a figure, and a
figure near its limit can fall on its other side.

`"capacitance_only"` is the fastest: a charge pump took 47 % less CPU time
without its wires' resistance, and 28 % less at `"aggressively_reduced"`. No
voltage drops along a wire and no signal is delayed by its resistance, so a
layout usually looks better than it is: one charge pump that lost too much
voltage, 39.6 mV, passed at 26.3 mV. Resistance also damps, so a figure can look
worse too: an amplifier's phase margin fell from 69° to 65°, and a clocked
comparator's edges, undamped, rang under the trapezoidal rule, which a figure
that rectifies or squares a current takes in. Use the level where the wiring's
resistance isn't in question, as when trying out a schematic's sizes or testing
a flow. Don't use it to judge a layout, to size a switch or a supply's wires, or
for a tapeout: a guideline on a supply's wiring that a limit of the spec holds
is Unchecked with it. A wire that a loop break cuts keeps its resistance.

What a level leaves as it is:

- Every device is simulated as extracted, each finger and each capacitor unit
  with its own parameters, and every loop break finds the wire that it cuts
  whole.
- DRC, LVS, the symmetry check, and a spec's `layout().area`, `layout().width`
  and `layout().coupling` read the full extraction or the layout.
- The spec check before layout has the schematic, with no wiring at any level.

A target that states a level is signed off with it. Its report records the level
and how much smaller the netlist was, and what is made of the report says so:
the spec test, the sign-off table after the rating of the spec and of each
guideline that a limit of the spec holds, and for the checks that read
sign-off's simulations once above its lines, a sweep's table below it, a
datasheet's column heading, and a look's tables. A variant doesn't take its
block's level: it states its own, or has the full extraction.

Where a figure is worse after layout than before, a look can say which of the
wiring makes it so ([looks.md](looks.md#which-wiring-changes-a-figure)).

### Gradients across the die

Monte Carlo mismatch is random per finger; nothing in it depends on where a
finger is. What common centroids, interdigitation and cross-coupled quads cancel
is a gradient across the die: a threshold voltage or a current factor that
changes steadily with position. A spec whose block draws them for an offset, or
whose offset a gradient across its layout would move, declares its offset
measurements under gradients, as the folded cascode's spec does
(folded_cascode.spec), of its bench's AmplifierOffset, `offset`, its budget a
formula of the spec's,
`gradient_budget = 0.1 * r().max_offset_3sigma_per_full_scale * full_scale`:

```python
"gradient": test(
    measures = [cases := gradients(bench().offset)],
    expect = [
        at_most(
            threshold_sensitivity(cases.offset),
            to(gradient_budget / process().threshold_gradient, "m"),
            label = "offset_per_threshold_gradient",
        ),
        at_most(
            current_factor_sensitivity(cases.offset),
            gradient_budget / process().current_factor_gradient,
            label = "offset_per_current_factor_gradient",
        ),
    ],
),
```

`gradients(...)` prepares sixteen conditions, each with a `Gradient` of
threshold or current factor, of NMOS or PMOS fingers, along x or y, both ways,
about the centre of the block's cell; a sensitivity is the measurement's change
per V/m of threshold gradient (a measurement in volts gives metres: 1 µm is 1 µV
per mV/mm) and per %/mm of current factor, for each polarity along x and along
y, and `threshold_sensitivity` and `current_factor_sensitivity` add the two
polarities' worst directions. Several measurements that one simulation gives, by
key, are each key's, `each(threshold_sensitivity(cases.normalized_ratios))`,
such as the mirror bank's four outputs' ratios. Neither PDK publishes a
gradient, so the size is an assumption about the process, which every spec reads
from `blocks/process.txtpb` (`ledare.spec.ProcessGradients`), per PDK (10 mV/mm
and 1 %/mm), so that the blocks of one die assume one process. The limit is the
spec's: the share of its budget that it gives each gradient over the gradient
assumed, a tenth of its budget for the random offset at 3 sigma in every spec so
far, said beside it ([the blocks' table](../blocks/README.md#gradients) lists
each block's). The measurement should be cheap and precise to well below the
effect: the folded cascode's offset from an operating point (its bench's
`offset`, an AmplifierOffset), not a step search. A clocked comparator has no
operating point to give it, and its step search over decisions is good to its
step, 2 mV, where a gradient moves its offset by microvolts: its bench finds the
offset from where the latch's regeneration starts instead (the StrongARM's
bench's `regeneration`, the library's RegenerationOffset, from
`analysis.regeneration_offset`), with cycles centred on it, and a test of the
type on the bench's fixture checks that under gradients, and with an offset 5 mV
from zero, the decisions change within a microvolt of it
(`strongarm_offsets_test.py`).

The block needs a layout: the spec check after layout reads the cells that the
block's layout action drew and finds each extracted device in that cell, whose
fingers it shifts by their places, each with a source at its gate for the
threshold, or its instance multiplier scaled for the current factor. The check
before layout reads none of the block's layout, so it leaves the test to the
check after layout, prints it as Unchecked and passes; the gradients' figures
are the extracted netlist's alone. A target without a layout leaves the test
Unchecked, as nothing of it is drawn. A Monte Carlo sample under a gradient is
the same sample as without one to first order: a device of several fingers
written a finger at a time takes its fingers' random values, whose sum is the
whole device's.

### What the block costs

A sweep, or an agent's search, ranks variants by the spec alone, so the spec
states what the block may cost as well as what it must do: without limits on its
area and power, the biggest variants tend to win. Every block's spec bounds its
power, and its area once it has a layout: until then its sweep ranks variants
without an area cost, which is acceptable for work that isn't silicon-ready.
Derive them, like the other limits, from where the block is used, as its README
describes it: the room that a parent or a floorplan leaves it, what its load
needs, or the current that its design is for. Where nothing gives a budget, the
limit is what the block takes, the worst over the spec's conditions before and
after layout, with a quarter more, and its comment in the requirement file says
so, with what the block took, so that a change that needs more raises it with
its reason. [The blocks' table](../blocks/README.md#area-and-power) lists each
block's limits and where they come from.

- **Area.** `layout().width` and `layout().area` are the size of the layout that
  the block's layout draws from its parameters: its cell's bounding box, over
  every shape, pin and placed block, as a parent places it, in meters and square
  meters. The spec check after layout reads it from the cells that the block's
  layout action (`:<block>_<pdk>_layout`) drew, when a test first asks, so a
  layout that outgrows its limit fails `:<block>_<pdk>_postlayout`. The check
  before layout reads none of the block's layout: it leaves a test that reads
  the size to the check after layout, prints it as Unchecked and passes, so it
  builds and runs whether or not the layout draws. A layout that can't be drawn
  fails its layout action and the checks after it. Give the size a test of its
  own, without measures, as below: the spec's checker refuses a test that reads
  it and measures anything, so that the check before layout loses no measure
  when it leaves the test out. The double tail stands on the capacitor array's
  top edge, so it is no wider than the array's column, and no floorplan gives it
  more room than its cell had, with a quarter more
  (`blocks/double_tail/double_tail.spec`):

  ```python
  "area": test(
      expect = [
          at_most(layout().width, r().max_width, label = "width"),
          at_most(layout().area, r().max_area, label = "area"),
      ],
      doc = "The width and area of the layout that the layout generator draws.",
  ),
  ```

  They are quantities in meters and square meters; each length's value is the
  double nearest to its nanometers (`units.nm_to_m`), and the requirement states
  its width in µm, `{ value: 37.575 unit: "um" }`, into which the expectation
  converts it exactly, so that a cell exactly as wide as its limit meets it.
  Where a limit is room that another block gives, both blocks' requirements take
  it from one place, a `.bzl` file that their BUILD files load, and the giver's
  spec holds it too: the column width of `SAR_ADC`
  (`blocks/cdac/requirements/sar_adc.bzl`) is the comparators' `max_width` and
  the capacitor array's `min_width`, so that a narrower array can't leave the
  comparator a column that it no longer has. Datasheets and sweeps' tables give
  the limits in µm and µm². A target without a layout has none to measure, and
  no area limit until it has one: its check leaves a test that reads its size
  Unchecked, as nothing of it is drawn, and an area test that it passed would
  claim nothing.

- **Power.** A bench measures it, and the spec bounds it with a fixed limit: the
  supply current where the block idles (the folded cascode's bench measures it
  with an OperatingPoint of the testbench's supply source,
  `currents = [source("VDD")]`, the source's current into the circuit, ngspice's
  negated); for a block that switches, the energy that a cycle takes from the
  supply, its current (`result.i("VDD")`) over the cycle of a transient
  (`analysis.integral`) at the supply's voltage, and for a clocked block from
  its clocks' drivers too, the charge that each clock's source drives in
  (ComparatorCycles' `clock` and `other_clocks`; in a type of your own,
  `analysis.driven_charges`); and for a block without a supply, what it costs
  what drives it, the current that it draws through its ports or the capacitance
  that it presents. A limit relative to the parameters, such as the OTA's supply
  current within 20 % of its bias current times 1 + `tail_ratio`, checks that
  the bias works, but a variant with twice the bias passes it; keep it for that,
  and add the budget, as the OTA's spec does, 33 µA in its requirement files
  ([ota.spec](../blocks/ota/ota.spec)):

  ```python
  at_most(
      supply_current.currents["VDD"],
      r().max_supply_current,
      label = "supply_current_budget",
  )
  ```

  A budget bounds a measurement only from above, so a broken measurement (a
  current's sign, an integral's window) passes it. Where a bench measures a cost
  that nothing else checks, bound it from below too, by what physics gives: a
  gate's cycle takes at least its load's C V², as the supply charges the load
  once, and a comparator's decision more than its output's load's
  (`inverter.spec`, `strongarm.spec`).

Label them `area`, and `width` where a floorplan gives the room;
`supply_current_budget` and `energy_budget`; for a block without a supply,
`current_budget` and `capacitance_budget`; and for a block that passes a supply
on, the drop that its use's current makes from port to port, `drop_budget`
(`power_switch.spec`), so that they read alike across blocks. That drop holds a
guideline of the PDK's on the wiring of a supply or ground too, which the
sign-off table rates: say so with the limit, `holds = "SUPPLY_WIRING"`, as the
power switch does. State the drop positive, from the supply's side, its port
above the load's, as the expectation core refuses one below zero by more than
the simulator's noise, 2 uV, twice ngspice's vntol, and bound it from above
(`at_most`, `between`, `within`). The checker checks only that it is of a
voltage's dimension, a sanity check of its unit: that it is a drop of the supply
at the use's current, its wiring included, is yours to assert, as the power
switch's ([power_switch.spec](../blocks/power_switch/power_switch.spec)):

```python
at_most(
    condition().vdd - on.voltages["vvdd"],
    r().max_drop_per_supply * condition().vdd,
    label = "drop_budget",
    holds = "SUPPLY_WIRING",
)
```

A floor that checks a cost's measurement has the measurement's plain name, as
`supply_current` checks the OTA's bias: `energy`, `capacitance`.

## Layout

A block's layout is its [stick diagram](stick_format.md), `<block>.stk`: a text
of its rows and routing, which its BUILD names (`layout = "inverter.stk"`) and
the framework's build actions draw, with no Python of the block's
([layout.md](layout.md#drawing-a-block-from-its-stick-diagram)). Where a diagram
can't state the routing, as routes that the sizes choose between, read from the
placed rows and the PDK's figures, the block's layout is a procedural layout
instead, `<block>.stk.star`, a Starlark script that builds the same IR by a
program (`layout = "<block>.stk.star"`), which the same actions draw, as
`double_tail_procedural`'s is ([procedural_layouts.md](procedural_layouts.md)).
A block that places other blocks draws from a stick diagram too, which places
them in rows of cells, as the buffer and the DAC comparator do (see
[Blocks of blocks](#blocks-of-blocks)), or from a script, whose rows of cells
place them alike
([procedural_layouts.md, Rows of cells](procedural_layouts.md#rows-of-cells)). A
block draws its resistors and capacitors in rows too, as the capacitor array's
script does. A block's layout is one of these two kinds, never Python. The
inverter's diagram:

```python
gf180 = pdk() == "gf180mcuD"
sky130 = pdk() == "sky130A"
well_tap = p().well_tap_between_rows

layout(
    interface = interface(
        exports = [
            expose(port("a"), a_pin),
            expose(port("y"), y_pin),
            expose(port("vdd"), vdd_pin),
            expose(port("vss"), vss_pin),
        ],
        guarantees = [
            abut("left", "right"),
            reaches(port("a"), to = "top"),
            reaches(port("y"), to = "top"),
        ],
    ),
    frames = [
        frame(
            columns = [
                a_pin := column(net("a"), to = ["top", "bottom"]),
                vdd_pin := column(net("vdd"), to = ["top", "bottom"], when = sky130),
                left_end(vdd, pmos, well, nmos, vss),
                vdd_pin := column(net("vdd"), to = ["top", "bottom"], when = gf180),
                y_pin := column(net("y"), to = "top"),
                right_end(vdd, pmos, well, nmos, vss),
                vss_pin := column(net("vss"), to = ["top", "bottom"]),
            ],
            rows = [
                vdd := rail(net("vdd"), contacts(pmos), vdd_pin, to = ["left", "right"]),
                pmos := row(
                    "MP",
                    below = [
                        t_y_pmos := track(wire(net("y"), among(contacts(pmos), y_pin))),
                        t_a_pmos := track(wire(net("a"), gate(pmos), a_pin), when = well_tap),
                    ],
                    sd = "up",
                ),
                t_a := track(
                    wire(net("a"), gate(pmos), gate(nmos), a_pin),
                    when = not well_tap,
                ),
                well := rail(net("vdd"), vdd_pin, to = ["left", "right"], when = well_tap),
                nmos := row(
                    "MN",
                    above = [t_a_nmos := track(wire(net("a"), gate(nmos), a_pin), when = well_tap)],
                    below = [t_y_nmos := track(wire(net("y"), among(contacts(nmos), y_pin)))],
                    sd = "down",
                ),
                vss := rail(net("vss"), contacts(nmos), vss_pin, to = ["left", "right"]),
            ],
        ),
    ],
    statements = [
        single_cuts([net("vdd")], when = gf180),
        single_cuts([net("a"), net("vdd")], when = sky130 and well_tap),
    ],
)
```

- `rows` are read from the top down. `rail(net, ...)` is a row of taps with its
  metal 1 rail, and its `contacts(pmos)` straps that row's contacts on its net
  to it; `row("MP", sd = "up")` a row of transistors, its pattern naming its
  devices left to right (`|` makes two halves that are mirror images,
  `row("M1 | M2")`), `sd` the side of the row away from its gate contacts. The
  schematic and the parameters size the devices and count their fingers.
- `track(wire(...))` is a horizontal wire, on m2 unless `layer` says otherwise,
  between the rows where `rows` lists it, or over a row's outline where the
  row's `above` or `below` lists it. A wire lists what it joins: a row's
  contacts on the wire's net (`contacts(pmos)`), its gate straps on it
  (`gate(pmos)`), a column (`a_pin`). The list isn't ordered: `a_pin` stands
  left of the gates because `columns` writes it left of the rows' ends. `among`
  holds a column among the contacts (`among(contacts(pmos), y_pin)`: `y_pin`
  lands on the drain), and `in_order` would hold one on a side of them. Two
  rows' contacts, or gate straps, that face each other on one wire share a via
  where they stand aligned, as the inverter's gates do, and else are joined as
  the lowering chooses (see [Wires and joins](stick_format.md#wires-and-joins)).
- `columns` are read left to right: `column(net)` is a vertical wire on m3, run
  on to the cell's edges by `to` and exported in `interface(exports = [...])`;
  `left_end` and `right_end` are the rows' ends, which a column stands within or
  beyond as written. A rail lands each column that it lists, and its metal 1
  runs on to one beyond its ends, and on to the cell's sides by `to`.
- `when` makes an entry exist only in the variants where its condition holds, a
  formula bound at the top from the parameters (`p()`) and the PDK (`pdk()`):
  the well tap between the rows that `well_tap_between_rows` asks for, and
  `vdd`'s strap within the rows' ends on gf180mcuD and beyond them on sky130A,
  one label written for each, as at most one exists in a variant.
- `statements` state what the layout needs of the lowering and the cell:
  `abut("left", "right")` keeps the boundary rule at those sides, so that a
  parent may abut the cell there, and the rails of cells abutted there meet
  where they stand at one height (see
  [Cells that abut their neighbours](layout.md#cells-that-abut-their-neighbours));
  `single_cuts` keeps one cut at the vias of those nets, whose reasons the
  exceptions file gives. The cell states nothing for the buffer, which routes
  over it on m3 and m4, where its fill gives way in the buffer's layout (see
  [Fill](layout.md#fill)). [stick_format.md](stick_format.md) defines every
  word.

The lowering sizes and places the wires by the PDK's rules on the placed rows,
and a diagram that it can't draw fails at the diagram's places.
`:inverter_<pdk>_stick` shows each build step's outputs, and
`:inverter_stick_edit` edits the diagram's tracks
([layout.md](layout.md#drawing-a-block-from-its-stick-diagram)).

- A block made of blocks places them in its diagram's row of cells, each the
  cell that the child's own layout drew (see
  [Blocks of blocks](#blocks-of-blocks)); a row of resistors or of a capacitor
  among a diagram's rows (`resistors(...)`, `capacitors(...)`), or a script's,
  draws PDK resistors and MIM capacitors where the routing takes their terminals
  (see [ledare/tests/passives_fixture](../ledare/tests/passives_fixture)).
- A layout error names the nets of a short or an open, and shows the rows'
  description; see [When a layout fails](layout.md#when-a-layout-fails).
- The layout is one cell named after the schematic's module, with the cells of
  the blocks it places. Its GDS names a cell's nets by their schematic names: a
  net with a pin by its pin's label, and every other net by one label, on its
  metal or, where it has none, as a series node drawn without a contact, on its
  diffusion; a net only of poly or of a well has no label. So the extracted
  netlist has the schematic's net names; extraction checks them: each extracted
  transistor must be on the nets its schematic device is on.

[layout.md](layout.md) describes all of it, [stick_format.md](stick_format.md)
the diagrams and [procedural_layouts.md](procedural_layouts.md) the scripts.

### Looking at a layout

DRC and LVS say whether a layout is right, but not why it is big, where a wire
runs or what a fix would change. Look at it: every block with a layout has a
target per PDK that renders it as a PNG, with the PDK's layer colours and every
level of the hierarchy:

```sh
bazel build //blocks/inverter:inverter_sky130A_render
# writes bazel-bin/blocks/inverter/inverter_sky130A.png
```

The targets are tagged `manual`, so `bazel build //...` skips them; build them
by name. They also work for blocks that fail DRC, LVS or their post-layout spec,
but not for one that fails the checks of `finish` (a short, an open, a missing
pin), which has no GDS; its error gives the places in um, in the cell's frame,
and the rows' description.

To zoom in, or to render another layout, run the PDK's render target directly.
It prints the cell's extent in micrometers, the coordinates `--window` takes,
and the cells it instantiates. Build the layout target explicitly first so the
GDS is present even when the render target was served from cache:

```sh
bazel build //blocks/strongarm:strongarm_sky130A_layout
bazel run @ledare//pdks/sky130A:render -- \
    --gds=bazel-bin/blocks/strongarm/strongarm_sky130A.gds \
    --out=scratch/strongarm.png --window=0,0,8,8 --size=1200
```

Each PDK package provides a `:render` program bound to its PDK's runfiles
manifest, descriptor, and KLayout layer properties (carrying only what rendering
reads, with no simulator models or model bins). A project that uses Ledare as a
Bazel module runs Ledare's bundled PDKs as `@ledare//pdks/<pdk>:render` (for
example, `@ledare//pdks/gf180mcuD:render` or `@ledare//pdks/sky130A:render`;
inside a Ledare checkout, `//pdks/<pdk>:render` is equivalent). A project with
its own `ledare_pdk` target declares one in its PDK package with
`ledare_pdk_render` (its `layer_properties` `.lyp` file is resolved through the
manifest and does not need to sit beside `PDK_ROOT`):

```starlark
load("@ledare//ledare:pdk.bzl", "ledare_pdk_render")

ledare_pdk_render(
    name = "render",
    pdk = ":my_pdk",
)
```

`--cell` renders another cell of the GDS, such as an instantiated block's, and
`--layer-properties` overrides the `.lyp` file for one invocation (the bound PDK
itself cannot be overridden with `--pdk-manifest`). Relative paths are relative
to where `bazel run` was invoked. Labels, such as pins' net names, are too small
to read unless zoomed far in. The descriptor's pin layers are visible even where
the PDK's layer properties hide them.

To pan and zoom, look at the GDS view: one HTML page with everything inline,
which opens from `bazel-bin` in a browser and shows in a T3 Code reply given its
path. Drag to pan, pinch on a trackpad or touch screen, use `Ctrl`/`⌘` + wheel,
or use `−` / `Fit` / `+` to zoom, and **Fit** shows the whole layout again. The
layers look as in KLayout, by the PDK's layer properties, in the same colours,
stipples, and `.lyp` groups as the PNG. As in the PNG, the fill's marks start
hidden and the pin layers shown. The bar reads the layout's dimensions and the
pointer's place in µm, and labels are drawn at a readable size at every zoom.
Each block's `<block>_<pdk>_gds_view` runs the unified viewer in Mask-only mode
with the block's cells and circuit metadata, so its sidebar also lets you
inspect and highlight **Devices**, **Nets**, and **Ports** (including nets
routed inside placed child blocks) directly on the finished mask. The **Ports**
tab appears whenever circuit data is supplied (staying hidden on geometry-only
standalone GDS views), lists declared port groups (collapsible) and ungrouped
ports in schematic declaration order regardless of layout mirroring, outlines
all pin shapes of a port (preserving split pins as separate boxes), and flags
ports whose finished pin geometry is missing:

```sh
bazel build //blocks/inverter:inverter_sky130A_gds_view
# writes bazel-bin/blocks/inverter/inverter_sky130A_gds_view.html
```

The page shows the filled GDS, the file that goes to the foundry. Its targets
are tagged `manual`, as the render's are. Any standalone GDS file (without
Ledare cell/circuit metadata) opens in the same unified viewer via
`@ledare//ledare/view/layout:gds_view` (or
`@ledare//ledare/view/layout:layout_view --gds=...`), hiding the tab bar and
inspector automatically:

```sh
bazel run @ledare//ledare/view/layout:gds_view -- path/to/file.gds --output=scratch/file.html
```

`--layer-properties=<file.lyp>` gives the layers a KLayout look; without it,
each is coloured by its number. `--fragment` writes the view alone, one element
with its style, script and data, for another page to hold beside other views.
`--height` sets its height in pixels. Its root element's id is the file's name
and a hash of the file's bytes and the options, so views of different files, or
of one file at different heights, never restyle each other. Two views of one
file with the same options get the same id and the same look; a page that must
tell them apart gives each its own `--id`.

A host page that embeds a layout fragment can drive its highlight
programmatically through `root._layoutView.focus(spec)` (`focus(null)` to clear
without resetting the camera or switching mode):

- **Spec keys** (all optional, any combination; malformed types, non-finite
  numbers, wrong tuple lengths, or unknown keys throw a `TypeError` naming the
  key before mutating state):
  - `nets`: `string[]` — top-level net names; child-cell nets (e.g. `"XC/outp"`)
    are not addressable and go to `missing.nets`.
  - `devices`: `string[]` — top-level device or instance names; a placed block's
    device by the path of its instances, such as `"X1/M3"`, highlights `"X1"`'s
    footprint (`"X1"` in `shown.devices`, `"X1/M3"` in `missing.devices`).
  - `layer`: `string | null` — Ledare layer name (e.g. `"m1"`, `"diff"`, `"li"`,
    `"mcon"`). Resolves only conductor and device layers present in the scene's
    palette (`nwell`/`pwell`/`dnwell` are excluded from net-highlight polygons
    and land in `missing.layer`; on `gf180mcuD`, `diff`/`tap` and
    `poly`/`resistor` share a palette index). Filters `nets` when `nets` is
    given, or highlights the layer alone when neither `nets` nor `devices` is
    given; when given with `devices` alone, the devices stay shown in full and
    `layer` goes to `missing.layer`.
  - `boxes`: `[x0, y0, x1, y1][]` — top-cell coordinates in nm; boxes at least
    partly inside the layout extent (plus margin) are outlined over a dark halo
    even when polygons also matched, while boxes outside go to `missing.boxes`.
  - `cellBoxes`: `{ cell, boxes }` (or an array of them) — boxes in `cell`'s own
    nm frame mapped to every placement of `cell`. `cell: ""` (or `topCell`)
    matches the top cell; otherwise matches top-level `instances` by cell name
    first, then by instance path, then falls back to a bounded GDS hierarchy
    walk (setting `shown.truncated = true` if capped at 1024 placements / 8192
    visits). A cell with no placement, or none of whose boxes lands in the
    layout at any placement, is in `missing.cells`; a transformed box outside
    the layout goes to `missing.boxes`, once for each placement that puts it
    there.
  - `points`: `[x, y][]` — top-cell coordinates in nm, drawn directly in the
    canvas as a gold square over a dark halo; points outside the layout extent
    go to `missing.points` and are left out of `shown` and `reveal`.
  - `reveal`: `boolean` — pans and zooms with 1.5× padding and a 2 µm minimum
    window, framing `points`/`boxes`/`cellBoxes` alone when any matched (keeping
    nets and devices lit as context) or the matched set shapes otherwise, and
    keeping corner markers inside the canvas.
- **Return value:**
  `{ shown: { nets, devices, layer, cells, boxes, points, truncated }, missing: { nets, devices, layer, cells, boxes, points } }`.
  `shown.boxes` and `shown.points` count what is drawn. `missing.boxes` and
  `missing.points` hold coordinates, every one in the top cell's frame in nm: a
  `boxes` or `points` entry as given, a `cellBoxes` box as transformed to the
  placement that puts it outside. The layout extent's margin is 5% of its larger
  span, at least 0.2 µm and at most 1 µm.
- **Mode, clearing and events:** a non-null `focus` switches to Mask when a mask
  is present; a call that matches nothing clears the previous focus while
  staying in Mask and leaving the camera untouched. `focus` never emits
  `ledare:select`. When anything but the host's own `focus` call ends a host
  focus (Escape, `Unpin (Esc)`, a click on an item in the side lists, a net
  chip's jump, a tap on the canvas in Logical or Proportional, a sibling view's
  `ledare:select` of a part or net, or a call of `pin`; canvas clicks do nothing
  in Mask), `root` dispatches `ledare:focus` with `detail: null`
  (`bubbles: true, composed: true`), once. Ending it by Escape, Unpin or an
  empty tap sends no null `ledare:select` to sibling views.

For blocks drawn from a stick diagram (`.stk`) or procedural layout
(`.stk.star`), `:<block>_<pdk>_view` writes an interactive layout view,
`<block>_<pdk>_view.html`, that transitions between **Logical**,
**Proportional**, **Mask**, and **Interface** modes on one Canvas 2D viewport
with KLayout layers, devices, nets, **Ports** (declared pins, port groups,
forwarding, and `connect` / `MUST BRIDGE` requirements), **Iface** (published
landmarks, abutting edges, mating offers, continuable ends, and placed child
boundaries), statements, and lowering choices (and a plain-text summary in its
`summary` output group):

```sh
bazel build //blocks/ota:ota_sky130A_view
# writes bazel-bin/blocks/ota/ota_sky130A_view.html
bazel build --output_groups=+summary //blocks/ota:ota_sky130A_view
# also writes bazel-bin/blocks/ota/ota_sky130A_view_summary.txt
bazel build --output_groups=fragment //blocks/ota:ota_sky130A_view
# writes bazel-bin/blocks/ota/ota_sky130A_view_fragment.html
```

In Logical and Proportional, hover a via, or the header of a column, a track or
a row, to see what limits it, and click to keep it. An item of a
[`left_to_right` or `top_to_bottom`](stick_format.md#stating-a-choice) also
shows its whole list: one line along the list with a tick at each item, a white
one at the item that you are on. The panel below says which item it is, as "2 of
5 in" and the list. A list of a column and contacts shows when you hover the
column.

The standalone block layout and Mask-only GDS pages fill the browser viewport
and scroll in short windows. Inline T3 Code views and full layout fragments
default to 640 pixels high. The `layout_view` command's `--height=<px>` option
sets a fixed height.

Every block view target (`<block>_<pdk>_parameters_view`,
`<block>_<pdk>_schematic_view`, `<block>_<pdk>_view`, `<block>_<pdk>_gds_view`,
`<block>_<pdk>_bench_view`, `<block>_<pdk>_prelayout_verification_view`,
`<block>_<pdk>_verification_view`, and `<block>_<pdk>_signoff_view`) exposes its
view alone in its `fragment` output group (`--output_groups=fragment`, writing
`<name>_fragment.html`, or
`<block>_<pdk>_prelayout_verification_view_fragment.html` on a block without a
layout where `<block>_<pdk>_verification_view` aliases its prelayout view). To
show all available views of a block or variant together on one tabbed page,
build its built-in `manual` `<block>_<pdk>_info_view` target:

```sh
bazel build //blocks/miller_ota:miller_ota_sky130A_info_view
# writes bazel-bin/blocks/miller_ota/miller_ota_sky130A_info_view.html
bazel build --output_groups=fragment //blocks/miller_ota:miller_ota_sky130A_info_view
# writes bazel-bin/blocks/miller_ota/miller_ota_sky130A_info_view_fragment.html
```

`<block>_<pdk>_info_view` composes every available view for that target on
`<pdk>` in order — **Schematic** (first and active by default for drawn `.schi`
blocks and their variants; omitted cleanly for `.schi.star` scripts),
**Parameters & Requirements**, **Layout** (when the block has a layout),
**Verification** (when the block has a spec), and **Signoff** — under one
top-level tab bar (`@ledare//ledare/view/tabs:tab_view`), with Alpine supplied
once and matching `data-probe-group` across every tab (including Parameters &
Requirements' device chips and Signoff's embedded Mask layout). In a standalone
browser, the Schematic and Layout tabs fill the space below the tab bar, with
document scrolling in short windows. An explicit `--height` on a drawing
fragment still sets a fixed height. Inline T3 Code views use the fragments'
configured heights. To compose a custom subset of fragments manually, invoke
`@ledare//ledare/view/tabs:tab_view` directly:

```sh
bazel build --output_groups=fragment \
  //blocks/miller_ota:miller_ota_sky130A_schematic_view \
  //blocks/miller_ota:miller_ota_sky130A_parameters_view \
  //blocks/miller_ota:miller_ota_sky130A_view \
  //blocks/miller_ota:miller_ota_sky130A_verification_view \
  //blocks/miller_ota:miller_ota_sky130A_signoff_view
bazel run @ledare//ledare/view/tabs:tab_view -- \
  --tab=Schematic=bazel-bin/blocks/miller_ota/miller_ota_sky130A_schematic_view_fragment.html \
  --tab="Parameters & Requirements=bazel-bin/blocks/miller_ota/miller_ota_sky130A_parameters_view_fragment.html" \
  --tab=Layout=bazel-bin/blocks/miller_ota/miller_ota_sky130A_view_fragment.html \
  --tab=Verification=bazel-bin/blocks/miller_ota/miller_ota_sky130A_verification_view_fragment.html \
  --tab=Signoff=bazel-bin/blocks/miller_ota/miller_ota_sky130A_signoff_view_fragment.html \
  --title="Miller OTA (sky130A)" \
  --output=scratch/miller_ota_views.html
```

Verification view pages (`<block>_<pdk>_prelayout_verification_view`,
`<block>_<pdk>_verification_view`) omit saved simulator vectors for calls whose
type draws a figure by default, and trim a check's curves, figures, operating
points and non-judged per-member samples to favoured conditions once the check's
data passes 2 MB:

- Request saved simulator vectors alongside figures with
  `--output_groups=saved_curves` (writing `<name>_saved_curves.html`, or
  `<block>_<pdk>_prelayout_verification_view_saved_curves.html` on a block
  without a layout where `<block>_<pdk>_verification_view` aliases its prelayout
  view; `--saved-curves` on `@ledare//ledare/view/spec:bench_view`):

```sh
bazel build --output_groups=saved_curves //blocks/miller_ota:miller_ota_sky130A_verification_view
# writes bazel-bin/blocks/miller_ota/miller_ota_sky130A_verification_view_saved_curves.html
```

- Lift the 2 MB per-check trimming threshold so every condition keeps its
  curves, figures, operating points and per-member samples with
  `--output_groups=all_curves` (writing `<name>_all_curves.html`, or
  `<block>_<pdk>_prelayout_verification_view_all_curves.html` on a block without
  a layout; `--all-curves` on `@ledare//ledare/view/spec:bench_view`,
  independent of and combinable with `--saved-curves`):

```sh
bazel build --output_groups=all_curves //blocks/double_tail:double_tail_gf180mcuD_verification_view
# writes bazel-bin/blocks/double_tail/double_tail_gf180mcuD_verification_view_all_curves.html
```

`@ledare//ledare/view/layout:layout_view_png` renders any generated HTML view
headlessly to PNG (`--html=... --output=... --mode=logical|prop|mask|interface`,
plus optional `--focus=<json>` to apply a host focus before rendering).

## BUILD

In a Ledare checkout (where `ledare.bzl` and the built-in measurement library
targets are currently visible):

```python
ledare_verification(
    name = "inverter_verification",
    bench = "inverter.bench",
    spec = "inverter.spec",
    measurements = [
        "//ledare/spec/measurements/library:energy_per_cycle",
        "//ledare/spec/measurements/library:logic_transfer",
        "//ledare/spec/measurements/library:propagation_delay",
    ],
    parameters_message = "blocks.inverter.InverterParameters",
    requirements_message = "blocks.inverter.InverterRequirements",
    deps = [":inverter_proto"],
)

ledare_block(
    name = "inverter",
    srcs = [],
    layout = "inverter.stk",
    schematic = "inverter.schi",
    parameters_message = "blocks.inverter.InverterParameters",
    pdks = PDKS,
    verification = ":inverter_verification",
    parameters_files = {
        "gf180mcuD": "parameters/gf180mcuD.txtpb",
        "sky130A": "parameters/sky130A.txtpb",
    },
    requirements_files = {
        "gf180mcuD": "requirements/gf180mcuD.txtpb",
        "sky130A": "requirements/sky130A.txtpb",
    },
    deps = [":inverter_py_pb2"],
)
```

`pdks` maps each PDK's short name to its `ledare_pdk` target (typically loaded
as `PDKS` from the project's `pdks.bzl`, such as `//blocks:pdks.bzl` in this
repository or `//:pdks.bzl` in the project template). Every key in
`parameters_files`, `processes` and `requirements_files` must appear in `pdks`;
targets are only depended on for the block's own processes, so listing unused
PDKs in a shared `PDKS` table does not fetch them. Variants (`ledare_variant`)
and sweeps (`ledare_sweep`) inherit the PDK mapping from their base block and do
not restate `pdks`.

`verification` names the block's verification, a `ledare_verification`: its
bench and the spec that its measurements are held to, the measurement types that
the bench instantiates, the full names of the messages that they read and the
protos of those messages
([bench_format.md](bench_format.md#in-the-blocks-build)). It states the
parameters message too, as it can't depend on the block, and the block fails to
build where it isn't the block's own. Blocks that share a bench and a spec name
one verification. `srcs` are the block's other Python, none for the inverter.

`layout` names the block's stick diagram, or its procedural layout,
`<block>.stk.star`
([procedural_layouts.md](procedural_layouts.md#the-file-and-its-build)), and the
block has no layout code
([layout.md, Drawing a block from its stick diagram](layout.md#drawing-a-block-from-its-stick-diagram)).
The programs of the block's checks that draw nothing, as the spec checks'
planners, depend on `:<block>_schematic`, which carries none of what draws, so
that an edit of the drawing reruns none of them.

A block without `layout` has only a schematic, a bench and a spec, which is
useful work, though not silicon-ready. It has the checks before layout, its spec
check leaving each test that needs the drawn layout Unchecked, as nothing of it
is drawn, and a circuit-only sign-off, `<block>_<pdk>_circuit_signoff`, of the
runs of `<block>_<pdk>_circuit_signoff_reports`: the checks of the PDK's list
that run on a circuit alone (`circuit_mode`,
[pdks.md](pdks.md#check-entries-ledare_check)), of its circuit from its
schematic. They are the circuit's sign-off (the well bias, the device sizes, the
MOS capacitors' gate area and the speed-critical fanout) and the checks that
read the electromigration check's pool and no drawn cells (the voltages, the hot
carriers, the diode bias and the resistor currents), the pool simulated from
that circuit at the DC states and activities that its spec declares. A spec that
declares none simulates nothing for them and needs no opt-out, as a block
without a layout has no conductors for the electromigration check to hold, whose
opt-out a block with a layout states there; one that declares one needs a use
that states a lifetime, as a block with a layout does. Its exceptions file lists
their shortfalls, as a block with a layout lists them, and none of a check that
reads a layout's cells, such as DRC. A variant without a layout
(`layout = False`) has the same checks ([Variants](#variants)).

One of Ledare's own fixtures, under @ledare//ledare/tests, whose layout is its
stick diagram, may also name `layout_edit`, a `ledare_layout_edit` of its own, a
`testonly` program that adds the shapes that break a rule on purpose and that no
diagram draws to what its layout drew, as the known-failure fixture's unfinished
block adds its narrow m1 stub and its n-well
(@ledare//ledare/tests/known_failure_test, `unfinished_edit`); no block may, and
its sweep, if it checks a layout, and a drawing in a tool's process refuse it,
naming its layout's targets.

`ledare_block` and `ledare_variant` are Bazel symbolic macros. Their arguments
are keywords, each of a type, and none takes a `select()`: `schematic`,
`layout`, `verification`, `exceptions` and `layout_golden` are labels, `srcs`
and `deps` lists of them, `parameters_files`, `requirements_files` and
`children` dicts from a string to a label, `processes` and `unfinished` lists of
strings, `simulation_stages` an int. Bazel refuses a value of another type, a
positional argument or an attribute that the macro doesn't have before the macro
runs, naming the attribute, as
`expected value of type 'int' for attribute 'simulation_stages'`. A label
resolves in the BUILD file's package, so `"inverter.stk"` and `":inverter.stk"`
name one file. The macro then checks what a type can't say, naming the attribute
and the block, as that `layout` is a `.stk` or a `.stk.star` file of the
package, or that a key of `parameters_files` is a PDK of Ledare's. Every target
that it makes is named `<name>` or `<name>_...`, and is visible to its package
and to what its `visibility` states, the package's default where it states none,
or, for those that only its package uses, to its package alone; and to Ledare's
package that defines the macros, which names a block's other targets by the
labels that it derives (see [Blocks of blocks](#blocks-of-blocks) for an alias
of a child). A symbolic macro of a project's own may call them, as one that
makes a block's variants does.

A BUILD file written for the legacy macros, which checked their arguments by
hand, may need these changes beside the types:

- A value of `parameters_files` or `requirements_files` is a label, so
  `{"gf180mcuD": None}`, which the legacy macros read as the process without a
  file, is refused. Where the entry goes depends on what else names the process:
  - A block's `parameters_files` entry moves to `processes`, as the process
    without a file.
  - A variant's: drop every `None` entry of both dicts first, then name in
    `processes`, once, each process that neither dict names any more, as one on
    which the variant keeps its block's values (which an empty overlay stated
    too). A process that a remaining file names, as
    `requirements_files = {"gf180mcuD": "requirements/gf180mcuD.txtpb"}` beside
    `parameters_files = {"gf180mcuD": None}`, is the variant's already, and
    `processes` refuses it.
  - A block's `requirements_files` entry needs a file. Once a block has
    requirements on one process it has them on each (`requirements_files` names
    the processes that its parameters do), and a `None` there stated no values,
    which the spec's requirements message accepted only without a required
    field: an empty requirements textproto, its header alone, states the same,
    where the message has none. A block whose every entry was `None` drops
    `requirements_files`.
- A variant's `layout`, its `has_layout` then, is a bool, to which Bazel
  converts `0` and `1`, which the legacy macro refused.
- An optional attribute given `None` is as if it weren't given: its default.
- `size` is one of Bazel's test sizes, which Bazel checks also of a target
  without a layout golden, whose test it sizes.

This creates `:inverter`, the block, which other blocks depend on to use its
code, a spec test per PDK (`:inverter_sky130A`, `:inverter_gf180mcuD`) and
`:inverter_purity`, which checks that the block's code has no side effects. Each
PDK's requirement file is checked against the message that the spec declares
when it is built, `:inverter_sky130A_requirements`, so that a misspelled or
missing field fails the build, and every target of the block reads that one.
With a layout, the spec tests get it, for tests that measure the layout
(`layout()`), and it also creates, per PDK, the layout
(`:inverter_sky130A_layout`, which builds `inverter_sky130A.gds`), its LVS test
(`:inverter_sky130A_lvs`), the netlist extracted from the layout with its
wiring's capacitance and resistance (`:inverter_sky130A_extraction`), the spec
test with that netlist as the block under test (`:inverter_sky130A_postlayout`),
which fails to build, without simulating, if the layout doesn't pass LVS, a
symmetry test (`:inverter_sky130A_symmetry`, below), a test that the layout does
what the schematic's explicit geometric matching requirements ask of it
(`:inverter_sky130A_matching`; it passes trivially without groups; see
[Checks](layout.md#checks)), a sign-off test (`:inverter_sky130A_signoff`; see
[Checks](layout.md#checks)) that judges every check the PDK lists—DRC, antenna,
tap distance, well bias, electromigration, voltages, resistor currents, poly
currents, high-voltage wells, hot carriers and diode bias—with one JUnit case
per check and `--test_filter=<key>` to run a subset (for example
`bazel test :inverter_sky130A_signoff --test_filter=drc`), and an image of the
layout (`:inverter_sky130A_render`, tagged manual; see
[Looking at a layout](#looking-at-a-layout)). Every block and variant (laid-out
or layoutless) also declares a whole-hierarchy sign-off test per PDK,
`:inverter_sky130A_signoff_tree` (tagged `manual` and outside
`:inverter_signoff_tests` and `//blocks:signoff_tests`), which runs the sign-off
judge once for every distinct target in its effective hierarchy—its layout judge
for laid-out targets and its circuit-only judge for layoutless targets,
including children from other packages or repositories—writing one JUnit
`<testsuite>` per target. Running the tree therefore builds each of those
targets' own sign-off checks, among them the pools that a layoutless
descendant's own sign-off simulates where its spec declares a DC state or an
activity. A layoutless target's `:<name>_<pdk>_circuit_signoff` builds its own
checks alone: it inherits nothing from its children and reads none of their
reports, so its children's pools are built only by a tree that contains them or
by their own sign-offs. When a parent block inherits shortfalls from placed
children (below), its own `:<name>_<pdk>_signoff` verdict is provisional—its
output notes which children's verdicts it takes as given—and
`:<name>_<pdk>_signoff_tree` is the test that verifies the parent together with
every child in its hierarchy. Each check of the layout, as each spec check, is a
build action that writes its report, whether or not the layout passes, and a
small test that reads it and judges it by what the block lists (below): the
reports are `inverter_sky130A_<check>_report.binpb` in `bazel-bin` (of
`:inverter_sky130A_lvs_report`, `_symmetry_report` and `_matching_report`, and
of every check that the PDK lists, runs of `:inverter_sky130A_signoff_reports`,
whose output group of a check's key, `--output_groups=drc`, builds that check's
report alone), and each test writes its reports, marked with what the block
lists (DRC's rules are printed beside each rule instead), as textproto to its
outputs, `<check>_report.txtpb` in
`bazel-testlogs/blocks/inverter/inverter_sky130A_<test>/test.outputs/` (under
`inverter_sky130A_signoff` for PDK-listed checks). So a change to what the block
lists reruns only its tests, and a check runs once for its test and whatever
else reads its report.

A block's spec is optional, as work before its spec: leave out `verification`
(`blocks/dac_comparator`, which has no spec yet of what the DAC and the
comparator do together, as a comment in its BUILD file says). It then has no
spec tests, before or after layout, no requirements and no sweep, but every
other check; and like an unfinished block (below), its `:<name>` and its GDS
fail to build, so that nothing uses a block that nothing can judge until it has
a spec, and its own package's targets use `:<name>_library`, which no variant or
parent may name either.

The symmetry test checks the electrical requirements in `intents`. For
`ParasiticSymmetry`, it checks mirror-related parasitics: it lists each
capacitance or resistance that differs from its mirror image's, and the nets
that the mirrored pairs give no mirror image. The test also compares the members
of each matched group of MOSFETs, resistors or capacitors by their explicit
electrical requirements: `WiringDropMatch` checks drops at the typical DC state
that the spec declares (see [Spec](#spec)); `EqualCouplingPerUnit` checks drain
coupling to the nets they share, or a passive's other end's. A group of
resistors or capacitors is held in its drops, and a group of capacitors in its
coupling, to a tenth of two of its units' spread, from a Monte Carlo of them in
the test's pool, with the PDK package's estimates of a mismatch as the block
takes them; a group of resistors is held in its coupling to 0.01 fF plus 1 % of
the larger of the two values per unit. Its coupling compares its electrical
elements, the members on the same two nets together, `{C7_0+C7_2}` in the
report, per unit of all their units (see
[intents.md](intents.md#electrical-scope-and-sign-off)). The moderate and
precise helpers emit those requirements by default. It reads two checks from the
target's exceptions file (below): `symmetry`, a parasitic that differs from its
mirror image's, as the report names it, `capacitance between M1.d and vss`, a
group's coupling, `M0+M1+M2: equal_coupling_per_unit`, and a group alone that
the test doesn't compare, `X1+X2`; and `drops`, a group whose drops fall short,
or whose members are off at the typical state, or whose members' cards in
parallel no point of the extraction tells apart, `M1+M2`. Each member's drops
are of its own cards, which, of passives or MOSFETs in parallel on the same
nets, the layout's cells tell apart by the strip, plate or finger that holds
each card's point. A passive's card carries an equal share of its pool's current
and a MOSFET's of its own device's. The test doesn't compare a group of
instances, and its report says why. A mirrored capacitance comparison is always
named by the lexicographically first of the two net pairs, even when that side
is `0 fF` and has no capacitor card in the extracted netlist; if a
`known_violation` entry lists the mirror-image name, the symmetry test fails and
names the canonical comparison to copy in its place. The test passes when what
the block lists for it, each item with why (`known_violation` with
`check: "symmetry"` or `"drops"`), is exactly what its report leaves short: each
parasitic and each group's rule that falls short or that it leaves unchecked,
and each group that the report says it doesn't compare, with why, listed alone;
a group whose intents ask for no electrical comparison is none of these. It
fails on anything short that isn't listed, and on a listed item that the report
meets, compares, or doesn't have, or that is a group whose intents ask for no
electrical comparison. The sign-off table rates the Symmetry line of a test that
passes by what the block accepts: Not OK where it accepts a shortfall that the
test measured, a parasitic or a rule with comparisons; else Unsupported where it
accepts something that the test didn't measure, a group alone or a rule left
unchecked; else OK. It rates the Drops line of a test that passes with groups
that ask for the drops alike: listed drops that fall short are Not OK, and
listed drops left unchecked Unsupported. The drops are a check of their own, as
they alone read a DC state: a block whose spec declares none, and whose groups
ask for them, names them in an `unchecked` entry once (`check: "drops"`), which
the test requires there and refuses where the spec declares a DC state or no
group asks for the drops, and it reports them unchecked. Without symmetric or
mirrored pairs or matched groups, the test compares nothing, and passes where
the block lists nothing for it.

The electromigration test holds the current in the layout's wires and cuts, at
each DC state and over each activity's period that the spec declares, simulated
at the junction temperature and each supply that the use's requirements state
and every MOSFET corner with every passive corner, the worst of them, to the
PDK's limits there: per µm of a wire's drawn width, the current through each
cross-section of its metal over its length, and per cut of a via or contact,
with the current leaving at each pin alone, at either end or its middle, and at
every pin joined (ledare/signoff/electromigration). An activity's current is
held by its average to the steady limit, and as the PDK's source holds a current
that reverses: on gf180mcuD, by its average in the direction with the higher
peak to the bidirectional limit; on sky130A, which gives none, by each
direction's average to the steady limit, and by its RMS to the RMS limit on the
metals. Where the PDK's source leaves a limit out, the PDK package's estimate
holds it, and the test and the sign-off table say so: on sky130A, whose source
gives its limits at 90 °C alone, a column at 125 °C, 0.374 of the 90 °C one, and
`licon`'s figure, 0.28 mA a contact at 90 °C and 0.18 at 125 °C; its `li` and
both PDKs' MIM top plates stay unchecked, as no source gives them a figure. It
passes if the wires over their limits are exactly on the nets and layers that
the target's exceptions file lists in `known_violation` for `electromigration`
(below), by PDK, each named as the test's failure names it, a net and a layer
(`vdd: m3`), with the worst ratio to its limit that it accepts (`at_most`) and
why. A target whose block has nothing to read, as a spec that refuses DC states
and activities (`no_dc_state` and `no_activity`) or a block without a spec, says
so with an `unchecked` entry (`check: "electromigration"`), the same on every
PDK, which the test requires there and refuses where the spec declares either;
it then reports the block as unchecked. That entry is the opt-out of every test
that reads its simulations too (below). A block that places others is measured
with its children's cells, flat (see [Blocks of blocks](#blocks-of-blocks)). A
variant states its own exceptions (or shares its block's file). The check, which
solves every time of each activity's period, runs in its report action, with no
deadline of its own: the comparators' and the switched-capacitor stage's
amplifiers' take 32 to 77 s at a load near 40 on 32 cores; the test, which reads
the report, is small.

The voltage test holds the voltages across the block's devices' terminals to the
PDK's figures (`signoff.voltages` in its descriptor): GF180MCU's design manual's
reliability limits, SKY130's ranges where its models are valid, which its report
labels so. First the highest supply that the use states against every class of
the block's devices, as no DC node of a block that its bench drives from its
supplies leaves them; then each device's terminals at each DC state that the
spec declares, at every condition of the electromigration test's simulations,
which it reads, simulating nothing of its own (ledare/signoff/
voltages/voltages.rs). Each figure holds a magnitude: the gate to the source,
the drain and the body, the drain to the source, each body junction's forward
and reverse bias, and a resistor's or a capacitor's across it; one that the PDK
doesn't give is held to the PDK package's estimate of it, where the PDK package
estimates it (SKY130's gate to body, GF180MCU's forward bias and poly resistors'
voltage), or else, as GF180MCU's reverse bias, reported unchecked with why. It
also holds each device's terminals at every time of each activity's period to
the same figures, an item by its worst at a DC state or over a period. An item
over its figure, a device and a quantity, `M3: V_GS`, is put there by a node,
the net of a terminal that an activity kicks past a rail, `fn` or `X1/mid`, or
by two that are as far beyond, as mirror images are, either of which covers it,
by a forward bias, a junction's (`forward V_DB`), a PMOS's or an NMOS's, or an
overshoot, any other quantity. It passes if the target's exceptions file lists
in `known_violation` for `voltages`, for each item over its figure, a node that
covers it and its cause, `fn: overshoot`, with the worst ratio of the items of
that cause that it covers that it accepts (`at_most`) and why, and no node and
cause that cover none; an item that no node puts there, or a class over its
figure against the supply, `core: supply`, is listed by its item. Its opt-out is
the electromigration test's: the target names no `voltages` in `unchecked`,
which its exceptions file refuses. Its summary groups the items over their
figures by the nodes that cover them, then by where and when. Where it fails, it
prints what the target would list to accept what it found: a small cover of the
items by their nodes for each cause, each node with an `at_most` for each cause,
the largest over its items of that cause of each one's ratio and two of its
tolerances, rounded up to a hundredth (`fn: PMOS forward bias`,
`fn: overshoot`), and each item that no node puts there, which the block lists
in its exceptions file with its cause's reason and the stimulus that it depends
on.

On gf180mcuD, which marks a forward-biased diffusion, a junction past its
forward-bias figure that the block doesn't state fails whatever the exceptions
file lists, and the file's entry for it is refused: a node's
`fn: PMOS forward bias` or an item's (`M3: forward V_DB`), with any `at_most`,
as no larger number accepts it. Remove the entry, which is stale either way, and
then either state the junction
([`forward_biased`](intents.md#forward-biased-junctions), which draws its marker
and rings it), or, as the figure there is the PDK package's estimate
(`estimated_forward_bias`), give the block's own figure in an
`estimate_override` of it, with why, from the block's own evidence of where its
junctions conduct; a junction that the new figure holds needs no statement, and
one past it still does.

A transient is held by the figures that hold DC unless the block gives its own
figure for a class's transients as a `transient_figure` entry in its exceptions
file, scoped by `target` (when shared) and `pdk` like the file's other entries:
a peak, the most that a value may be as a ratio to the figure that holds it at
DC, and a duty, the most of a period that it may stay past that figure, with
why:

```protobuf
transient_figure {
  pdk: "gf180mcuD"
  device_class: "core"
  peak: 1.05
  duty: 0.05
  why: "..."
}
```

The check measures each item's value and its time past its DC figure in a
period, and the test holds the class's items over their figures over the
activities' periods to the block's figure, every quantity but a junction's
forward bias, which stays held as above, and of every item but one whose figure
the block gives its own in place of the PDK package's estimate of
(`estimate_override`): an item within it needs no entry, one past it is listed
as above, and a figure that holds nothing fails. Its sign-off table rates the
line against the figure, and its sweep's `volts` column counts as the test holds
them. No PDK publishes a figure for a transient's excursions, so a figure is the
block's judgment, whose reason says what it rests on: on sky130A, the models
used past their validated range. The logic blocks give one in their exceptions
files (for example, `blocks/inverter/inverter_exceptions.txtpb`).

A parent can inherit the same overshoot from a directly placed, tested child
when the parent's measurements are no worse and both state the same peak and
duty for the class, or neither states a figure (see
[What a parent inherits from its children](#what-a-parent-inherits-from-its-children)).
The check compares duty as a fraction of each activity's period. The seconds in
the report help interpret that fraction. Repeating a waveform over a longer
period increases the seconds without increasing duty.

When the check fails, it suggests entries for the parent's remaining findings.
For reference it also prints the peak and duty that would cover all eligible
transients of the class with a margin. That calculation includes items within
the stated figure and inherited items, since changing the figure prevents
inheritance from children that keep the old one. It excludes items held by an
estimate override. Use a replacement figure only when you can justify it.

Seven more tests read the same simulations, each a report of its own. The
resistor current test holds each resistor's current per µm of its width, each
strip's width times their number, at the DC states to the PDK's figure
(`resistor_currents` in its sign-off file, `pdks/<pdk>/<pdk>_signoff.txtpb`):
GF180MCU's HRES.11 and PRES.8, 1 mA per µm each, SKY130's 500 µA where
`res_high_po`'s models are valid; it reports each resistor's peak over the
activities unchecked, as neither source says whether its figure is an average,
an RMS or a peak. A resistor over its figure is listed by name, `R1` or `X1/R1`,
with `at_most`. The preferred resistor current test holds the same currents to
the current that the PDK prefers, a guideline (`preferred_resistor_currents`):
SKY130's 100 µA per µm; GF180MCU states none. A resistor over it is listed
alike, for `preferred_resistor_currents`, a trade-off. The high-voltage wells'
test holds every well on a net above the PDK's voltage, at the DC states and
over the activities' periods at the supply that the PDK's rule states (SKY130's
nominal), to the PDK's marker over it (SKY130's hvi over an n-well above 1.8 V;
GF180MCU answers it unchecked); a net that falls short is listed by name, `vdd`,
without `at_most`. The poly current test holds each run of poly's current per µm
of its width at the DC states, poly meshed in each net's network, to the PDK's
figure (`poly_currents`): GF180MCU's PL.10, 1 mA per µm, and on SKY130, which
gives none, Ledare's rough estimate of it from PL.10. The narrow poly test holds
each run of poly whose DC drop along it is 1 mV or more to a width below which
it is narrow, twice the least, 0.36 µm on GF180MCU and 0.30 µm on SKY130, a
guideline (`narrow_poly`): GF180MCU's 5.3 item 4, at Ledare's rough estimates of
the width and the drop, and on SKY130, which states none, the same rule by
Ledare's rough estimate. A block declines or overrides each estimate as it does
another. A net whose poly falls short of either is listed by name, `vdd`, with
`at_most`. The hot carrier test holds each MOSFET at its class's least length, a
guideline (`hot_carriers`, GF180MCU's 14.1.4.1 a, b and e, at Ledare's rough
estimates on both PDKs): one that conducts, 100 nA a square of its channel or
more, at a |V_DS| above half of its class's most, `M3: V_DS`; an NMOS that
conducts so each way, from its drain to its source and back,
`M3: bidirectional`; and one that the block states aging-critical
([intents.md](intents.md#aging-critical-devices)) that conducts so,
`M3: aging-critical`. A longer channel meets it. Where the least length is
necessary, the block lists the device in its exceptions file
(`guideline_decline`), with `at_most` and why, or declines or overrides an
estimate with that reason; an aging-critical device's entry gives a reason about
its stability. The diode bias test holds each diode reverse-biased at the DC
states and over the activities' periods, a rule (`diode_bias`, GF180MCU's
ANT.16, SkyWater's AntennaDiode, which their antenna rules credit): its anode at
most the forward bias that the voltage test allows its junction above its
cathode, the core NMOS's of an N+ diode in the substrate, the core PMOS's of a
P+ diode in an n-well, SkyWater's 0.3 V and 0.1 V, and on GF180MCU, which gives
none, the PDK package's rough estimate, 0.3 V for both. A diode over it, `D1` or
`X1/D1`, fails the test, and no block lists it: the block keeps the diode
reverse-biased, or gives the estimate a figure of its own in an
`estimate_override`, with why, which holds its MOSFETs of that junction too. A
decline of that estimate fails where it holds a diode. The electromigration
test's opt-out is each of the seven's too, as the voltage test's: the exceptions
file's extraction gives each its reason, which its test reports and its line of
the sign-off table gives, and refuses an `unchecked` entry of its own
(`"resistor_currents"`, `"preferred_resistor_currents"`, `"high_voltage_wells"`,
`"poly_currents"`, `"narrow_poly"`, `"hot_carriers"` or `"diode_bias"`), saying
to remove it, and to add an `electromigration` entry only for a target that
needs one and has none. A test whose subject the block doesn't have needs no
opt-out: the resistor current tests where it has no resistor, the high-voltage
wells' where its cells have no n-well, the poly tests where they have no poly,
the hot carrier test where it has no MOSFET, the diode bias test where it has no
diode, and the voltage test itself where it has no device. Such a test has
nothing at risk, whatever the spec declares: it passes, its line OK ("No
MOSFET"), with the opt-out or without it. Nor does a test whose hazard the PDK
answers unchecked need it, as GF180MCU answers the high-voltage wells', whose
line is the PDK's whatever the target lists.

A block's accepted shortfalls, guideline declines and check opt-outs live in a
textproto exceptions file beside its other files (`ledare.Exceptions`,
`ledare/exceptions.proto`), named by `exceptions` on `ledare_block` and
`ledare_variant`:

```starlark
ledare_block(
    name = "inverter",
    exceptions = "inverter_exceptions.txtpb",
    ...
)
```

```textproto
# proto-file: ledare/exceptions.proto
# proto-message: ledare.Exceptions

target: "inverter"

known_violation {
  check: "electromigration"
  pdk: "gf180mcuD"
  why: "..."
  item { name: "vdd: m3" at_most: 1.3 }
}

guideline_decline {
  check: "redundant_cuts"
  pdk: "gf180mcuD"
  why: "..."
  item { name: "out: via1" at_most: 6 }
}

unchecked {
  check: "drops"
  why: "..."
}
```

A block and its variants in one package may share a file, listing each in
`target:` at the top and scoping entries or items with `target:` where they
differ, or each target may have its own file; a target that lists nothing names
no file. A shared file is a target of its own, `ledare_exceptions`, which names
the targets that read it, and each of them names it in place of the file:

```starlark
ledare_exceptions(
    name = "strongarm_shared_exceptions",
    src = "strongarm_exceptions.txtpb",
    targets = [
        ":strongarm",
        ":strongarm_four_tracks",
    ],
)

ledare_block(
    name = "strongarm",
    exceptions = ":strongarm_shared_exceptions",
    ...
)
```

The macros tell the two forms apart by the extension: a `.txtpb` label is a file
that the target alone reads. The readers are held both ways: the shared target
fails to build for a target in its `targets` that names other exceptions or
none, and a target's check of the file fails where `targets` lacks it. A file is
named one way, as a file by its one reader or through one `ledare_exceptions`,
since its `target:` lines must equal its readers. Each target still checks and
extracts the file for itself, its own entries on its own processes. `pdk` scopes
an entry to specific processes (omitted means every process of the target);
`unchecked` takes no `pdk`, as opt-outs hold on every PDK. Rules go in
`known_violation` and guidelines in `guideline_decline` (either a Ledare check,
or a package deck's `guideline` ID with `output` counts); an item in the wrong
one is refused.

A check is named by its key, and an item as the check's failure names it, so
copy it from the failure; an item carries `at_most` where the check holds a
PDK's figure (the worst ratio above 1) or an exact count (`redundant_cuts`,
`u_shaped_diffusion`). The checks declared by each PDK live on its `ledare_pdk`
target and are validated by `ledare/exceptions/`: so far `electromigration`,
whose item is a net and a layer, `tap_distance`, a device whose diffusion is
further from its taps than the PDK allows, `M3`, or `XC/M3` for one of the block
placed as XC, `tap_contacts`, a region whose taps' contacts fall short of the
PDK's least against its channels, `substrate` or `n-well of M7`, its `at_most`
the worst ratio of the figure to the value, and `contact_coverage`, a net and a
layer whose shapes run further without a contact than the PDK allows,
`vdd: diff`, `vss: li`, the last three of which the sign-off test reads, all of
which hold a figure; `matching`, a group and a geometric rule,
`M1+M2: end_dummies`; `symmetry`, a parasitic, a group's coupling, or a group
alone that the symmetry test doesn't compare, `M1+M2`; `drops`, a group,
`M1+M2`; `drc`, a rule of DRC's decks as the DRC test prints it, its name in its
deck's report (`M1.1`) or Magic's description of it; `antenna`, a hazard that a
deck answers, which DRC's action runs too, a rule in the same form, which the
DRC test tells from DRC's own by the PDK's answer (`ANT.16_i_ANT.2` on
gf180mcuD, `.met1.1` on sky130A); `postlayout`, a test of the spec and an
expectation, `delay: energy`, as the qualification table names its rows, which
falls short after layout at any of its conditions; `well_bias`, a device whose
body isn't on a net of a port of the role that the PDK's rules ask for, in
`tap_distance`'s form, which the sign-off test reads too; `device_sizes`, a
device whose sizes its class doesn't allow, in the same form, which the sign-off
test reads too; `redundant_cuts`, a net and a cut's layer with a connection by
one cut where two fit, `vdd: mcon`, with exact count in `at_most`, which the
sign-off test reads too; `u_shaped_diffusion`, devices on the floor of a U of
COMP (`M7+MD7`, or a generated row dummy's name such as `dummy1`), with exact
count in `at_most`; `butted_taps`, a device at a row's outer end, `M2`;
`source_tap_distance`, a device whose source is off its body, `M1`;
`guard_rings`, a ring and finding, `pair_ring: top width`;
`routing_over_resistors`, a resistor over or under whose body another net's
conductor lies, `R1`, which the sign-off test reads too; and
`high_voltage_wells`, a net that a well is on, `vdd`; which hold none; and
`voltages`, the node that puts a shortfall over its figure and its cause,
`fn: overshoot`, `X1/mid: PMOS forward bias`, or, where no node does, a device
and a quantity, `M3: V_GS`, or a class and its supply, `core: supply`,
`resistor_currents` and `preferred_resistor_currents`, a resistor, `R1`,
`poly_currents` and `narrow_poly`, a net whose poly falls short, `vdd`,
`hot_carriers`, a device and a finding, `M3: V_DS`, `M3: bidirectional`,
`M3: aging-critical`, `matched_cuts`, a matched device and a cut's layer whose
metal falls short of the PDK's figure on some side, `M1: contact`,
`mos_capacitor_area`, its one item, `MOS capacitors`, the block's MOSFETs wired
as capacitors, whose gate area together exceeds the figure, and
`speed_critical_fanout`, a net that the block states speed-critical, `clk`, a
placed block's by its path, `X1/clk`, that drives the gates of more devices than
the figure, the last three of which the sign-off test reads, which hold a
figure; of which `electromigration` and `drops` can be unchecked, and the checks
that read the electromigration test's simulations follow its entry
(`opt_out_follows`). One build action per target (`:<name>_exceptions_extract`)
validates the file — failing with the file's line on an unknown check, target or
PDK, an item out of its form, an entry without `why`, `at_most` where the check
takes none or its absence where it does, a rule in `guideline_decline` or a
guideline in `known_violation`, a check that reads a layout's cells in a target
without a layout, `postlayout` in a block without a spec, an `unchecked` entry
of a check that follows another's, a check both listed and unchecked, or a
mismatch with `unfinished` — and extracts a binary file per process and check,
so editing one reason reruns only that check's tests, the tables and any
sign-off view data (`<name>_<pdk>_signoff_data`) that someone builds, and the
electromigration opt-out's reason those of the checks that follow it too. Each
check's test is strict both ways: it fails on a shortfall that isn't listed, and
on an entry that no longer falls short, exceeds its `at_most` or names nothing
that it measures, and keeps checking the rest; the DRC test also on a rule
listed under another key than its own, which it names.

A parent doesn't list a shortfall that it inherits from a directly placed,
tested child, one that the child's own sign-off measures too, at a value no
better than the parent's. An entry for it fails as stale, naming the child. The
parent lists only what it adds or makes worse, such as a child's device whose
body port it connects to a net that isn't a supply's.
[What a parent inherits from its children](#what-a-parent-inherits-from-its-children)
names every check that inherits and what must agree for each.

A listing either accepts a trade-off or marks the block unfinished. A shortfall
of `drc`, of `antenna`, of `tap_distance` (a foundry's rule, which GF180MCU's
deck doesn't code) or of `postlayout` is one that a foundry or the block's use
rejects, and one of `device_sizes` a device outside its models' bins, for which
ngspice selects no model, or one that the PDK's published rules refuse, or its
generator where they give no figure. A target that lists any of those on a PDK
also declares that PDK in `unfinished = ["<pdk>"]` in `BUILD.bazel`, which
`:<name>_exceptions_extract` holds equal to the file both ways. Listing one
keeps `bazel test //...` green, and the block's other checks running, but
`:<block>` and `:<block>_<pdk>_gds` on that PDK fail to build, naming the
exceptions file, so that no other block and no chip uses it until it is fixed;
the library is then `:<block>_library`, which only the block's package can use.
Its checks keep their names, `:<block>_<pdk>_...`, and a look of
`:<block>_library` reads them ([The target](looks.md#the-target)), so no block's
or variant's own name ends in `_library`, which its BUILD file fails to load
with. Say in a DRC violation's `why` whose it is: a rule that Ledare missed, a
framework limitation, or the geometry that the block chose. A listed shortfall
of another check is a trade-off that a finished block accepts, with why.

A PDK package's estimates stand in for figures and model data that a PDK doesn't
publish, declared as `ledare_estimate` targets in the PDK package (for example
`pdks/<pdk>/<pdk>_estimates.txtpb` and `pdks/<pdk>/BUILD.bazel`): gf180mcuD's
`poly_high` mismatch, say, sky130A's well bias, tap contacts, |V_GB| and matched
sizes, which GF180MCU's rules give, sky130A's electromigration limits at 125 °C
and of `licon`, which GF180MCU's derating and its contact give, gf180mcuD's
junctions' forward bias, 0.3 V for every junction, from GF's own junction model
against the body current that its devices generate in normal operation, and poly
resistors' voltage, which SKY130's ranges give, and its diffusion's stress,
which SKY130's coefficients give, whose figure is a scale of them. Every check
and simulation that reads one uses it, and every result that rests on one says
so, and how far to trust it: "Spec: OK, with the PDK package's estimated
resistor mismatch"; "Well bias: OK, against the PDK package's rough estimate". A
shortfall against one is a shortfall, which the block fixes or lists as any
other. Where you judge an estimate too strict or too loose for the block, give
your own figure in its place, with why, in an `estimate_override` entry of its
exceptions file; or decline it, with why, in an `estimate_decline` entry, so
that the block's results don't rest on it. Either says so in every result that
it moves. Each is scoped by `pdk` and `target` as the file's other entries are;
without `pdk`, it applies on each of the block's processes that has the
estimate:

```
estimate_decline {
  estimate: "estimated_resistor_mismatch"
  why: "..."
}
```

or, in the estimate's unit, which its `ledare_estimate` target in the PDK
package gives ([pdks.md](pdks.md#estimates-ledare_estimate)), `value` for an
estimate of one figure, and for one of several, as |V_GB| per class and
polarity, a `figure` for each that you give, by its name:

```
estimate_override {
  pdk: "gf180mcuD"
  estimate: "estimated_resistor_mismatch"
  value: 2.5
  why: "..."
}
estimate_override {
  pdk: "sky130A"
  estimate: "estimated_gate_body_voltage"
  figure {
    name: "core: pmos"
    value: 2.0
  }
  why: "..."
}
```

An estimate of a rule, as the well bias's, takes no figure: decline it, or list
what falls short of it. The file's extraction (`<name>_exceptions_extract`)
fails on an estimate that a process lacks, or on a figure that it doesn't have,
on either without why, on an estimate both declined and overridden on a process,
on a figure that isn't above 0, and on one of a check's figures in a target
without a layout, but of a check that runs on its circuit alone (see
[BUILD](#build)); and a test fails on a decline or an override of an estimate
that nothing in the block rests on, and on an override that gives the estimate's
own figure. What the simulations read of them is a file of the extraction's that
holds the names and the figures alone, so an edit of a reason reruns no
simulation, only the tests and tables that print it. A decline or an override of
a check's figure reaches its test, the sign-off table and the sign-off view's
manual data action (`<name>_<pdk>_signoff_data`) alone: the check's action
measured against the PDK package's estimate, and reruns for neither. But
sky130A's electromigration limits at 125 °C
(`estimated_electromigration_at_125c`) are a column that the pool's planning
reads, by which every check of the pool finds the use's temperature covered, so
a decline or an override of it reaches the planning and those checks' actions:
an override gives your own derating of the 90 °C limits in place of its 0.374,
at most 1, which the check then holds the layout to. A decline can't pass: at a
use's 90 °C, as most sky130A uses state, nothing rests on the column, and the
test refuses the decline; at 125 °C, as the inverter's use states, the use is
then covered by no limits, which fails the checks. So if you judge the column
wrong for a block at 125 °C, override it. A variant's are its own, and a
parent's spec follows the parent's alone, also for its children's devices.

Layout golden tests are opt-in. Set
`layout_golden = "inverter_layout_golden.txtpb"` (or a path in a subdirectory
such as `"golden/inverter_layout_golden.txtpb"`) on `ledare_block` to generate
`:inverter_layout_golden` once for all PDKs; leave `layout_golden` unset to omit
it. When enabled, `:inverter_layout_golden` checks that what the layout draws
from the parameters on each PDK has the hashes in that file, an entry per PDK:
the block's own parameters only, as a size that no target declares needn't draw.
It draws nothing itself: it reads what the layout action,
`:inverter_<pdk>_layout`, drew. It also recognises the transistors' fingers in
each layout it reads, from the shapes and the cell's record of them
(`ledare/signoff/cells/tree_fingers.rs`), and fails if they aren't the
schematic's devices'. The file must exist: create a new one empty
(`touch blocks/inverter/inverter_layout_golden.txtpb`, with its parent directory
when needed), then write or refresh it with
`bazel run //blocks/inverter:inverter_layout_golden -- --update` (see
[Changing what layout code draws](layout.md#changing-what-layout-code-draws)).
Another layout that the block keeps is a variant's, which opts into its own
golden when desired (see [Keeping another layout](#keeping-another-layout)).
These targets are private to the block's package; elsewhere, the layout is
`:inverter_sky130A_gds`. If a block meets its spec in the schematic but not
after layout on a PDK, it lists each expectation that falls short under
`postlayout` in its exceptions file and names that PDK in `unfinished` in
`BUILD.bazel` (above): its `:<block>_<pdk>_postlayout` test passes when exactly
those fall short, so its other requirements stay checked, and it isn't tagged
manual; but the block is unfinished, so `:<block>_<pdk>_gds` and `:<block>` fail
to build, naming its exceptions file. Every block can be swept, for exploring
its parameters, by Bazel targets in a package of your own, `ledare_sweep` (see
[sweeps.md](sweeps.md)).

Each PDK's parameters, as the block's targets use them, are
`:inverter_sky130A_parameters`: the parameter file, with a parent's children
filled in (below), and its requirements are `:inverter_sky130A_requirements`. A
test or tool that reads them, or builds the block's schematic, reads them from
the block's description, `:inverter_description`, never from a runfiles path
that it builds to `parameters/<pdk>.txtpb`, which would read the file rather
than the parameters that the block's targets check. `ledare_block` makes the
description, and `ledare_variant` a variant's
(`//blocks/buffer:inverter_x3_description`), with the block's code and the files
in its runfiles, so a test of the inverter's depends on it, and BUILD passes it
no parameter file:

```starlark
py_test(
    name = "inverter_layout_test",
    srcs = ["inverter_layout_test.py"],
    deps = [
        ":inverter_description",
        ":inverter_py_pb2",
        ...
    ],
)
```

`ledare.block` reads it, by the block's label,
`block.load("//blocks/inverter")`, which gives:

- `processes`, the block's processes, `("gf180mcuD", "sky130A")`;
- `generator`, the block's schematic generator, of the generator file that the
  build writes of its schematic, which builds the schematic of parameters on a
  PDK, `generator(parameters, pdk)`;
- `parameters(process, InverterParameters)`, the parameters as a message of the
  class that you name, of its own, read afresh on each call, so that a test may
  change it;
- `requirements(process, InverterRequirements)`, the spec's requirements message
  (`NoRequirements` for a spec that declares none; a block without a spec has
  none);
- `parameters_file(process)` and `requirements_file(process)`, the files, for a
  tool that reads a file.

```python
from blocks.inverter.inverter_pb2 import InverterParameters
from ledare import block
from ledare.pdk import testing as pdk_testing

INVERTER = block.load("//blocks/inverter")
p = INVERTER.parameters("sky130A", InverterParameters)
schematic = INVERTER.generator(p, pdk_testing.load("sky130A"))
```

A class of another message than the block's is refused, naming both. The
description is testonly: block code reads no files, and a parent takes a child's
parameters through `children` (below), so a binary that reads them is testonly
too, which `bazel run` runs alike. A binary run by hand at other parameters
takes an optional flag for them (`double_tail_inspection`'s
`--parameters-file`). Tests and tools outside the block package read a block's
description alike, from `//<pkg>:<block>_description`. Two blocks of one package
that name one schematic file, of one `parameters_message` and the same
`children`, as the OTA and the low-offset OTA, and a block and its variants,
give one generator, the same object.

A block states its parameters and requirements per process in files, in two
attributes of `ledare_block`, each keyed by the PDK's name: `parameters_files`
and `requirements_files`, textproto files or files that a rule writes. A block
whose parameters are all its children's has no parameters file, and names its
processes in `processes` (below). The block's processes are the keys of
`parameters_files` and `processes`, and its requirements name the same ones, or
none for a spec of `NoRequirements`. Each key is a key of the block's `pdks`
table, or the BUILD file fails to load, naming the attribute, so that a
misspelled one can't leave the PDK meant with its file's values. There is no
shorthand for all processes: each has its own file. The files hold the values,
with comments that say where each comes from.

Where values are shared, or composed from a `.bzl` file's constants, as a budget
that several blocks take, `ledare_values` (`@ledare//ledare:values.bzl`) writes
the file on each process from a dict, merged over a file where one is given:
`message` and `deps` name the message and its protos, `files` the block's own
files, and `values` the dicts, each `json.encode`d, as no attribute holds a
nested dict; its target on each process is `<name>_<pdk>`, which the block names
in its files' attributes (see [Requirements](#requirements)). Name it
`values_<block>_...`, as a block's own names begin with the block's. The
message's descriptor maps a dict: a key is a field's name, a dict sets a message
(`{"um": 3.6}` is a `Length`), a list a repeated field's values, and a string an
enum's value by its name (`"PLAIN"`); an integer, a number, a string or `True`
sets a scalar of that kind. A key replaces the file's value: a scalar's, a
list's, so `[]` empties a repeated field, and a map's, so a map's `{}` empties
the map. A dict for a message is merged field by field, so a message's `{}`
changes nothing: `{"l": {"nm": 300}}` replaces only `l`. A quantity merges
whole: its dict states its value and its unit,
`{"unit": "degC", "value": 125.0}`, and one without either is refused. No value
unsets a field (`None` is refused), so a block that needs one unset has files of
its own. `@ledare//ledare/params:write_values` writes it (`<name>_<pdk>.binpb`),
and fails, naming the target, the process and the field's path, on a misspelled
or ill-typed field. A dict reaches it as `json.encode` on its command line, an
action's argument, not a file format, so the rule against JSON files stands.

`:<name>_<pdk>_parameters` builds the block's parameters as a deterministic
binary proto (`<name>_<pdk>_parameters.binpb`), and `:<name>_<pdk>_requirements`
the requirements (`<name>_<pdk>_requirements.binpb`), in a two-stage native
pipeline (`tools/proto/binary_proto.bzl` compiles any raw `.txtpb` input to
`:<name>_<pdk>_parameters_file_binary` /
`:<name>_<pdk>_requirements_file_binary` with `allow_partial = True` and
`allow_extensions = True`, and `@ledare//ledare/params:merge_parameters` fills
in a parent's children and checks them against the message), so that a
misspelled or ill-typed field fails the build, naming the block, the process and
the field's path; every target of the block uses them.
`:<name>_<pdk>_parameters_binary` and `:<name>_<pdk>_requirements_binary` alias
`:<name>_<pdk>_parameters` and `:<name>_<pdk>_requirements`, and
`:<name>_<pdk>_schematic_circuit` builds the circuit from the schematic without
drawing the layout (`<name>_<pdk>_schematic_circuit.binpb`); no check reads it.

The same block at other sizes, or for a use with other requirements, is a
variant of it, declared with `ledare_variant` (see [Variants](#variants)); a
target that a spec measures otherwise or a layout draws otherwise is a
`ledare_block` of its own in the first block's package, with its own spec and
tests, as the OTA's `ota_low_offset` is, while `ota_fast`, which the OTA's spec
measures as it needs, is a variant.

A layout that falls short of its matched groups' levels on purpose (a
StrongARM's input pair drawn side by side, because the quad is too slow) lists
the rules that it falls short of in its exceptions file (`known_violation` for
rule-based matching rules, `guideline_decline` for guideline matching rules), by
PDK, under `matching`, each item a group and a rule, with why; and a clocked
comparator, whose spec declares no DC state, names `drops` in `unchecked`:

```textproto
known_violation {
  check: "matching"
  pdk: "sky130A"
  why: "a plain pair: the quad decides too slowly (README.md)"
  item { name: "M1+M2: interdigitation" }
  item { name: "M1+M2: common_centroid" }
}

known_violation {
  check: "matching"
  pdk: "sky130A"
  why: "the pair's row ends on the tail: its dummies' gates would be routed (README.md)"
  item { name: "M1+M2: end_dummies" }
}

known_violation {
  check: "matching"
  pdk: "sky130A"
  why: "the clock's and vdd's columns run over the pair's gates"
  item { name: "M1+M2: no_unrelated_conductors" }
}

unchecked {
  check: "drops"
  why: "a clocked comparator: its spec refuses DC states"
}
```

A group is named by its members joined by `+`, in any order, and a group of a
block placed in this one after its instance's path and `/`,
`X1/M1+M2: equal_metal_coverage`; a rule by its intent's word, the word that
`without` and `electrical` take
([intents.md](intents.md#matching-helpers-and-overrides)). The matching test
reads the geometric rules under `matching`, and the symmetry test the coupling,
`M1+M2: equal_coupling_per_unit`, and a group that it doesn't compare, alone,
`M1+M2`, under `symmetry`, and the drops, by group, `M1+M2`, under `drops`, of
the block's own groups; every entry needs a reason. The exceptions file's
validation refuses a rule that names no intent, and names the word for a
report's former name for one (`dummies` for `end_dummies`). The matching test
then passes when the items that the block lists for it are exactly those that it
finds short, and the symmetry test as [BUILD](#build) states. Each names any
other such item, and any listed one that it doesn't find so, by its item as the
exceptions file takes it, so copy it from the failure. They aren't tagged
manual: the group's other rules, and the other groups, stay checked, so that a
change that draws the pair otherwise is still caught. A reason says why this
group falls short of this rule, as the StrongARM's and the double tail's
exceptions files do: a missing dummy at a row's end, which the block can put
there with `row(..., dummies=1)` (see "Dummies" in
[layout.md](layout.md#dummies)), or one at the axis, where the two sides' nets
differ, which dummies at the row's ends don't reach, is fixed differently.

A placed block's group falls short in this block's test of what its cell falls
short of by itself, unless the cell is the one that the placed block's own
matching test checks, at its parameters: then that test reports it, and this
block lists only what its own shapes add (see [Checks](layout.md#checks)). Every
cell of another block's code that a layout places must be one that a block's own
matching test checks, of the blocks that this one depends on, and the children
test holds its module to a child's parameters; the matching test fails, naming
the instance, for one that no test draws, which no exception can list. Only a
module of this block's own code, such as an array's unit cell, may be placed as
a cell that no test of its own checks, and its shortfalls are listed here.

## Variants

A variant is a declared parameter set of a block: the block at other sizes, or
for a use with other conditions and limits, with every check of the block at its
own parameters and requirements. It has no code of its own; it names its block's
target, whose schematic, spec and layout it uses. The current mirror declares
five sizes beside the block, which keep its requirements
(`blocks/current_mirror/BUILD.bazel`):

```python
ledare_values(
    name = "values_current_mirror_ratio1_parameters",
    block = ":current_mirror",
    kind = "parameters",
    values = {pdk: json.encode({"ratio": 1}) for pdk in _PARAMETERS_FILES},
)

ledare_variant(
    name = "current_mirror_ratio1",
    block = ":current_mirror",
    parameters_files = {
        pdk: ":values_current_mirror_ratio1_parameters_" + pdk
        for pdk in _PARAMETERS_FILES
    },
    exceptions = ":current_mirror_shared_exceptions",  # shared with the block
    layout_golden = "golden/current_mirror_ratio1_layout_golden.txtpb",
)
```

Name a variant by what it is (`current_mirror_ratio1`, `inverter_x3`). Its
targets are its block's, named after it: `:current_mirror_ratio1`, which a
parent depends on as on a block, its spec tests before and after layout on each
PDK, its layout and DRC, LVS, symmetry, matching and children tests, its GDS,
its sweep, and (when `layout_golden` is set) its golden test, but no purity
test, as it has no sources.

- **Merge order.** It takes files, as `ledare_block` does, keyed by process. Per
  process, the block's built parameters come first, then the variant's file of
  `parameters_files`, merged as a sweep's variant merges (a scalar or a repeated
  field that it sets replaces the block's, and a message merges field by field,
  but a quantity, which it sets whole, its value with its unit; it sets each
  field once); its requirements alike. A dict reaches a variant as a file that
  `ledare_values` writes, given the variant's `block` and the `kind` of values,
  `"parameters"` or `"requirements"`, in place of a message: an overlay of what
  the dict and its own file there set, which merges as any variant's file. So
  `pins: []` sets nothing and leaves the block's values, in a file as in a dict,
  as in a sweep: no variant empties a repeated field of its block's. Nor does it
  set a field of implicit presence to its default, which isn't written:
  `ledare_values` refuses such a key of a variant's dict, as the block's value
  would stay; give the field explicit presence, Ledare's default. The variant's
  processes are the keys of its two files' attributes and `processes`, each one
  of the block's: `processes` names those that it keeps as the block has them.

- **What it may set.** In the package of the block whose parameters message it
  is, a variant may set any parameter, also as a variant of a variant. Elsewhere
  it may set only the fields of the block's parameters message that the block
  exposes, each whole, which the build checks, naming the field and those that
  the block exposes: of its file, and of what `ledare_values` states, each field
  of its own file and each key of its dict, before it joins them. No variant may
  set a field that the block's children fill in: they are filled in again from
  the children's targets. To give the variant another child there, name it in
  `children` (see "Its own children", below). A block exposes a field with an
  option that `ledare/parameters.proto` defines:

  ```proto
  import "ledare/parameters.proto";

  message InverterParameters {
    ledare.Length wn = 1 [
      features.field_presence = LEGACY_REQUIRED,
      (ledare.variant) = true
    ];
    ...
  }
  ```

  Expose the sizes and the layout's choices that a parent would make, once a
  variant in another package needs one: the inverter exposes its widths, which
  the buffer's second stage sets, and the well tap between its rows, which that
  stage sets on sky130A, whose tap distance its PMOS needs it for, and not its
  length, which no variant elsewhere sets. A field that chooses only the layout
  gives one circuit two layouts, and cells are named after their circuits, so
  one cell's hierarchy can't place both: a buffer whose stages are one circuit,
  one with the well tap and one without, fails to finish, two different cells of
  one name. The exposed fields are the block's public API, which other packages'
  variants depend on, and which the user decides on. The members of a oneof are
  exposed alike. A variant may change any requirement, tighter or looser,
  without an option: a parent that drives another load states it, and the limits
  that hold there.

- **Where it lives.** A size that keeps the block's requirements lives with the
  block, as the current mirror's five do. A variant for one parent's use lives
  with that parent, which names it as a child, as the buffer names its second
  stage:

  ```python
  # In the buffer's package: its second stage, three times the inverter,
  # driving the buffer's 100 fF.
  ledare_variant(
      name = "inverter_x3",
      block = "//blocks/inverter",
      parameters_files = {
          "gf180mcuD": "parameters/inverter_x3/gf180mcuD.txtpb",
          "sky130A": "parameters/inverter_x3/sky130A.txtpb",
      },
      requirements_files = {
          pdk: ":values_inverter_x3_requirements_" + pdk
          for pdk in _PDKS
      },
  )
  ```

- **What it clears.** `clear` names fields of the block's parameters that its
  merge clears before its files merge over them, each a path of field names
  joined by `.`, `clear = ["wire_width"]`, `["tail.fingers"]`: unset, or for a
  repeated field or a map, emptied, which no file or dict can say, a singular
  field too. A quantity is cleared whole. It may clear what it may set, so
  outside the package of the block whose parameters message it is only a field
  that the block exposes, and never a field that a child fills in, nor a
  required one, which the merge would find unset: set it instead.

- **Its own children.** `children` puts a child of its own in place of one of
  its block's, by the block's field, `children = {"second": ":inverter_x4"}`:
  the block's child at other parameters, a block or a variant of the same code,
  with a spec, and a layout where the block has one. Its parameters fill that
  field from it, its layout places its cell, and its checks read it, as a
  parent's do its children; the block's other children stay.

- **Its own verification.** `verification` names a `ledare_verification` whose
  bench and spec its checks run in place of its block's, of the block's
  parameters message and its requirements message, as its requirements merge
  over the block's.

- **Its own facts.** A variant states its own `layout_golden`, `golden_spdx`,
  `size`, `shard_count`, `exceptions` (with its declines and overrides of the
  PDK package's estimates), `unfinished` and `unsimulated`, with Ledare's
  defaults (it may share its block's exceptions file through a
  `ledare_exceptions` target that names both, whose file names both): no entry
  is inherited from the block, as each reason is a claim about sizes, or a use,
  that may not hold at the variant's. `unfinished` makes its `name` fail to
  build, as a block's. But `inherit_estimates = True` takes what the block takes
  of the PDK package's estimates, each decline and override with its reason, and
  the block's own figures for its devices' transients, in place of its own, as a
  sweep's variants do; such a variant names no `exceptions` of its own, whose
  declines and overrides the block's would hide.

- **Its block's schedule.** A variant's simulations' stages are its block's. A
  variant of a block whose `simulation_stages` isn't Ledare's default, 1, states
  the block's count, as its BUILD file can't read the block's and its pools'
  rounds are declared by it: `simulation_stages = 4` for the StrongARM's. If it
  differs from the block's, or a variant states none of a block of more than
  one, the variant fails to build, naming the block's count and what to state: a
  stage added to a block breaks each variant of it, in every package, until it
  says so, as a layout does.

- **Its block has a spec.** A variant's checks are those of a block with a spec,
  so a variant of one without fails to build, saying so.

- **Its layout.** A variant states whether it has a layout, as its BUILD file
  can't read its block's: `layout = False` of one without, which a variant of a
  block without a layout states, and which a variant of a block with one may
  state too, as a model of the block at other sizes that nothing draws, such as
  the sizes at which the block's extraction gives its currents, for a parent
  that is still a schematic. A variant without a layout has the checks of a
  block without one (see [BUILD](#build)): those before layout, its spec check
  leaving each test that needs the drawn layout Unchecked, and the circuit-only
  sign-off of its circuit from its schematic; no `layout_golden`; and its
  exceptions file lists none of the checks that read a layout's cells. Its
  LedareBlockInfo has no layout, so a parent with a layout refuses it as a
  child, as it refuses a block without one, naming both fixes, and a parent
  without one places it. A variant with a layout, the default, of a block
  without one fails to build, naming the block and the fix: a layout removed
  from a block breaks each variant of it that doesn't state `layout = False`, in
  every package, until it does. A layout added to a block breaks none: its
  variants without a layout stay so until each drops `layout = False`.

- **The wiring of blocks below it.** A variant without a layout can simulate its
  schematic with the extractions of blocks below it in their places, as for a
  parent that isn't drawn yet. `pex_overrides` names each such block by its
  target, with a level of [`pex`](#how-much-of-the-wiring-a-simulation-has):

  ```python
  ledare_variant(
      name = "sar_adc_with_wiring",
      block = ":sar_adc",
      layout = False,
      processes = ["gf180mcuD", "sky130A"],
      pex_overrides = {
          "//blocks/cdac": "reduced",
          "//blocks/comparator/charge_pump": "full",
          "//blocks/comparator/preamp": "full",
      },
  )
  ```

  A level holds wherever the block stands below the variant, at any depth: here
  the comparator is a schematic, with two of its own children extracted. A block
  that isn't named is a schematic, down to those that are. `"none"` says so of
  one. To give two places of one block different levels, make one of them a
  variant.

  Name the target that is placed: `:preamp_mismatched` where the comparator
  places that variant, not `:preamp`. Each named block must have a layout that
  passes LVS, and be visible to this package. It can't stand only inside another
  named block, whose extraction has its wiring already. The build refuses each
  of these by name.

  Take out any device of the schematic that stands in for the same wiring, such
  as a capacitor for an array's parasitics, or the simulations have it twice.

  What the named blocks state for `pex` and `pex_overrides` is for their own
  checks, and this variant's are for its own: a variant of it, and a parent that
  places it, start from its schematic. The wiring between the variant's own
  children isn't drawn, so no level has it. The check is still one before
  layout, and its report names each extracted block with the layout that passed
  LVS and, where its wiring was reduced, how far. The circuit-only sign-off and
  the children test read the schematic. A sweep with `layout = False` takes
  `pex_overrides` too.

Each variant runs the whole suite: a size declared twice is simulated twice, so
declare a size when a parent needs it or its block's owner wants it checked, and
leave the rest to sweeps.

### Keeping another layout

A block keeps another layout, its circuit drawn another way, to keep a technique
working, as a choice that its layout's parameters make, and checks it as a
variant that makes it: the block's layout draws both, so the variant's whole
suite checks the other, as the block's checks its own. A layout of another kind
than the block's, as a procedural layout beside a block's stick diagram, is a
block of its own over the same schematic, spec and parameters' message, as a
block's layout is one kind: the double tail's, `double_tail_procedural`. The
StrongARM's parameters choose how its outputs cross:

```proto
  // How the outputs cross the axis above the PMOS row.
  enum OutputCrossing {
    THREE_LEVELS = 0;  // the block's layout
    FOUR_TRACKS = 1;   // the diagram's other crossing
  }
  OutputCrossing output_crossing = 14;
```

Its stick diagram, `strongarm.stk`, draws each crossing's tracks under a `when`
of its own, and refuses a crossing that it doesn't draw:

```python
three_levels = p().output_crossing == "three_levels"
four_tracks = p().output_crossing == "four_tracks"
...
                t_outp := track(wire(net("outp"), outp_step, outp), when = three_levels),
...
                high := track(
                    wire(net("outp"), outp_gates, free_end("right")),
                    wire(net("outn"), outn_step4, outn_gates),
                    when = four_tracks,
                ),
...
        require(
            three_levels or four_tracks,
            why = "output_crossing is no crossing that the document has: ...",
        ),
```

```python
ledare_values(
    name = "values_strongarm_four_tracks_parameters",
    block = ":strongarm",
    kind = "parameters",
    values = {
        pdk: json.encode({"output_crossing": "FOUR_TRACKS"})
        for pdk in _PARAMETERS_FILES
    },
)

ledare_variant(
    name = "strongarm_four_tracks",
    block = ":strongarm",
    parameters_files = {
        pdk: ":values_strongarm_four_tracks_parameters_" + pdk
        for pdk in _PARAMETERS_FILES
    },
    exceptions = ":strongarm_shared_exceptions",  # names both targets
    # What the block's own tests measure of the rows that both place;
    # it marks the variant unfinished.
    unsimulated = {"gradients": _KEPT, "monte_carlo": _KEPT},
)
```

- **One layout.** Each choice is in the layout's file, its diagram or its
  script. A choice of the layout alone gives one circuit two layouts, so no
  cell's hierarchy places both (above).
- **What it leaves out.** A layout that nothing places needs its spec after
  layout, which judges what its routes cost, and every check of its layout. Its
  Monte Carlo and gradients take about a third of the solver actions of the
  StrongARM's and the double tail's spec checks. Where they measure the devices
  that the block's own targets measure at the same sizes, as the four tracks'
  do, `unsimulated` names them, each with a reason that holds on every PDK (the
  double tail's says what measured its switches on sky130A, which differ from
  the block's): its checks neither plan nor run those tests, and its sign-off
  and qualification tables rate its spec Unchecked and say why. A kind that the
  spec has no test of fails the planning, so a kind can't outlive its tests.
  Leaving them out marks the target unfinished: its `name` fails to build, and
  only its package can use its `name_library`.
- **Its own figures.** Its listings are its own, and so is a limit that is its
  layout's regression limit rather than the use's, in requirements files of its
  own (`requirements_files`), merged over the block's.
- **Its tables.** Its sign-off and qualification tables are its own, which
  render beside the block's ([Rendering the tables](#rendering-the-tables)).

## Blocks of blocks

A block can be built from other blocks; [blocks/buffer](../blocks/buffer) is two
inverters. Its parameters are the inverters' parameters:

```proto
import "blocks/inverter/inverter.proto";

message BufferParameters {
  blocks.inverter.InverterParameters first = 1 [features.field_presence = LEGACY_REQUIRED];
  blocks.inverter.InverterParameters second = 2 [features.field_presence = LEGACY_REQUIRED];
}
```

Each such field is a child: a block placed at the parameters of a target of it.
BUILD names the target in `children`, and the build fills the field in from that
target's built parameters on each PDK, so that the cell placed is the one that
the target's own tests check, and the parent's files don't state it; the build
fails if they do. The buffer's stages are the inverter and its variant
`inverter_x3`, so it names them so, and states no parameters of its own, with no
file, naming its processes in `processes`:

```python
ledare_block(
    name = "buffer",
    ...
    children = {"first": "//blocks/inverter", "second": ":inverter_x3"},
    processes = _PDKS,
)
```

A block with a layout places its children's cells, so each child must have a
layout too; the build fails, naming the child, for one without. Before a parent
has a layout of its own, or for one that is never laid out, a variant without a
layout can simulate its schematic with the extractions of blocks below it
(`pex_overrides`, "The wiring of blocks below it" under [Variants](#variants)).

The parent's targets read more of a child than its target: what the child's own
macro made beside it, `<child>_schematic`, `<child>_schematic_circuits`,
`<child>_block_under_test_files`, `<child>_<pdk>_child_baselines` and
`<child>_<pdk>_matching_evidence` for each PDK in `processes`, and
`<child>_cells` for a parent with a layout and `<child>_schematic_views` for a
drawn one, which the parent's macro names by labels that it derives from the
child's. Bazel checks those labels from Ledare's package, where the macros are
defined, which sees every target that they make. A child named through an alias
of the BUILD file's own is then the alias's name: declare an alias of each of
those beside it, visible to Ledare's package (with `tags = ["manual"]` on
`<alias>_block_under_test_files`, `<alias>_<pdk>_child_baselines` and
`<alias>_<pdk>_matching_evidence`), as a variant or sweep whose `block` is an
alias needs `<alias>_facts`, `<alias>_schematic`, `<alias>_measurement_types`,
`<alias>_block_under_test_files`, `<alias>_<pdk>_child_baselines` and
`<alias>_<pdk>_matching_evidence`:

```python
alias(
    name = "leaf_alias",
    actual = ":leaf",
)

alias(
    name = "leaf_alias_schematic",
    actual = ":leaf_schematic",
    visibility = ["@ledare//ledare:__pkg__"],
)

alias(
    name = "leaf_alias_schematic_circuits",
    actual = ":leaf_schematic_circuits",
    visibility = ["@ledare//ledare:__pkg__"],
)

alias(
    name = "leaf_alias_block_under_test_files",
    actual = ":leaf_block_under_test_files",
    tags = ["manual"],
    visibility = ["@ledare//ledare:__pkg__"],
)

alias(
    name = "leaf_alias_gf180mcuD_child_baselines",
    actual = ":leaf_gf180mcuD_child_baselines",
    tags = ["manual"],
    visibility = ["@ledare//ledare:__pkg__"],
)

alias(
    name = "leaf_alias_gf180mcuD_matching_evidence",
    actual = ":leaf_gf180mcuD_matching_evidence",
    tags = ["manual"],
    visibility = ["@ledare//ledare:__pkg__"],
)

ledare_block(
    name = "parent",
    children = {"leaf": ":leaf_alias"},
    ...
)
```

Without the grant, the parent fails to build with a visibility error that names
the alias.

Every block has a test on each PDK, `<name>_<pdk>_children`, which builds the
schematic and the spec's benches and fails, naming the instance, if another
block's module is at parameters that no child has, so a schematic doesn't
compute another block's parameters; a module of the block's own code, such as an
array's unit cell, is its own. The benches are built as the first stage of each
measurement builds them, so a later stage must not place a block that the first
doesn't. A child's field is one message, not a repeated field. A size that a
parent needs and no target of the block has is a variant of it, with the
requirements of the parent's use (see [Variants](#variants)): the buffer's
second stage, three times the inverter, is `inverter_x3`, which drives the
buffer's 100 fF. Whether a target's requirements cover a use is the parent's
judgement, which a comment beside its `children` gives: the buffer's first stage
drives 15.8 fF on gf180mcuD, not the inverter's 10 fF, and meets the inverter's
energy budget there and its delay limit scaled to that load. An undeclared
instance takes no exception, as a post-layout shortfall does: declaring a
variant is the fix. A sweep may vary a child's fields, and reports each instance
that the children test would fail for, without failing (see "Children" in
[sweeps.md](sweeps.md#children)).

The children test also checks that each child's use runs no cooler than the
parent's, as a die has one temperature: its requirements' `ledare.Lifetime`
states a junction temperature at least the parent's, and where its supply port
joins one of the parent's supply ports' nets, supplies that cover the parent's,
from the lowest to the highest. A child, or a parent, without an
electromigration check, whose exceptions file's `unchecked` names
`electromigration` or that has no layout, is exempt, and states none but where
its circuit-only sign-off reads it, of a spec that declares a DC state or an
activity ([BUILD](#build)). Each use still states its own, which a family of
blocks shares in its BUILD file, as the buffer and its second stage share
`_SHARED`; a child stated cooler needs a variant for the parent's use.

The parent's electromigration test measures its cell flat: every shape of its
children's cells, on its nets as the parent names them, a child's other nets by
their path ("X1/mid"), with its own pins, where a parent joins it, and its
states' and activities' currents through every device at every level, so that
its children's wires carry what it puts through them, which their own tests
don't measure. The parent inherits a wire over its limit in a child's cell where
the child's own test finds the same wire carrying no less, and lists every other
in its own exceptions file (see
[What a parent inherits from its children](#what-a-parent-inherits-from-its-children)).
The report names the instance whose cell holds the wire.

The schematic places the children that its BUILD's `children` names, each the
built circuit of the child for its field, `instance(child("first"), at = ...)`,
and connects their ports with `wires` and `labels`
([blocks/buffer/buffer.schi](../blocks/buffer/buffer.schi);
[schematic_format.md, Parts](schematic_format.md#parts)):

```python
schematic(
    ports = [
        inp("a", at = (4, 9)),
        out("y", at = (26, 9)),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "X1": instance(child("first"), at = (10, 9)),
        "X2": instance(child("second"), at = (20, 9)),
    },
    wires = [
        wire(net("vdd"), [port("X1.vdd"), y(4), port("X2.vdd")]),
        wire(net("a"), [port("a"), port("X1.a")]),
        wire(net("mid"), [port("X1.y"), port("X2.a")]),
        wire(net("y"), [port("X2.y"), port("y")]),
        wire(net("vss"), [port("X1.vss"), y(13), port("X2.vss")]),
    ],
    labels = [
        label(net("vdd"), at = (15, 4)),
        label(net("mid"), at = (15, 9), side = "top"),
        label(net("vss"), at = (15, 13)),
    ],
    ...
)
```

The layout is the buffer's stick diagram, `buffer.stk`, which places the
inverters' cells in a row of cells, each the cell that the inverter's own layout
action drew at the parameters the schematic gave it, which the build gives the
buffer's drawing as data, so they aren't written again nor drawn again; its
tracks over them join their pins by net, on `m4`
([stick_format.md, Rows of cells](stick_format.md#rows-of-cells)):

```python
wider = p().second.wn + p().second.wp > p().first.wn + p().first.wp

layout(
    frames = [
        frame(
            columns = [left_end(stages), right_end(stages)],
            rows = [
                stages := cells(
                    "X1 X2",
                    above = [
                        t_mid := track(
                            wire(net("mid"), contacts(stages), layer = "m4"),
                            when = not wider,
                        ),
                        t_y := track(
                            y_run := wire(
                                net("y"),
                                contacts(stages),
                                layer = "m4",
                                to = ["left", "right"],
                            ),
                        ),
                        ...
                    ],
                ),
            ],
        ),
    ],
)
```

- Every instance of the schematic is placed once, as the cell that its own
  layout drew, and the BUILD names the blocks that it places in `children`. A
  parent's layout imports no child's layout module (see
  [layout.md, Blocks of blocks](layout.md#blocks-of-blocks)).
- `cells("X1 X2")` places the instances left to right, each past the ones before
  it by the spaces that the rules ask between their shapes' layers.
- `contacts(stages)`, in a wire on the parent's net `mid`, is every pin of the
  row's cells on that net: the first inverter's `y` and the second's `a`. A wire
  on `m4` lands on each pin by a via up from its layer, whose pad the pin holds,
  so a block whose pins a parent lands on draws them a pad wide; the inverter's
  are `m3` columns that reach its top edge, or span its height, under the
  buffer's tracks over it, where its fill gives way to them in the buffer's
  layout. `to = ["left", "right"]` makes a port's wire span the cell, and
  declaring it in `interface(exports = [expose(port("y"), y_run), ...])` exports
  it as the port.
- The tracks keep their written order, top to bottom, which the lowering doesn't
  change, and a wire stands where every pin that it lands on reaches. A diagram
  reads no child's height, so the order is chosen from the parameters by a
  selection rule, a `when` on each of `mid`'s two places: `mid` on top where the
  second inverter's NMOS and PMOS widths together are no more than the first's,
  and third, under `y`'s and `vdd`'s, where they are more. The rule isn't the
  geometry: each order draws over a part of the range of second stages that the
  buffer holds, the two parts overlapping around the first's widths, and the
  rule's switch lies within the overlap, as a probe of the range, at 0.05 times
  the first's widths, found, and `buffer_layout_test` checks at the switch and
  within each side.
- Blocks can also meet edge to edge, their pins joined by abutment: a block
  whose layout states where it abuts its neighbours (`abut(edge, ...)`) keeps
  its shapes from its edges except for its offered mating ends and rails there,
  and can fix line positions with `line_at(...)`; the parent's diagram stands
  two rows of cells edge to edge (`exact_gap(upper, lower, 0)`) and moves the
  lower so that the pins meet (`meet`), mirroring a half of a row where its
  schematic pairs the cells, as `blocks/dac_comparator` stands the capacitor
  arrays under the comparator, their top plates' pins under its inputs (see
  "Cells that abut their neighbours" in
  [layout.md](layout.md#cells-that-abut-their-neighbours), and
  [stick_format.md, Rows of cells](stick_format.md#rows-of-cells)).
- The GDS has a cell per module: the buffer's, with references to the inverters'
  cells (one cell, if both are the same size). LVS compares each cell with its
  subcircuit, so an error is reported in the block where it is. DRC checks the
  whole hierarchy, and post-layout simulation extracts it flat.
- A module has one layout: a layout may depend only on its block's circuit, not
  on parameters that don't change it.
- `BUILD` depends on the other block's target (`//blocks/inverter`), which
  `children` adds to the parent's dependencies. An unfinished block can't be
  used this way.

### What a parent inherits from its children

A parent's sign-off measures its children's cells again, in the parent's
circuit. The parent inherits a shortfall that a child's own sign-off measures
too, and doesn't list it, where all of these hold:

- **A directly placed, tested child.** The finding lies in the cell that the
  layout of one of the parent's `children` drew, placed by the parent itself. A
  child's cell inside an intermediate cell of the parent's own code doesn't
  count.
- **The same finding.** The child's report has the finding too, against the same
  figure. The table below says what must match.
- **The same effective inputs.** The parent and the child treat each estimate
  that the finding rests on alike: both use the PDK package's figure, both
  decline it, or both override it with the same figures. For `hot_carriers`,
  `poly_currents` and `narrow_poly`, this holds for every estimate that the
  check uses.
- **No worse.** Every value that the table names is no worse in the parent than
  in the child. The comparison is exact, without a tolerance.
- **A valid child report.** The child doesn't leave the check unchecked, and the
  check ran on it without an error.

| Check | What must match | What must be no worse |
| -- | -- | -- |
| `redundant_cuts` | A stated single cut, at the same place and from the same statement |  |
| `well_bias` | The device or second ring, on the same net inside the child |  |
| `matched_cuts` | The device's cut and the metal around it | The enclosure |
| `tap_contacts` | The region's devices and tap contacts | The tap contacts' area against the channels' |
| `contact_coverage` | The run's shapes, contacts and channels | The distance or squares without a contact |
| `routing_over_resistors` | The resistor's strips, with no crossing that the child lacks | The share of each strip covered |
| `mos_capacitor_area` | The capacitors, with none that the child lacks | Their total gate area |
| `speed_critical_fanout` | The net and the devices that it drives |  |
| `electromigration` | The wire's cross-section or the cuts, on the same net and layer | The current and its ratio to the limit |
| `voltages` | The device, the quantity and the nodes that cause it | The peak, its ratio to the figure and, over an activity, the fraction of a period past the figure |
| `hot_carriers` | The device and the finding; `aging-critical` only where the child states it | The voltage and its ratio to the figure |
| `resistor_currents`, `preferred_resistor_currents` | The resistor and its width | The current per µm and its ratio to the figure |
| `poly_currents` | The run of poly, on the same net | The current per µm and its ratio to the figure |
| `narrow_poly` | The run of poly, on the same net | The width, the drop and the ratio to the figure |
| `high_voltage_wells` | The unmarked part of the well, on the same net | The voltage |
| A package deck's guideline | A marker of the same shape at the same place, in a child whose fill the parent leaves whole |  |
| `G13` | The same finding in the same cell, where every child placed that contains the cell has it and all are one target |  |

For `voltages`, `hot_carriers`, the resistor current checks and
`high_voltage_wells`, the amount past the figure after the simulation's
tolerance must be no worse too.

For `voltages`, an overshoot over an activity also needs the same
`transient_figure` on both sides: the parent and the child state the same `peak`
and `duty` for the device's class, or neither states one. If only one states a
figure, or the figures differ, the parent inherits none of that class's
overshoots over an activity from that child. So where a child states a transient
figure, give the parent the same one unless you have a reason to judge the
parent's transients differently. The parent needs one only where its own
activities put a device of the class over its DC figure: a figure that holds
nothing, or that nothing it holds meets, fails the test. The duty is a fraction
of the period, so activities of different lengths compare; the seconds past the
figure aren't compared.

These always stay the parent's:

- an unstated single cut, which fails at every level, listed or not;
- a body or ring on a net that reaches one of the child's ports, which the
  parent feeds;
- a transient held to a figure that an `estimate_override` gives, even where the
  child gives the same one;
- a class over its figure against the supply (`core: supply`), and a
  forward-biased junction that must be stated but isn't;
- findings of `DFM.2`, and of `DMF.5` at a cut that the block drew, that no
  statement in the layout explains;
- findings of any other check that reads the children's cells or circuits, such
  as `drc`, `tap_distance` and `diode_bias`. `butted_taps`,
  `source_tap_distance`, `u_shaped_diffusion` and `guard_rings` read the block's
  own drawing alone, so a child's finding never appears in the parent, which
  lists nothing for it. `matching` decides whose a shortfall is by its own rule
  (see [Checks](layout.md#checks)).

The parent lists only what remains: what its own shapes, nets, wiring or
stimulus add or make worse. Where one item holds both the child's findings and
the parent's, as a net's cuts can, the parent's count or `at_most` covers its
own part alone. Items of `tap_contacts`, `routing_over_resistors`,
`mos_capacitor_area` and `speed_critical_fanout` aren't split: each is inherited
whole or is wholly the parent's, whose `at_most` then covers all of it. So the
parent lists `substrate` where that region also holds devices or taps of its own
or of another placed child, a second placement of the same one included, and
`MOS capacitors` where the capacitors aren't all in one placed child. An entry
for an item that is wholly inherited fails as stale, naming the child. Where the
child measures the same finding at a better value, the parent's test shows the
child's figure beside the parent's.

Inheritance compares measurements and never reads the child's exceptions file,
so the parent's verdict takes for granted that the child's own sign-off passes.
The parent's test names each child that it inherits from, with the number of
findings, and `:<name>_<pdk>_signoff_tree` tests the parent together with them
(see [BUILD](#build)).

## Running

```sh
bazel test //blocks/inverter:all
```

To run one generated check across all real blocks and their variants, use its
aggregate suite, for example:

```sh
bazel test //blocks:signoff_tests
bazel test //blocks:signoff_tests --test_filter=drc
bazel test //blocks:lvs_tests
bazel test //blocks:spec_tests //blocks:postlayout_tests
```

Pass `--test_filter=<key>` (or `-<key>` to exclude) to `//blocks:signoff_tests`
or a single `:<block>_<pdk>_signoff` target to judge a subset of a PDK's checks;
a filter that names no key listed by a PDK judges nothing on that PDK and
passes. To build only one check's report without judging the rest, pass
`--output_groups=<key>` to `:<block>_<pdk>_signoff_reports` (for example
`bazel build //blocks/inverter:inverter_sky130A_signoff_reports --output_groups=drc`).

To sign off a single block together with every distinct target in its effective
hierarchy—including children from other packages or external repositories, which
`bazel test //...` does not run—name its `manual` tree sign-off test (kept
outside `//blocks:signoff_tests` and `<block>_signoff_tests` so wildcard runs do
not re-judge descendants at every ancestor):

```sh
bazel test //blocks/buffer:buffer_gf180mcuD_signoff_tree
```

Like `:<block>_<pdk>_signoff`, it honours `--test_filter=<key>` across every
target in the tree and writes one JUnit `<testsuite>` per distinct target.

The suites include later variant declarations and select tests without analyzing
an unfinished block's unusable `name` target. They are `manual`, so
`bazel test //blocks:all` runs only `//blocks`'s own tests: name a suite to run
it.

Each block/PDK has one schematic spec check and, with a layout, one post-layout
check. A check is a build action, `:inverter_sky130A_report`, which holds the
spec's expectations to the figures that the pool's simulations gave (ngspice
runs in separate Bazel actions) and writes its report,
`inverter_sky130A_report_0.txtpb` in `bazel-bin`, whether or not the block meets
its spec. The test, `:inverter_sky130A`, reads the report: it prints the worst
value and margin of each expectation among its conditions, then each failed
measurement with its condition, value and limit, and each error, and fails if
there is any. An expectation that fails or can't be evaluated, a call that its
type refused and a condition that makes no expectation are in the report; what
keeps the check from running at all (files it can't read, a block it can't
build, a layout that fails LVS, a spec left without tests) fails the action, and
so the test fails to build, and so does a result that the filesystem fails to
give, as too many open files, which a rerun may not repeat, so that no report
caches it. Each action uses one CPU, with no deadline of its own, as the
simulations' actions: a command's outer timeout stops one that hangs.
`ledare_block.shard_count` deals a check's tests and conditions to that many
actions, each writing a report of its own
(`inverter_sky130A_report_<shard>.txtpb`), which the test reads together. A
second test, `:inverter_sky130A_report_text_test`, holds each report to Python's
protobuf's text of what it holds, as the expectation core writes the reports'
text in Rust (`ledare/spec/report_text.py`).

Configure simulation preparation independently of check execution:

```starlark
load("@ledare//ledare:ledare.bzl", "ledare_block")

ledare_block(
    # Existing block definition...
    name = "amplifier",
    simulation_stages = 2,
)
```

Simulation requests from every check share one pool before sharding. Distinct
complete sessions run as independent single-CPU Bazel actions, with no deadline
of their own. Increase `simulation_stages` for a bench whose types search, on
the block, which each variant of it then states too; each stage plans in one
action. Sample counts, seeds and gradient cases belong to the spec's measures
and do not depend on scheduling. The [simulation guide](simulations.md) covers
how a spec's and a check's simulations are declared and planned, their
populations and searches, request/result artifacts and cache behavior.

To judge one test, select it in the test rather than in BUILD:

```sh
bazel test //blocks/inverter:inverter_sky130A --test_arg=--test=test_static_levels
```

The `--test` argument can be repeated, each a test as a report names it,
`test_<name>`. It selects from the reports, which hold every test, so a cold run
still prepares the shared simulation pool and checks every test. To simulate
only a few tests, mark them `run_only = True` in the spec for the reading, or
`run_only = corners("tt") * temperatures(27)` to run them at those of their
conditions alone ([bench_format.md](bench_format.md#a-spec)): the check then
plans those alone, and fails until the marks are removed.

Symmetry calibration also uses declared solver actions, through voltage,
held-device and mismatch stages. Standalone sweep binaries execute the same
declaration protocol under their explicit worker limits. Generic framework
calculations use `map_conditions` and `parallel_py_test(workers=N)` with a
shared nested budget.

To explore changes to the parameters, sweep them: a `ledare_sweep` of the
inverter checks many variants at once, through layout and post-layout
simulation, and writes a table of every expectation before and after layout. See
[sweeps.md](sweeps.md).

## Qualification tables

A block's current spec results, on every PDK, before layout and after it, are
its qualification table, the datasheet of its spec checks' reports. Every block
and variant with a spec has one, which its binary renders:

```sh
bazel run //blocks/inverter:inverter_qualification_table
bazel run //blocks/inverter:inverter_qualification_table -- --output=/tmp/inverter_qualification.md
```

The first prints it; the second writes it, outside the source tree, as a
relative path would be taken from the directory that `bazel run` started in. No
table is in the source tree ([Rendering the tables](#rendering-the-tables)), so
a README copies no current figures and links to none: it keeps design reasons
and historical experiments in prose, and says how to render the table. The
binary reads the reports from the report actions that it depends on, so it
builds them first, and if a check can't run or its simulations fail, it fails to
build rather than read a report that an earlier build left in `bazel-testlogs`
or `bazel-bin`. A report is written whether or not the block meets its spec, so
a listed post-layout shortfall shows in the table, as it fails.
`@ledare//ledare/spec:datasheet` writes no file of spec reports. The datasheet
combines a check's shards into one column per PDK and netlist, summing
evaluation and failure counts and keeping the worst margin. Monte Carlo rows
show both the estimate and its confidence bound. A row whose test's samples rest
on a mismatch of Ledare's choosing, an estimate of what the PDK doesn't publish
or Ledare's reading of its documented matching, or would but for the block's
decline or its own figure, is marked, "offset†", the sentence after the table
its note, which says how far to trust it, or what the block declines or gives in
its place, and why. Failures, errors and post-layout results without passing LVS
remain visible; each error is listed with its test, its condition, if it has
one, and its message, as the test's log gives it. Different blocks or variants
in one column are refused, so that one cannot silently replace another.

For a sizing or routing qualification point from a sweep, render its records
with `@ledare//ledare/spec:datasheet`, giving the variant's name with
`--sweep-variant`: one record for each PDK, each its own sweep's
`<name>_all.txtpb` (see [Sweeps](sweeps.md#results)), here of the sweeps
`qualification_sky130A` and `qualification_gf180mcuD` in
`scratch/sweeps/mirror`:

```sh
bazel build //scratch/sweeps/mirror:qualification_sky130A_all \
    //scratch/sweeps/mirror:qualification_gf180mcuD_all
bazel run @ledare//ledare/spec:datasheet -- \
    --sweep-variant base --output scratch/mirror_qualification.md \
    bazel-bin/scratch/sweeps/mirror/qualification_{sky130A,gf180mcuD}_all.txtpb
```

The table includes the point's dimensions, DRC, LVS, geometric matching and
parasitic checks, followed by the same electrical tables. Missing checks and
known shortfalls stay visible. A variant with errors or undeclared children is
refused; inspect the full report before publishing it. Run separate commands for
variants with different names.

The blocks' measured areas are no column of
[the blocks' overview](../blocks/README.md#area-and-power), which keeps what is
authored: budgets, power figures and the reasons for limits. A table of their
own renders them from the committed layout goldens, rounded to whole µm²,
without layouts or simulation:

```sh
bazel run //blocks:area_table
```

A block that it should list needs its source golden in `_AREA_GOLDENS` in
`blocks/BUILD.bazel`.

## Sign-off tables

Every block and variant has a sign-off table, which says, on each of its PDKs,
what a foundry's sign-off asks of it, a line per check but those that the PDK
can't support in it, for a reader who doesn't know Ledare's checks: the check
rated OK, Not OK, Not followed, Unchecked or Unsupported, what came of it and
what checked it. Its introduction says only what a reader needs to read a row,
the ratings and a ratio's direction in a few words, and points here: this
section is the table's whole account. Its binary renders it, as the
qualification table's does, and a README says how, rather than linking to a file
([Rendering the tables](#rendering-the-tables)):

```sh
bazel run //blocks/inverter:inverter_signoff_table
```

It reads every check's report from the actions that it depends on (DRC, LVS, the
sign-off checks, matching, symmetry, electromigration, the voltages, the
resistors' currents, the high-voltage wells, and the spec before and after
layout), as the qualification table's does, with what the target's exceptions
file lists (`known_violation`, `guideline_decline` and `unchecked`), and the
PDK's answers to what sign-off checks (the crate signoff_table,
ledare/signoff/table). Each line's words are the reports' and the PDK's, and the
block's only where they say what it accepts and why, or why a check has nothing
to read in it ("Unchecked, as its exceptions file lists: ..."):

```markdown
## sky130A rules: 16 OK (2 against the PDK package's estimates), 1 Not OK (1 against the PDK package's estimate)
## sky130A guidelines: 2 OK
...
| Tap distance: OK | Worst 0.79 of 6 µm, `M6` | SkyWater's layer table, areaid.ld (81:14): 6 um outside it |
```

A check is OK where it identified no issue; Not OK where a rule's check
identified one, also one that the block accepts in its exceptions file, or that
leaves the block unfinished; Not followed where a guideline's check identified
one (both declined and undeclined, so Not OK counts broken rules alone),
including cuts its parameters state remain single, of its nets or at its vias
([lowering.md, Single cuts](lowering.md#single-cuts)). The exceptions file keeps
guideline acceptances in `guideline_decline`, apart from rules'
`known_violation`. Each deck-guideline entry names its guideline ID, output
counts and a reason. The Guidelines part rates findings Not followed when a
block declines them (and when undeclined, failing its test); a changed count
fails its test, and the rendered table shows the places for review. Unchecked
where the block leaves it unchecked, as it could change: its exceptions file's
`unchecked` names it, its `unsimulated` leaves out some of its spec's tests (the
Spec line), it has no spec or no layout, or it is a guideline that only a limit
of the block's spec can hold and the spec states none (`holds`; see
[Spec](#spec)); and Unsupported where Ledare can't check it yet in what the
block has: a matched group of instances, which the matching test has no rules
for yet, or one that the symmetry test doesn't compare, of instances, which the
block's exceptions file then lists alone, as
[layout_coverage.md](layout_coverage.md) lists, and which the Symmetry line
rates as [BUILD](#build) states. What the PDK doesn't support checking in what
the block has isn't listed: a hazard that the PDK answers unchecked, unless the
PDK package estimates it, and a check where no source gives a figure for
anything that it measured. What is the chip's has no line: pads, ESD, I/O
latch-up, the seal ring, fill and density, and die corners, which no block's
check settles; the table's introduction names some of it, and says that it isn't
listed. A device that the block chose is no opt-out: its line is Unsupported, or
not listed. A check of part of what its line names is rated on that part, but
Unchecked where the block's BUILD.bazel leaves the rest out, and the Symmetry
line as [BUILD](#build) states. Each PDK's heading counts the block's three
ratings, then, after a semicolon, the Unsupported lines, each only where a line
is of it.

A check that passed says so in a few words; one that holds a figure gives its
worst ratio to it, the worst value's to the figure, to two significant figures,
above 1 where the value exceeds a maximum, and below 1 where it misses a minimum
("Worst 1.1 of at least 3 %" passes), and names every item at it, those over
their figures first, of a line with items over their figures the worst of those;
an item above its figure that meets it within the tolerance of the analysis that
gave it says so; what the block lists comes with why and the bound that it
accepts, a node and its cause where it lists the voltages' excursions so, and
says so where listing it marks the block unfinished; what a parent inherits from
directly placed tested children (see
[What a parent inherits from its children](#what-a-parent-inherits-from-its-children))
is named per child with its placed instances, count of inherited findings, and a
link to the child's sign-off table without copying the child's reasons—and rates
the parent's line by each inherited item's basis just as if the parent had
listed it (`Not followed` for guidelines, `Not OK` for rules), while the table's
introduction notes that inherited findings rest on the children's own sign-offs
and the interactive sign-off view adds an `Inherited` legend entry; what a check
left out comes with why (a layer that no source limits, a quantity that the PDK
gives no figure for, a DC state or an activity that the spec refuses); and a
hazard that the PDK answers unchecked has no line unless its test fails, as
where the block lists it in its exceptions file: then it is Not OK (or Not
followed in Guidelines). A check that fails says what fails it, as its test
does. A block without a layout has a line that its layout's checks don't apply.
A passing line gives no worst item's value, place, state or condition, so a
change that moves a ratio by less than its second figure leaves the table as it
was, unless the ratio sits at a rounding boundary. The Spec line says, after its
rating, what its results rest on that the PDK doesn't publish, in the words of
how far to trust it, "Spec: OK, with the PDK package's estimated resistor
mismatch", or against the block's own figure, "with the block's own resistor
mismatch, in place of the PDK package's estimate", or what a decline leaves out,
"without the PDK package's estimated resistor mismatch", and in its result what
each varies and in which tests, and the block's reason; then what each run's
netlist rests on or leaves out: after layout, the extraction's estimate of the
transistors' nrs and nrd, where it gives other squares than the wide-contact
reading alone, with how many and the most that it adds to a terminal, "after
layout, with Ledare's rough estimate of the diffusion's resistance where a
source's or a drain's contacts don't span its width, in 6 of its 6 transistors,
adding at most 4.0 mΩ a terminal", and the block's own fill, the PDK's
generator's, as the descriptor names it, "and with its own fill, 196 squares of
SkyWater's Magic fill style, its coarser passes kept from the metals beside,
Ledare's choice, extracted as floating metal and taken out exactly as the
couplings that they add", and where the PDK asks for no exclusion, Ledare's
reading of the areas that the block states, "and its fill kept out of 1 stated
area by SkyWater's waffle drops, Ledare's reading, as no rule of SkyWater's asks
for them" ([layout.md](layout.md#fill)); and before layout, on a PDK whose
models have the stress of the diffusion's length, as sky130A's do, which a
schematic's transistors lack, "before layout, without the PDK's stress from the
diffusion's length"; on gf180mcuD, where the PDK package estimates the stress,
"before layout, without the PDK package's rough estimate of the diffusion's
stress; after layout, with ... and with the PDK package's rough estimate of the
diffusion's stress, from SKY130's coefficients". A line whose check holds one of
the PDK package's estimates of a check's figure is rated against it, "Well bias:
OK, against the PDK package's rough estimate", or in part, "Voltages: gate and
channel: Not OK, V_GB against the PDK package's rough estimate", Not OK so only
where an item that the estimate holds falls short, and what checked it is the
estimate, with why the PDK has none: such a line is held to a figure that the
PDK package records (`pdks/<pdk>/<pdk>_estimates.txtpb` for the bundled PDKs),
not the foundry's sign-off, as the table's introduction says wherever one is;
declined, it is Unchecked, with the reason; overridden, "against the block's own
figure, in place of the PDK package's estimate", with both figures and the
reason. The voltage check keeps the one `voltages` key in the exceptions file
and renders separate rows:

- `Voltages: supply`: the use's highest supply against each device class.
- `Voltages: gate and channel`: V_GS, V_GD, V_GB and V_DS at the DC states and
  over the activities, against the PDK's figures, with V_GB against the PDK
  package's estimate on sky130A.
- `Voltages: junctions`: forward and reverse V_SB and V_DB and a diode's V_AC,
  the block's marked and ringed statements, and its accepted kicked nodes. On
  gf180mcuD forward bias uses the PDK package's estimate and reverse bias is
  unchecked.
- `Voltages: passives`: a resistor's or capacitor's V_AB, including the MIM
  capacitor's voltage, GF180MCU's electrical specification 6.2(c).
- `Voltages: transients`: only findings held by the block's own figure for a
  class's transients, with the items, peak, time past the DC figure per period
  and reason: the block's judgment, not the foundry's or the PDK's figure, as
  the table's introduction says wherever such a row is. For example, "Voltages:
  transients: OK, transients against the block's own figure".

Each row has its own rating, source and kind of figure, estimates and accepted
items. Its source column names only the PDK figures that held its own quantities
and classes, with an estimate's source separately where it holds one. A bad
estimate decline or override fails its affected rows; only a whole-check failure
is shared by every applicable row. An override of one class leaves other classes
rated against their original estimate. DC states and activities are named only
where the row reads their findings; Transients carries no DC-state label or
refusal. Findings held by a block's own transient figure belong only to
Transients; an empty quantity row is absent, as are other Unlisted rows. A
whole-check opt-out makes every applicable row Unchecked with its reason. Two
additional Rules lines report fill counts when they apply and are otherwise not
listed: "Fill under the parent's metal" lists each placed child whose fill gave
way under its placers' metal (rated OK), and "Fill mirrored across the middle"
lists the top cell's own fill polygon counts (excluding placed children's fill)
by layer against mirroring across the axis alone when the top cell mirrors fill
across its drawn box's middle row ([layout.md, Fill](layout.md#fill)), or notes
why the axis-only count couldn't be made if that comparison run failed; it is
marked `Note` (an ungraded observation, left out of the Rules heading's counts)
because the count judges no rule. A heading counts the lines against the PDK
package's estimates within OK, Not OK and Not followed, and those with
transients against the block's own figure within OK and Not OK, "sky130A rules:
15 OK (2 against the PDK package's estimates, 1 with transients against the
block's own figure), 2 Not OK (1 against the PDK package's estimate)" and
"gf180mcuD guidelines: 12 OK, 3 Not followed (1 against the PDK package's
estimate)".

Each block and variant also has a private `manual` target per PDK,
`<name>_<pdk>_signoff_data` (for example
`bazel build //blocks/inverter:inverter_sky130A_signoff_data`), whose action
writes `<name>_<pdk>_signoff_data.binpb`: the binary `SignoffTable` protobuf
(`ledare/signoff/table/signoff_table.proto`) for that PDK alone, composed by the
Rust table crate from every check's report, the PDK's answers and the target's
extracted per-check listings for that PDK, carrying each listed line's words
beside its structured ratings, counts, checked-by metadata and items as the
sign-off view's data.

Each block and variant also has a `manual` target per PDK,
`<name>_<pdk>_signoff_view` (for example
`bazel build //blocks/miller_ota:miller_ota_sky130A_signoff_view`), whose action
writes `<name>_<pdk>_signoff_view.html` (plus its composable fragment,
`<name>_<pdk>_signoff_view_fragment.html`, in its `fragment` output group, with
matching `data-probe-group` for composition into `<name>_<pdk>_info_view` or
`@ledare//ledare/view/tabs:tab_view`): a standalone interactive page for that
PDK alone rendered from `<name>_<pdk>_signoff_data.binpb` (and, where the block
has a layout, `<name>_<pdk>_gds_view`'s `fragment` output group) by
`@ledare//ledare/view/signoff:signoff_view`. It waits for every check's report
(including the spec) and still builds when checks fail. Its **Lines** tab shows
Rules and Guidelines in table order or attention-first order with every ratio in
the single share direction (past 1 falling short, with accepted ratio bounds
marked on the strips), per-line details (ratings, resting clauses, notes,
acceptances, omissions, worst-first items and what checked the line), a "Legend"
button in the top bar that opens the concise legend above the table (a closed
"Legend" disclosure in the static fallback), and a closed "Left out of checks
that pass" disclosure (including what isn't listed) at the end, alongside a
static no-JS fallback holding Check, Result, What checked it, Rating and inline
resting words for every line. Where the block has a layout, its second tab, **On
the layout**, embeds the block's Mask layout view beside a scrollable list of
every sign-off item that has a place, split into two sections (each grouped by
line in attention order, Rules before Guidelines, empty groups omitted): placed
items that fall short open first, followed directly by a single quiet summary of
any findings that have no place in the data (joined into one sentence with "No
placed item falls short" when nothing placed falls short), and the rest of the
placed items closed behind a "The rest" disclosure below, where entries within a
group that read alike fold into one entry with their count (showing the largest
share and lighting the union of their places when picked; one whose entries are
at several places opens in place to a row for each place, and one whose entries
are all at one place doesn't open). Picking an item highlights its places in the
layout view and reports anything the layout view could not show, and one-click
controls jump between an item (or an unplaced line in the summary) and its line
on the Lines tab (opening the closed section, expanding its group, and opening a
folded entry where the item's place is a row inside it).

## Rendering the tables

No table is in the source tree: each moved with most changes to its block or to
Ledare, and conflicted between merge requests that moved it. To read them all,
or to see what a change moves, render them into a directory:

```sh
timeout -k 60 -s INT 3600 bazel run //blocks:tables -- --output=/tmp/tables --jobs=8
```

This writes, at each package's path in the directory, every block's and
variant's sign-off table, `<name>_signoff.md`, but a sweep's variant's, whose
sweep's table is its record ([Sweeps](sweeps.md#a-sweeps-targets)), its
qualification table where it has a spec, `<name>_qualification.md`, and the
blocks' areas, `blocks/areas.md`, and prints each file that it wrote. The
directory, taken from where `bazel run` started, must be new or empty. Explicit
patterns after `--` replace the default selection, for example
`//blocks/inverter/...`; `-//blocks/ota/...` excludes a package. Other options
pass to the inner build; give their values after `=`. `BAZEL` names another
Bazel launcher, as bazelisk. The tool finds the tables' launchers by their tag
in the selected packages, builds their reports together, then renders the tables
without another Bazel invocation per table. A failed build renders no table, and
the tool names what failed; cached reports render all the same. A table whose
writer fails doesn't stop the others: the tool writes and lists those that
render, names each writer that failed, and exits non-zero. Its inner build runs
with `--build_runfile_links`, as the launchers run from bazel-bin, which
discards the Bazel server's analysis cache once.

Render when it helps; it is no rule of a change. The specs' and the checks'
tests catch what must not pass, and the tables say it in words. To say in a
merge request's description how a change moves a block's sign-off, its figures
or its area, render the tables at the commit before the change and after it,
into two directories, and compare them (`diff -r`).

`//blocks:tables` selects the repository's example blocks and calls Ledare's
table renderer, `@ledare//ledare/tables:render`:

```sh
bazel run @ledare//ledare/tables:render -- //blocks/... --output=/tmp/tables
```

Without a configured default or explicit patterns, the renderer selects every
table under `//...`. A project's own table, as blocks' areas, has a writer that
prints it or writes it to its `--output`, and a launcher that the renderer
finds, `ledare_table` (`ledare/tables/tables.bzl`). The writer may print or
write its table with `@ledare//ledare/tables:table_file` (`write(text, output)`,
`output` taken from where `bazel run` started), and read its blocks' layout
goldens with `@ledare//ledare/layout:golden_py_pb2`, as `//blocks:area_table`
does. Ledare's fixtures render too:

```sh
timeout -k 60 -s INT 3600 bazel run //ledare/tables:render -- //ledare/... --output=/tmp/fixtures --jobs=8
```

A fixture's test, `rendered_table_test` (ledare/tables/tables.bzl), holds the
lines of its tables that its case is about, as of a block without a layout or a
spec, an unfinished one or a variant in another package; a block's tables have
no test of their own, as its checks' tests judge what the tables say.
