# Benches and specs as data

A block's bench and spec can be written as data files, which the crate
`spec_format` (`ledare/spec/format`) reads and type-checks before anything
simulates ([proposals/measurements.md](proposals/measurements.md), step 5). The
runner (`ledare/spec/runner`) plans a check from them, simulates it, extracts
each call's figures and writes its report, as a Python check does; the checks
that read a spec's DC states and activities read a spec of data's through a
spec's class that `ledare/spec/data_spec.py` makes of it; and the Python bench
and spec ([simulations.md](simulations.md)) stay until the switch. The OTA's are
the example: [ota.bench](../blocks/ota/ota.bench),
[ota.spec](../blocks/ota/ota.spec) and
[ota_low_offset.spec](../blocks/ota/ota_low_offset.spec). The decisions are
[decisions/specs.md, The format of benches and specs](decisions/specs.md#the-format-of-benches-and-specs).

A file is one call, `bench(...)` or `spec(...)`, in Python's syntax, with
comments. Every name is a string: a dict's key names a fixture, an element, a
measurement, a test or a measure, and an argument names a net, an element or a
fixture by a string. Everything else is an expression of quantities, which the
quantity crate types: numbers, quantities as `q("0.95 V")`, names, `+ - * / **`,
parentheses, `abs`, `exp`, `ln`, `log10`, `max`, `min` and `sqrt`, and
`to(x, "m")`, which states a value in a unit of its dimension.

## A bench

```python
bench(
    fixtures = {"follower": fixture(...), "open_loop": fixture(...)},
    measurements = {
        "offset": amplifier_offset("follower", inp = "inp", held = "out"),
        "dc_gain": open_loop_response(
            "follower", output = "out", source = "VIN",
            start = q("1 Hz"), stop = q("10 GHz"), per_decade = 20,
        ),
    },
)
```

### Fixtures

A fixture is a testbench, drawn as one of Ledare's ASCII schematics
([schematic_syntax.md](schematic_syntax.md)), with each drawn element's kind and
value beside the drawing:

```python
"follower": fixture(
    drawing = """
   [vdd]    [vdd]     [inp]    [out]
     |        |         |        |
     p        p         p        a
    VDD     IBIAS      VIN       CL
     n        n         n        b
     |        |         |        |
   [vss]   [ibias]    [vss]    [vss]

      DUT([inp] [inn] [out] [ibias] [vdd] [vss])
""",
    ground = "vss",
    elements = {
        "DUT": dut(),
        "VDD": vsource(condition.vdd),
        "IBIAS": isource(parameters.bias_current),
        "VIN": vsource(condition.vdd / 2, ac = q("1 V")),
        "CL": capacitor(requirements.load),
    },
),
```

- Each element of the drawing has one entry in `elements`, and each entry is
  drawn: `dut()`, the block under test, once, whose pins are its ports;
  `vsource(dc, ac = ...)` and `isource(...)`, pins `p` and `n`, in V and A;
  `resistor`, `capacitor` and `inductor`, pins `a` and `b`, in ohm, F and H. The
  entries' order is the netlist's.
- `ground` is a labelled net of the drawing, the circuit's ground.
- Values read `condition` (`condition.vdd`, `condition.temperature`,
  `condition.supply_scale`), `parameters` and `requirements`, the block's. Write
  a value in the unit in which the Python bench computes it, so that its netlist
  stays the same.
- A drawing that holds `\` is a raw string, `r"""..."""`.
- A fixture may take parameters of its own, each with its dimension, which its
  values read by name, `parameters = {"common_mode": "V"}`, and a use gives:
  `open_loop(common_mode = condition.vdd / 2)` in place of `"open_loop"`.

### Measurements

An instance is a call of its measurement type's name, as `ledare_measurement`
names it, of its fixture, then the type's parameters by keyword, each a field of
its parameters message:

- a role, a field of `ledare.Net` or `ledare.Source`, binds a labelled net, or a
  voltage source, of the fixture's drawing by its name, `output = "out"`, or by
  a list of names where it is repeated, `currents = ["VDD"]`; every role is
  bound;
- a quantity is an expression of its field's dimension, a number of `1`, a bool
  `True` or `False`, a string a string;
- `at = condition(corner = "tt", temperature = 27, supply = 1.0)` measures at
  that condition rather than its test's.

Each variant is an instance of its own: the OTA's bench has `transfer_curve` and
`fine_transfer_curve`, one for each spec.

## A spec

```python
spec(
    dc_states = {"follower": dc_state("follower", typical = True)},
    no_activity = "biased at DC: ...",
    no_steering = "a follower: ...",
    tests = {
        "frequency_response": test(
            conditions = corners() * temperatures(-40, 27, 125),
            measures = {"dc_gain": bench.dc_gain, "loop": bench.loop},
            expect = [
                at_least(dc_gain.dc_gain, requirements.min_dc_gain, label = "dc_gain"),
            ],
        ),
    },
)
```

- The hooks: `dc_states`, each a fixture of the bench, one `typical = True`, or
  `no_dc_state = "why"`; `activities`, each
  `activity(fixture, stop = ..., step = ..., period = ..., steered = ...)`, or
  `no_activity = "why"`; and `no_steering = "why"` where nothing is steered
  ([decisions/specs.md, Hooks, DC states and activities](decisions/specs.md#hooks-dc-states-and-activities)).
- A test is named without `test_`. Its `conditions` are a product of
  `corners(...)`, `passive_corners(...)`, `temperatures(...)` in degC and
  `supplies(...)` as fractions of the nominal supply; none is the nominal
  condition.
- Its `measures` name what it reads of the bench, each by a name of the test's
  own: `bench.dc_gain`, `monte_carlo(bench.offset, samples = 50)` or
  `gradients(bench.offset)`.
- Its expectations are `at_least(value, limit, ...)`, `at_most`,
  `between(value, low, high, ...)`, `within(value, target, tolerance, ...)` and
  `within_relative(value, target, fraction, ...)`, each with its `label`. A
  value reads a measure's result by its fields, `loop.phase_margin`, and a map
  by its key, `supply_current.currents["VDD"]`; a population through a
  statistic, `3 * sigma(offsets.offset)`, `abs(mean(offsets.offset))`,
  `threshold_sensitivity(cases.offset)`; and the framework's `layout.area`,
  `process.threshold_gradient` and `process.current_factor_gradient`.
- A Monte Carlo statistic is an estimate with its confidence bounds, as a Python
  spec's `Estimate`: a number scales it, `3 * sigma(...)`, and divides it; a
  quantity shifts it, `mean(...) - q("5 mV")`, and divides it; `abs` and `-`
  take it. A number is one written, a number's field or
  `condition.supply_scale`; a quantity is any other value, in `1` too. A
  statistic divided by a quantity is an estimate of a number, which the value
  states in a unit, `to(sigma(gains.gain) / requirements.target, "V/V")`, as
  Python's `.stated(...)` does; the checker refuses it without one. A limit is a
  quantity, no statistic.
- Where the Python computes a value in steps, parenthesize the expression as
  they are, `r * (condition.vdd / 2)`, as each step rounds.
- A computed value is in the unit that its operators give, and a report records
  a measurement in its limit's unit: where the Python states a limit in another
  unit of its dimension, state it so too,
  `to(budget / process.threshold_gradient, "m")` rather than `V/(V/m)`. A
  requirement read alone keeps its file's unit.

## Checking

The checker reads a bench and a spec with the descriptors of the block's
parameters and requirements and of the condition, each type's description, which
`ledare_measurement` makes (its messages' full names and descriptors and its
roles), and the block's ports. Each error stands at its place, with what to
write instead:

```text
ota.bench:110:22: CL is a capacitor of follower, where source binds a voltage source of the fixture, by its element's name: of its elements, VDD and VIN are
```

A block's test reads and checks its files, as `//blocks/ota:ota_format_test`
does the OTA's, and holds wrong variants of them to their errors.
