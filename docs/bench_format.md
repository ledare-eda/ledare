<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Benches and specs as data

A block's bench and spec are data files, which the crate `spec_format`
(`ledare/spec/format`) reads and type-checks before anything simulates. The
runner (`ledare/spec/runner`) plans a check from them, simulates it, extracts
each call's figures and writes its report
([simulations.md](simulations.md#a-specs-simulations)); the checks that read a
spec's DC states and activities read a spec of data's through a spec's class
that `ledare/spec/data_spec.py` makes of it; a sweep runs its tests for each
variant by the variant's own checks ([sweeps.md](sweeps.md)). A block names its
files through its verification, a `ledare_verification` that its `verification`
names (below). Every block's bench and spec are data. The OTA's are the example,
with the divider's
([voltage_divider.bench](../blocks/voltage_divider/voltage_divider.bench),
[voltage_divider.spec](../blocks/voltage_divider/voltage_divider.spec)), which
reads the PDK's descriptor and holds a guideline, the current mirror's
([current_mirror.bench](../blocks/current_mirror/current_mirror.bench),
[current_mirror.spec](../blocks/current_mirror/current_mirror.spec)), which
sweeps an axis of its own ([Axes of the block's own](#axes-of-the-blocks-own)),
the RC low-pass's ([rc_lowpass.bench](../blocks/rc_lowpass/rc_lowpass.bench),
[rc_lowpass.spec](../blocks/rc_lowpass/rc_lowpass.spec)), which measures with a
type of its own and holds a gain in V/V in dB, `amplitude_db(response.gain)`
([Ratios in decibels](#ratios-in-decibels)), the power switch's
([power_switch.bench](../blocks/power_switch/power_switch.bench),
[power_switch.spec](../blocks/power_switch/power_switch.spec)), whose gate a
pulse drives ([A source's waveform](#a-sources-waveform)), the folded cascode's
([folded_cascode.bench](../blocks/folded_cascode/folded_cascode.bench),
[folded_cascode.spec](../blocks/folded_cascode/folded_cascode.spec)), whose
settling step its type drives and whose activity states its most step, the
resistor-load preamplifier's
([resistor_preamp.bench](../blocks/resistor_preamp/resistor_preamp.bench),
[resistor_preamp.spec](../blocks/resistor_preamp/resistor_preamp.spec)), whose
inputs two sources drive 180° apart, `ac_phase`, and which bounds the nets
inside its instance that a probe reads, each key of a map,
`each(recovery.least)`, the Miller OTA's
([miller_ota.bench](../blocks/miller_ota/miller_ota.bench),
[miller_ota.spec](../blocks/miller_ota/miller_ota.spec)), which holds its gain
and its phase margin at its output's ends apart, a dict written in the file,
`each({"low": low.phase_margin, "high": high.phase_margin})`, the inverter's
([inverter.bench](../blocks/inverter/inverter.bench),
[inverter.spec](../blocks/inverter/inverter.spec)), whose activity's input
copies of itself drive, `driver(dut())`, the buffer's
([buffer.bench](../blocks/buffer/buffer.bench),
[buffer.spec](../blocks/buffer/buffer.spec)), whose driver chains its first
stage, `driver(dut(), child = part("X1"))`, the buck stage's
([buck_stage.bench](../blocks/buck_stage/buck_stage.bench),
[buck_stage.spec](../blocks/buck_stage/buck_stage.spec)), whose formulas time
its gates' pulses from its requirements and which measures the converter around
it with a type of its own, ConverterPeriod, the current DAC's
([current_dac.bench](../blocks/current_dac/current_dac.bench),
[current_dac.spec](../blocks/current_dac/current_dac.spec)), which chooses its
outputs' levels by a table of cases,
`{0: lowest, ...}[condition()["output_case"]]`, pairs its transitions' codes
with `points("transition", columns = ["before", "after"], ...)`, and reads its
codes' figures across their collections, `worst(curve.current_budget)`,
`each(3 * sigma(curves.linearity))`, and the CDAC's
([cdac.bench](../blocks/cdac/cdac.bench),
[cdac.spec](../blocks/cdac/cdac.spec)), whose fixture wires a DUT whose ports
are numbered (`b0` through `bd`), and which holds every step's DNL by the code
that it reaches, `worst(weights.dnl_magnitude[1:])`, and the mirror bank's
([mirror_bank.bench](../blocks/mirror_bank/mirror_bank.bench),
[mirror_bank.spec](../blocks/mirror_bank/mirror_bank.spec)), which weighs its
outputs by its schematic's multipliers, `schematic().mosfets["M3"].multiplier`,
holds each output's ratio about its own weight, `each(point.weights)`, samples
at a sum of conditions, and adds its wiring's coupling into its bias,
`sum(abs(layout().coupling["ibias"]))`: [ota.bench](../blocks/ota/ota.bench),
[ota.spec](../blocks/ota/ota.spec) and
[ota_low_offset.spec](../blocks/ota/ota_low_offset.spec).

A file is written in Python's syntax. It starts with an optional
[file comment](#file-comments). A bench then binds its formulas and fixtures and
calls `bench(...)`. A spec binds its formulas and calls `spec(...)`. Its words,
keywords and names follow Stick's rule
([stick_format.md, Words, keywords and names](stick_format.md#words-keywords-and-names)):

- A word of the format stands only before `(`, always with its brackets, and
  never as a value by itself: `fixture(...)`, `testbench(...)`, `pvt(...)`,
  `q("1 V")`, `pi()`, and the words that an expression reads by their fields,
  `p().bias_current`, the block's parameters, `r().load`, its use's
  requirements, `condition().vdd`, the condition, `condition()["iin"]`, an axis
  of the block's own, and in a spec `bench().offset`, what its bench names,
  `layout().area`, `layout().width`, `layout().coupling["ibias"]`,
  `process().threshold_gradient` and
  `pdk().resistor_classes["poly_high"].sheet_resistance`, the PDK's descriptor,
  and in both `schematic().mosfets["M0"].multiplier`, the block's source
  schematic.
- A keyword stands before `=` inside a call: `ground = net("vss")`.
- Any other bare name is one that the file binds, and is written bare where it
  binds it: a formula, `half_supply = ...`, and a fixture, `follower = ...`, at
  the top; a fixture's parameter, `common_mode := parameter("V")`, and a test's
  measure, `loop := bench().loop`, labelled where they stand, as Stick labels a
  thing ([stick_format.md, Labels](stick_format.md#labels-and-formulas-names)).
  A fixture's parameter is read in its fixture and a measure in its test, so two
  tests may each name a measure `curve`; but one bare name means one thing in a
  file, so no fixture's parameter or measure is named as a formula. So no word
  of the format's is reserved: a measure may be named `layout` or `max`, as
  `layout.area` reads the measure and `layout().area` the layout. Python's own
  words, `if`, `in`, `class`, `None`, are no names, as written or as their
  characters normalize (`ｉｆ` reads as `if`); soft keywords, `match`, `case`,
  `type`, are.
- A quoted string is a fixed value, `"tt"`, or a name that its entry declares.
  What an entry names of the circuit is a
  [reference](schematic_scripts.md#references), which says what kind of thing it
  names: `net("out")`, `source("VIN")`, `term("DUT/M1.g")`, `port("DUT.inp")`. A
  dict's key names what no expression reads by a bare name: an element, a
  measurement, which a spec reads as `bench().offset`, a test, a DC state or an
  activity.

Everything that a value computes is an expression of quantities, which the
quantity crate types: numbers, quantities as `q("0.95 V")`, names, the words'
fields, `+ - * / **`, parentheses, `abs`, `exp`, `ln`, `log10`, `max`, `min`,
`sqrt` and `pi()`, `to(x, "m")`, which states a value in a unit of its
dimension, and `amplitude_db`, `power_db`, `amplitude_ratio` and `power_ratio`,
which convert between a ratio and its level in dB
([Ratios in decibels](#ratios-in-decibels)).

## Formulas

A file binds its formulas at its top, each `name = <expression>`, as a stick
diagram binds its own ([stick_format.md, The file](stick_format.md#the-file)),
and reads each by its bare name:

```python
reference = condition().vdd / 2
gradient_budget = 0.1 * r().max_offset_3sigma_per_reference * reference
pvt = corners() * temperatures(-40, 27, 125)

spec(
    tests = {
        "output_swing": test(
            conditions = pvt,
            ...
            expect = [
                at_least(
                    curve.high,
                    (1 + r().min_output_range_per_reference) * reference,
                    label = "output_high",
                ),
                ...
```

- A formula of a value is an expression, which reads the words' fields, `p().x`,
  `r().x`, an element of a list or a map of them, `r().x[0]`
  ([Elements, ground and parameters](#elements-ground-and-parameters)),
  `condition().vdd`, and of a spec's `process()`, `q(...)`, `to(...)`, `pi()`,
  and the formulas bound above it; never a fixture's parameter, a measure, a
  derived value, a statistic or `layout().area`, which a test's derived values
  and expectations read in place, so that what a test reads of the drawn layout,
  which only the check after layout reads, stands in the test.
- A use reads it at its own condition, an instance's own `at = pvt(...)` too, as
  its expression written in place would give it: the same doubles, and a number
  where its expression is one, which scales a statistic. It is evaluated once a
  condition, when first read, and never copied into what reads it.
- A formula bound to a literal, a number, `q("40 degC")` or `pi()`, or to such a
  formula by its name alone, stands for the literal wherever it is read, as the
  evaluator reads a literal otherwise than a name: `-q("40 degC")` is a value,
  where a negated name of degC, dBm or dB means nothing, so
  `temp = q("40 degC")` makes `-temp` that value; and a literal exponent is read
  exactly. A formula of a constant, `n = 41 / 2`, is held to an integer
  parameter's range when the file is checked, as the constant written in place
  is.
- A spec's formula may bind a product of conditions, which calls an axis,
  `corners(...)`, `passive_corners(...)`, `temperatures(...)`, `supplies(...)`,
  `sweep(...)` or `points(...)`, or names a formula of conditions above it: its
  kind is what the bindings that it reads make it, so an alias of one,
  `other = pvt`, or a product of them, `pvt * hot`, is conditions too. A test's
  conditions read it as their axes, alone or in a product,
  `conditions = pvt * supplies(0.9, 1.0, 1.1)`. A formula of conditions may be a
  sum of products, as a test's conditions may (below), which a product that
  names it multiplies as one factor, each of its conditions before the sum with
  each of the sum's in their order, as conditions.py's `*` does. Conditions
  expand to at most 128 axes. A bench has no conditions.
- Each use is of its formula's kind, a value where an expression reads it, of
  its unit, and conditions where a test's do. A formula that reads `process()`
  is read by a test's derived values and expectations alone. A dimensioned
  value's exponent is read exactly, as the fraction that its written numbers
  make, `x ** (1 / 2)`, so no formula of a computed value stands in it, which
  would be read as a double; a formula of a number alone does, as its literal,
  and a dimensionless value's exponent, and a value in dB's, whose unit no
  exponent changes, which is evaluated whether written or named, reads any.
- A formula may be a table of cases chosen by an axis of the block's own, as a
  stick diagram's table chooses by a key
  ([stick_format.md, Tables](stick_format.md#tables)):
  `outp_level = {0: lowest, 1: middle, 2: highest}[condition()["output_case"]]`.
  Its key is an axis swept with `sweep(...)` in `1`, read alone, never a column
  of `points(...)`; its keys are number literals, the axis's values in `1`, each
  once, and there is no default: a test that reads it, through a formula, an
  instance that it measures or an expectation, is refused at a value of the axis
  that the table has no case of at a condition that reaches the table, which is
  every condition of the test where it reads the table outright, and those that
  choose the case where another table's case reads it. A table may have cases of
  other values, which no such condition reads, so a block states its mapping
  once, `bit2 = {0: 0, 1: 0, ..., 7: 1}[condition()["code"]]`, and a test sweeps
  the codes that it needs, its top one alone or four of eight. Its values are
  expressions all numbers or all quantities, each two of one dimension and one
  kind, as an axis's units are, so that `dB` stands beside no `V/V` or `1`, and
  a use reads the one that the condition chooses, typed at each case's unit,
  whether or not its test reaches the case, as a read of an axis is at each of
  its units: a table of a case in `V` and one in `yV` can't be raised to the
  20th power. What a case reads is read where its case is chosen alone: a test
  sweeps an axis that a case reads where its conditions reach the case, and a
  table that a case reads has a case of each value that its axis takes at those
  conditions. An axis's value is read as an index nowhere else: there is no
  `int(...)`.
- A spec's formula may be a dict by key, which weighs each element of a
  collection by its own key's value, as pandas multiplies two Series aligned by
  their index:
  `swings = {"outp": condition().vdd * 0.05, "fn": q("0.0225 V"), "clk": condition().vdd}`.
  A derived value's or expectation's value across a collection reads it by its
  bare name, in `each(...)`, `worst(...)`, `sum(...)`, `greatest(...)`,
  `least(...)`, `peak_to_peak(...)` or `greatest_to_least_ratio(...)`, or a
  limit of each key's own:
  `at_most(sum(abs(layout().coupling["inp"]) * swings), r().max_input_coupling, label = "inp_coupling")`
  is each aggressor's coupling times its own swing, F times V a charge, added.
  Its keys are strings, as a map's are, each once, at least one, and exactly the
  collection's: the run refuses a dict that lacks a key of the collection, or
  has one that the collection lacks, naming both. Its values are expressions, as
  a formula's value is, each a quantity, of one dimension and one kind, as a
  table's cases are, `dBV` beside no `V`; a use is typed at each of their units,
  as at a table's cases. Nothing else reads it: no expression outside a value
  across a collection, no field of it, `swings["clk"]`, no other formula, and no
  bench, which has no expectations.
- A spec's formula may be a list of axes' names,
  `kept = ["corner", "temperature"]`, which a reduction over a test's
  conditions' `over` and `per` alone read by its bare name, `per = kept`
  ([A spec](#a-spec)): no expression and no bench reads one.
- Where a number is written in place, an axis's values, `pvt(...)`'s and
  `samples`, no formula stands, as no expression does.
- A formula is bound once, a bench's apart from its fixtures, reads neither
  itself nor any formula below it, and is read somewhere, as Stick refuses one
  that nothing uses. A bench's formulas are its own and a spec's its own:
  neither file reads the other's.
- A formula has no `doc`: a binding has no keyword to carry one, as Stick's
  formulas carry no `why`. What a formula means goes in the `doc` of an entry
  that reads it.

## A bench

```python
half_supply = condition().vdd / 2

follower = fixture(...)

open_loop = fixture(...)

bench(
    measurements = {
        "offset": amplifier_offset(follower, inp = net("inp"), held = net("out")),
        "dc_gain": open_loop_response(
            follower,
            output = net("out"),
            source = source("VIN"),
            start = q("1 Hz"),
            stop = q("10 GHz"),
            per_decade = 20,
        ),
    },
)
```

The top of the file binds its formulas first, then its fixtures, each to its
name once, `follower = fixture(...)`, and holds nothing else; then `bench(...)`
ends it. A bench's fixtures and its measurements are one namespace, as a spec
reads both by name, `bench().follower` and `bench().offset`. A spec that
measures nothing, whose tests read only the layout or the schematic, as a
fixture of Ledare's may, has a bench of no measurements,
`bench(measurements = {})`, and its BUILD names no type (`types = []`): its
checks plan no simulation. A block's spec measures its power at least.

### Fixtures

A fixture is a testbench, drawn on `.schi`'s schematic grid with wires and
labels ([schematic_format.md](schematic_format.md),
[schematic_symbols.md](schematic_symbols.md)). Every element takes `at = (x, y)`
on the schematic grid (with optional `flip = True|False` and
`turn = 0|90|180|270`), and the fixture connects pins with `wires = [...]` and
`labels = [...]`:

```python
follower = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (18, 12)),
        "VDD": vsource(condition().vdd, at = (4, 6)),
        "IBIAS": isource(p().bias_current, at = (18, 4)),
        "VIN": vsource(half_supply, ac = q("1 V"), at = (4, 18)),
        "CL": capacitor(r().load, at = (32, 18)),
    },
    wires = [
        wire(net("inp"), [term("VIN.p"), port("DUT.inp")]),
        wire(net("out"), [port("DUT.out"), term("CL.a")]),
        wire(net("out"), [(26, 12), y(17), x(12), port("DUT.inn")]),
    ],
    labels = [
        label(net("out"), at = (32, 12), side = "right"),
        label(net("ibias"), at = term("IBIAS.n")),
        label(net("ibias"), at = port("DUT.ibias")),
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = term("IBIAS.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vss"), at = term("CL.b")),
    ],
    doc = "The OTA as a follower of half the supply.",
)
```

- **Placement:** every element in `elements` takes `at = (x, y)` as a tuple of
  non-negative integers (never a list `[x, y]`), and optional
  `flip = True|False` (default `False`) and `turn = 0|90|180|270`
  (counterclockwise degrees; default `0`). Canonical formatting omits default
  `flip = False` and `turn = 0`. For `driver(dut(), at = (x, y))` or
  `driver(dut(), child = part("X1"), at = (x, y))`, placement keywords stand on
  `driver(...)`, never on the inner `dut()` gate reference.
- **Wires and labels:** `wire(net("out"), [steps...], doc = ...)` connects the
  ports of the block under test and of a driver (`port("DUT.inp")`), the
  terminals of the other elements (`term("VDD.p")`), grid points (`(x, y)`), and
  orthogonal tracks (`x(n)`, `y(n)`).
  `label(net("out"), at = ..., side = ..., doc = ...)` places a net label at one
  of those (`at = port("DUT.vdd")`) or a grid point (`at = (32, 12)`), with
  optional `side = "top"`, `"bottom"`, `"left"` or `"right"` for non-ground
  labels. Because fixtures have no ports of their own and no variants,
  `port("out")` and `when` are refused. Single-pin labeled nets are allowed
  (testbenches may leave an unused output labeled for probing), and labels on
  the fixture's `ground` net draw as the ground symbol and take no `side`.
- **Symbols and displayed values:** `dut()` draws with the block's declared
  `Symbol` (or Ledare's default port box when the block has no schematic
  symbol); `driver(...)` draws as a triangle of its gate's pins, its inputs down
  the left, named where there are several, `y` (right), `vdd` (top) and `vss`
  (bottom), 6×6 of a gate of one or two inputs and two steps taller for each
  further one, its `4×` off the rows of the inputs' names; and `vsource`,
  `isource`, `resistor`, `capacitor`, `inductor`, `switch`, `vcvs` and `vccs`
  draw with Ledare's built-in ideal symbols
  ([schematic_symbols.md](schematic_symbols.md#built-in-device-symbols)).
  Because one fixture serves every condition, each ideal element displays its
  value as the `.bench` file writes it (for example `condition().vdd`,
  `r().load`).
- **Checking, rendering and tools:**
  - `bazel test //<pkg>:<block>_bench_scenes_test` (and
    `bazel build //<pkg>:<block>_<pdk>_bench_scenes`) validates every fixture's
    picture against the block's circuit and symbol.
  - `bazel build //<pkg>:<block>_<pdk>_bench_render` (tagged `manual`) writes
    `<fixture>.svg` and `<fixture>.png` for every fixture under
    `bazel-bin/<pkg>/<block>_<pdk>_bench_render/`.
  - `bazel build //<pkg>:<block>_<pdk>_bench_view` (tagged `manual`) writes
    `<block>_<pdk>_bench_view.html`, the verification views' page without
    results: a table of the spec's lines and their limits under each test's
    heading, whose "+" opens the test's description, conditions and measures,
    and an opened line's "How it is measured", its measurements' accounts and
    their fixtures' pictures, each element's value and each role on it; its
    `fragment` output group (`--output_groups=fragment`) is the view alone,
    `<block>_<pdk>_bench_view_fragment.html`, for a page that holds several, its
    `summary` output group (`--output_groups=+summary`) is its plain text, and
    `data` its content in binary (`ledare.spec.view.BenchView`). It simulates
    nothing.
  - `bazel build //<pkg>:<block>_<pdk>_verification_view` (`manual`, `testonly`)
    writes a page of the results of the spec check after layout beside those
    before it, and `<block>_<pdk>_prelayout_verification_view` of those before
    layout alone; a block without a layout has no results after layout, and its
    `<block>_<pdk>_verification_view` is its
    `<block>_<pdk>_prelayout_verification_view` (an alias, built once), so that
    every block with a spec has both names. The page before layout alone reads
    none of the layout, as the check that it shows doesn't, so it builds where
    the layout doesn't draw; a line whose test that check leaves out, as it
    needs the drawn layout, shows "needs layout" there, and "after layout" on
    the page that holds the check after layout. Each target's `fragment` output
    group (`--output_groups=fragment`) writes the view alone (`*_fragment.html`)
    for a page that holds several; by default the page omits saved simulator
    vectors for calls whose type draws a figure and trims each check's curves,
    figures, operating points and non-judged per-member samples to favoured
    conditions once the check's data passes 2 MB. Its `saved_curves` output
    group (`--output_groups=saved_curves`) writes a page with saved vectors
    beside figures (`*_saved_curves.html`), and its `all_curves` output group
    (`--output_groups=all_curves`) lifts that 2 MB trimming threshold so every
    condition keeps its curves, figures, operating points and per-member samples
    (`*_all_curves.html`; on a block without a layout, these groups write under
    `<block>_<pdk>_prelayout_verification_view_*`). Each page has a top row of
    its switches and the block's pill, a failure's notice where any line fails,
    then a table of the spec's lines, each on its own scale, a dot a condition
    against the limit's forbidden side, in the spec's order or the tightest
    first; a click on a line opens its detail in a row under it, one at a time,
    and none is open at the start, compact: its claim on one line, the rest
    behind "more": its value and margin at the chosen condition, its conditions
    as a grid of corners by temperatures or a list, the figure that its type
    shows of its result, with the line's limit on it where the units place it
    ([measurement_types.md](measurement_types.md#showing-what-it-judges)), or
    what its simulations saved (an AC analysis's magnitude and phase, a DC
    sweep's or a transient's vectors, a noise density and its sum), the chosen
    condition's highlighted, its values across them, a Monte Carlo line's
    samples, how it is measured, and where its limit comes from, down to the
    requirements and parameters that it reads. With the check after layout,
    either check gives the dots and the detail, the other a thin range beneath
    them. Of a variant with `pex_overrides`, the stage stays "before layout"
    (the parent's own layout isn't read), and the page adds four things (omitted
    of every other target): a `"Children"` toggle in the top row with a compact
    tally by form (such as `"2 extracted"` or `"1 schematic, 1 reduced"`,
    growing with distinct forms rather than the number of children), closed at
    first and opening an in-place box directly under the top row; that box
    listing each child with an extraction in it by its field with its form, its
    target, that the layout it was extracted from passes LVS (with its cell and
    GDS digest), of a schematic child the extracted blocks below it, that it
    wasn't placed on this process for an unplaced field, and underneath what
    isn't drawn (the wiring between the parent's children); the report's resting
    lines in "What the results rest on", counted with the rest; and a badge of
    its form (`"extracted"`, `"reduced"`, `"aggressively_reduced"`,
    `"capacitance_only"` or `"schematic"`) on each such child instance in a
    line's embedded schematic (including nested levels), with an asterisk where
    less was reduced than stated, which the box says. Whatever a click opens out
    of sight is scrolled into view. Their `summary` starts with the same tree
    where there is one, then gives each line's limit, worst value, condition and
    margin, then a table of the lines by conditions. It builds the check's pool
    and reports. The views' program, `@ledare//ledare/view/spec:bench_view`,
    takes `--fragment`, `--saved-curves` (keep saved simulator vectors beside a
    type's figure, which are omitted by default), `--all-curves` (lift the 2 MB
    per-check trimming threshold so every condition keeps its curves, figures,
    operating points and per-member samples; independent of and combinable with
    `--saved-curves`), `--id`, `--height` (a fixed height in pixels, in which
    the page's panes scroll; else it takes its natural height) and
    `--focus=<selector>`, as `results`, `frequency_response/dc_gain` (a line,
    its worst condition chosen), `frequency_response/dc_gain@ss,125` (a line and
    its condition, by its index, `@3`, by words that it alone has, or `@worst`),
    `test:noise` (its heading open), `how:frequency_response/dc_gain` (under
    "How it is measured") or `rest` ("What the results rest on" open);
    `measurement:loop` and `fixture:follower` open the first line that they
    measure under "How it is measured", and `state:`, `activity:`, a DC state's
    or an activity's name and `overview` open `rest`; a page opens on its URL's
    hash alike. A row's name that a key known only at run time gives a `%`, `/`,
    `@`, `:`, whitespace or a control character writes each of them
    percent-encoded, as `%25`, `%2F`, `%40`, `%3A` and `%20`; a condition is its
    index, or words, `125`, `27 °C`, `1.1x`, `iin=5 uA`, decoded alike.
  - `@ledare//ledare/spec/format:bench_places` prints resolved element boxes,
    pin coordinates and wire bends (even when wires fail checks); and
    `@ledare//ledare/spec/format:bench_shift` shifts coordinates `>= from` on
    `x` or `y`.

#### Elements, ground and parameters

- Each element has one entry in `elements`: `dut()`, the block under test, once,
  whose pins are its ports;
  `vsource(dc, ac = ..., ac_phase = ..., transient = ...)` and `isource(...)`,
  pins `p` and `n`, in V and A, the AC drive's phase an angle, `q("180 deg")`,
  beside its magnitude alone, and a waveform in a transient their fixture's
  ([below](#a-sources-waveform)); `resistor`, `capacitor` and `inductor`, pins
  `a` and `b`, in ohm, F and H; and `driver(dut())`, the chain of four copies of
  the block under test, a logic gate, or of a child of it,
  `driver(dut(), child = part("X1"))`, that drives a logic block's input in its
  activity, a module of its own that the runner builds. Its pins are its gate's
  ports, an inverter's `a`, `y`, `vdd` and `vss`: the first copy's input and the
  last one's output `y`. A gate of several inputs names the one that its copies
  chain, `driver(dut(), input = "a")`, each copy's `y` driving the next one's
  `a`; each other input is every copy's, a pin of the driver that the fixture
  holds as it holds the block's, on one net:
  `wire(net("held"), [term("VHELD.p"), port("XDRIVER.b")])` and
  `label(net("held"), at = port("DUT.b"))`. A gate's ports are its inputs, an
  output `y`, a supply `vdd` and a ground `vss`. The entries' order is the
  netlist's.

- `switch(on = ..., off = ..., threshold = ..., width = ...)` is a
  voltage-controlled switch, pins `a` and `b`, the ends of its resistance, and
  `cp` and `cn`, its control: its resistance from `a` to `b` is `on` where
  `v(cp, cn)` is at least `threshold + width / 2`, `off` where it is at most
  `threshold - width / 2`, and between them its logarithm goes from `off`'s to
  `on`'s as `3 s^2 - 2 s^3`, with `s = 1/2 + (v(cp, cn) - threshold) / width`.
  `on` and `off` are in ohm, `threshold` and `width` in V; each of the four is
  written, as none has a default, and a value outside the circuit's bounds is
  refused where the fixture's testbench is built. Its control is a net of the
  fixture, never a waveform of the element's own: a `vsource` of the fixture
  pulses it, a type drives that source, or an output of the block under test, or
  of its driver, controls it.

  ```python
  "SW": switch(
      on = q("1 kohm"),
      off = q("1e12 ohm"),
      threshold = condition().vdd / 2,
      width = q("0.1 V"),
      at = (10, 26),
  ),
  ```

  What it is in each analysis:

  - **At DC and in a transient** it is that law of its control at that instant.
    It has no state, so no hysteresis, and no charge, so it injects none and its
    control has no capacitive feedthrough. At an operating point it is in the
    state that its control's value there gives, so a transient that opens it
    starts from that state: where its control's source holds it on at the start,
    from the tracking state.
  - **In an AC analysis** it is its linearisation at the operating point: from
    `a` to `b` the conductance that its control's value there gives, and a
    transconductance from its control, `v(a, b)` times the conductance's slope.
    The two are apart: the transconductance is 0 outside the band and where no
    voltage is across the switch, and the conductance is the law's wherever the
    control stands. So a switch held on is a resistor of `on`, one held off a
    resistor of `off`, and one at its band's middle with no voltage across it a
    resistor of the geometric mean of the two, 31.6 Mohm of 1 kohm and 1e12 ohm.
  - **In a noise analysis** it contributes no noise of its own, but its
    conductance still shapes how the other elements' noise reaches the output: a
    fixture that wants its on resistance's noise puts a `resistor` in series and
    gives the switch a small `on`.
  - **In a Monte Carlo run** it has no mismatch, as an ideal element has none.

  So it is the neighbour without its charge and its noise: a block's bench that
  uses one measures the block's own share, and the real neighbour's is measured
  in the parent that places both.

  In ngspice its current at an operating point, and its control's
  transconductance in an AC analysis, are the law's within the sum of two
  allowances. The first is the card's arithmetic: 1e-8 of the law's current, and
  of the transconductance 1e-8 of |`v(a, b)`| × `G` × ln(`off` / `on`) /
  `width`, where `G` is the law's conductance at that control, so that it is
  defined where the law's slope is 0. The second is the law's greatest
  excursion, of the current or of the transconductance, where `v(cp, cn)` moves
  by up to four last places of the greatest of `|v(cp)|`, `|v(cn)|` and
  `|threshold|`, and `v(a, b)` by up to four of the greater of `|v(a)|` and
  `|v(b)|`, either way, an extremum inside those intervals included. Its current
  has `v(a, b)`'s sign and lies between `off`'s and `on`'s. A band of nanovolts
  beside pins at volts, or pins that stand at many times the voltage across the
  switch, is held to no more than those last places. The bound is measured where
  sources hold every pin of the switch. A control that the circuit makes, as a
  comparator's pair reading the block's output, is solved only to Newton's
  tolerances, which can leave it further out than four last places, and near a
  narrow band's edge its transconductance moves with it.

  Its band must be wide enough that four last places of its control move its
  current by less than the tolerance of its deck's operating points: at least
  about 1.3e-15 × ln(`off` / `on`) × |`threshold`| / `reltol`, where `reltol` is
  the tightest of the deck's analyses', 1e-6 of an operating point or a DC sweep
  and 1e-9 of one under a gradient, and of an AC, transient or noise analysis
  1e-3, which every band within the bounds meets. So a simulation that adds an
  operating point to a transient can refuse a band that the transient alone
  took. A switch of 1 kohm and 1e12 ohm at 1.65 V needs 46 nV, and 46 µV under a
  gradient; a narrower band is refused where its deck is compiled, naming the
  switch and the band that it needs.

- `vcvs(gain)` and `vccs(transconductance)` are the linear controlled sources,
  pins `p` and `n`, their output, and `cp` and `cn`, their control: a `vcvs`
  holds `v(p, n)` at its gain, in V/V, times `v(cp, cn)`, `vcvs(q("1 V/V"))`,
  and a `vccs` drives a current from `p` through it to `n` of its
  transconductance, in S, times `v(cp, cn)`, `vccs(q("1 mS"))`.

- `ground` is a net of the fixture, the circuit's ground.

- Values read the condition (`condition().vdd`, `condition().temperature`,
  `condition().supply_scale`) and its axes of the block's own
  (`condition()["iin"]`, [below](#axes-of-the-blocks-own)), the block's
  parameters and requirements, `p().x` and `r().x`, and the bench's formulas. An
  element of a list of quantities, exact lengths or numbers of the parameters or
  requirements is read by its position, from 0 and from the end where it is
  negative, `r().plates[0]`, `r().plates[-1]`, `r().codes[0]`, and of a map by
  its key, `p().levels["low"]`. Every expression, a spec's expectation's too,
  reads one element of them: the list or the map whole, or a range of a list, is
  refused; a type's repeated quantity or number parameter alone takes a list
  whole, `plates = r().plates` ([below](#measurements)). The checker types the
  element in its field's dimension, which states its kind too, so that
  `r().min_dc_gain`, of a field of `dB`, is a value in dB, as every file must
  state it, an exact length as a quantity of length ([below](#a-spec)) and a
  number's in `1`, and the run refuses a position that the file's list lacks, or
  a key that its map lacks.

- A fixture may take parameters of its own, each labelled with its name and
  stating its dimension, which its values read by name,
  `parameters = [common_mode := parameter("V")]`, and a use gives:
  `testbench(open_loop, common_mode = half_supply)` in place of `open_loop`.
  `testbench(...)` is no entry, so each of its keywords is a parameter of its
  fixture's, a `doc` too.

#### What a fixture doesn't model

A fixture has no behavioural element, whose value is an expression of its nets'
voltages or of time, as ngspice's `B` source is. Only the block under test, a
`driver(...)`'s gates and a `switch` change their conductance with a voltage,
only `vcvs` and `vccs` follow a net's voltage, linearly, and only an independent
source follows a waveform ([below](#a-sources-waveform)). So a neighbour of the
block that is no switch, linear source or waveform, nor drawn of them, as a
comparator with hysteresis or a latch that holds its decision, isn't modelled:
the real neighbour is in the parent block that places both, whose bench measures
them together.

A neighbour that switches or decides is drawn of the three:

- **A node that is driven, then left to itself,** as a sampler that tracks and
  then holds: a `switch` that a source's pulse opens, its `on` the sampler's on
  resistance and its `off` chosen from the droop that the measurement allows.
  One run simulates the moment of opening, and the hold starts from the state
  that the tracking leaves.
- **A loop around a logic block,** as a SAR converter's: an ideal DAC of `vcvs`
  in series, one for each of the block's outputs, of gains 2^i / 2^n; and a
  comparator of two switches, one from the supply and one from ground to a node,
  controlled by `v(vin, vdac)` and by `v(vdac, vin)`, whose decision two holds
  pass on for the block to read, each a switch into a capacitor buffered by a
  `vcvs` of gain 1, the first closed while the comparator's clock is high and
  the second while it is low. The pair's two switches have
  `threshold = q("0 V")` and one `width`, so that with their controls of
  opposite sign a difference at least half that band from zero puts one on and
  the other off. With a band of 20 µV and a difference of +16 µV, which meets
  the aperture's condition below, a pair at a sampler's threshold of 1.65 V
  copied leaves both off, and a pair at -1.65 V both on. The elements check none
  of what makes its decision the ideal one, so the bench states each and its
  measurement holds it:
  - **the aperture:** until the clock has left the first hold's band, which
    turns that hold off, the difference that the nodes have, not the input's
    nominal one, keeps its sign and stays at least half the pair's band from
    zero. Inside half the band both switches of the pair are between `on` and
    `off`, and the held level can be in part the previous decision;
  - **the settling:** the aperture starts a settling time before the clock
    enters that band, some time constants of `on` and the node's and the hold's
    capacitances;
  - **the level at the read:** what the second hold passes on meets the block's
    threshold for the decision from its setup until the block has read it. The
    holds are no latch: while the clock is inside their bands both conduct, each
    leaks through its `off`, and nothing holds the level from one clock edge to
    the next.

Two forms that stand in for such a neighbour stay valid, and are the better
choice where the run needs no more:

- **A resistor at two values,** a parameter of its fixture, measured once at the
  switch's on resistance and once at a large resistance,
  `testbench(sampled, resistance = q("1 kohm"))` and
  `testbench(sampled, resistance = q("100e6 ohm"))`: where each run is of one
  state and the moment of opening doesn't matter, as an operating point or an AC
  or noise analysis of the tracking or the held state, the resistor's noise
  among them; or where a large resistor only gives a node a level at DC through
  a whole run. A large resistance, a resistor's or a switch's `off`, is no open
  circuit. It gives the node a path at DC, and in a transient it still carries a
  current. Where a source holds its other end and nothing else at the node
  carries a current, the node moves toward that end with the time constant of
  the resistance and the node's capacitance: 100 megohm and 2 pF bring back 0.5
  % of a difference in a microsecond. Where the block gives the node a path of
  its own, as a transistor's junction does, neither figure holds. The node's
  level at DC is where the currents into it balance, and how fast the node
  returns to it is the block's to say as much as the resistance's, and can be
  far faster than the estimate. So read the node's level at the operating point,
  and its droop from a transient in which nothing else moves the node. Of two
  runs, neither simulates the moment of opening, and the open run starts from
  its own operating point, not from the state in which the other run ends.
- **A type that drives the decisions:** where the neighbour's timing is to be
  stated rather than to emerge from its elements' time constants, or a wrong
  decision is to be reported where it is made. A type of the block's own drives
  the independent source on the block's input, with `drive(...)`
  ([measurement_types.md](measurement_types.md), "Drives"), with the decisions
  that the ideal neighbour would make if the block were right. Its `extract`
  then checks, at each time at which the neighbour would sample, that the
  neighbour, given what the block's simulated outputs present then, decides what
  was driven. Agreement makes the run the closed loop's only so far as the
  driven waveform is the neighbour's own: the run starts in the loop's initial
  state, each decision is checked at the simulated edge that clocks the
  neighbour, not at a nominal time, and it reaches the block's input after the
  delay and with the edge that the neighbour would give it, which the type's
  parameters state. Where a decision disagrees, the result says where the run
  left the loop, not what the loop would have done after it. A search of several
  stages
  ([measurement_types.md](measurement_types.md#a-search-of-several-stages)) can
  drive each stage from the last one's results instead.

### A source's waveform

A source's value in a transient analysis is its fixture's, as its DC value is:
`transient = pulse(...)` or `transient = piecewise_linear([...])` after its
`ac`, as parts.py's `vsource` states one, of its `pulse` or of (time, value)
points. The power switch's gate rises to the supply at 1 ns and falls at 11 ns,
each edge 100 ps, its bench's formulas naming the times:

```python
"VSLEEP": vsource(
    q("0 V"),
    transient = pulse(
        q("0 V"),
        condition().vdd,
        delay = sleep_rises,
        rise = edge,
        fall = edge,
        width = sleep_falls - sleep_rises - edge,
        period = 2 * cycle,
    ),
),
```

- `pulse(initial, pulsed, delay = ..., rise = ..., fall = ..., width = ..., period = ...)`:
  at `initial` until `delay`, rising to `pulsed` in `rise`, held for `width`,
  falling back in `fall`, and again every `period`, as SPICE's PULSE. Its levels
  are of its source's dimension, V or A, and its five times in s, each written,
  as parts.py's `pulse` writes each into the netlist: a time that is 0 is
  written `q("0 s")`.

- A waveform that a fixture states is fixed by its bench: every instance on the
  fixture and every hook that reads it simulates it, as an activity's fixture
  drives its block. A stimulus that a type's parameters or its search choose, as
  a comparator's scan of input differences, is the type's, which drives the
  source that a role binds ([measurement_types.md](measurement_types.md),
  "Drives").

- So the amplifiers' settling step is their type's,
  `switched_capacitor_step(step, source = source("VSTEP"), ...)`, which drives
  the plate's source from its swing and its settling time and reads the output
  at the times that it chose; the fixture's `VSTEP` holds a value that the drive
  replaces, and its doc says so. Their slewing activities step the plate with a
  pulse, the fixture's, as an activity has no type.

- `piecewise_linear([(time, value), ...])`: each point's value at its time,
  linear between them and the last's after it, as SPICE's PWL, a list of one
  point or more, each a pair in parentheses, its time in s and its value of its
  source's dimension:

  ```python
  "VINP": vsource(
      common_mode + difference / 2,
      transient = piecewise_linear(
          [
              (q("0 s"), common_mode + difference / 2),
              (change, common_mode + difference / 2),
              (change + edge, common_mode + difference / 2),
          ],
      ),
  ),
  ```

  Its times, as they evaluate at the condition, are in order, two at one time a
  step, which the runner checks where it builds the fixture, as validate.py
  checks a circuit's: `PWL times must be non-empty and sorted`.

### Measurements

An instance is a call of its measurement type's name, as `ledare_measurement`
names it, of its fixture, by its name or `testbench(...)` of it, then the type's
parameters by keyword, each a field of its parameters message:

- a role takes a [reference](schematic_scripts.md#references), or a list of them
  where it is repeated: a field of `ledare.Net` a net of the fixture (declared
  by a `wire` or `label`), `output = net("out")`, and one of `ledare.Source` a
  voltage source of it, `currents = [source("VDD")]` (or `sources_for(...)`
  against a declared port group; see
  [Binding a source role to a port group](#binding-a-source-role-to-a-port-group)),
  and one of `ledare.Probe` where a voltage is read inside the block under test,
  by its path, the block's element's name and the instances' inside it joined by
  a slash, then a net, `probes = [net("DUT/tail")]` or `net("DUT/X1/mid")`, a
  device's terminal, `term("DUT/M1.g")`, or an instance's port,
  `port("DUT/X1.out")`
  ([A terminal's or a port's voltage](#a-terminals-or-a-ports-voltage)), whose
  figure the type gives by its path inside the instance, `voltages["tail"]`
  (`X1/mid` of `DUT/X1/mid`, `M1.g` of `DUT/M1.g`), and one of `ledare.Terminal`
  a MOSFET's drain, gate or source inside the block under test by its path,
  `broken_at = term("DUT/M11.g")`, the block's element's name and the instances'
  inside it joined by a slash, then the device's name and the terminal's, `d`,
  `g` or `s`, joined by a dot (`term("DUT/X1/M3.g")`), which the runner finds in
  the block's schematic and refuses before any type runs where the block has no
  such MOSFET, and after layout where no one node of its net separates its
  fingers from the rest of the net
  ([measurement_types.md](measurement_types.md#a-type), "A break"); every role
  is bound;
- a quantity is an expression of its field's dimension, a level of its linear
  unit too, which converts as a comparison converts it, `span = q("-20 dBV")`
  for a field in `V`, and never a value in dB for a linear field
  ([Ratios in decibels](#ratios-in-decibels)), a repeated one a list of them,
  `samples = [r().max_settling_time]`, or of a repeated requirement's elements,
  `plates = [r().plates[0], r().plates[1]]`, or a list of quantities or exact
  lengths of the parameters or requirements whole, its path alone,
  `plates = r().plates`, every element in its order, of the field's dimension
  (an exact length of length), and nothing else of it, no arithmetic, a range or
  a map, nor one figure, which is written as a list of one, `[r().load]`; a
  number, a `double`, `float` or integer field, an expression of dimension `1`,
  a repeated one a list of them, `codes = [0, 2047]`, or a list of numbers of
  the parameters or requirements whole, `codes = r().codes`, an integer's each
  whole and in its type's range (of a 64-bit field, within ±(2^53 - 1), which a
  double writes exactly), a `float`'s one that rounds to a finite float, held so
  element by element where the run binds it, and a 64-bit integer that the
  parameters or requirements hold, set or at its default, read within ±(2^53 -
  1\) alone, `[]` a list of none, a bool `True` or `False`, a string a string; an
  instance sets no other kind of field, a message, a map, an enum, or a list of
  bools, strings or messages, which the checker refuses, so a type that takes
  one from a bench takes it in a kind above;
- `at = pvt(corner = "tt", temperature = 27, supply = 1.0)` measures at that
  condition rather than its test's, and `doc = "..."` describes the instance
  (below): so a type's parameters have no field named `at` or `doc`, which the
  checker refuses. An explicit `supply` above the highest supply that the PDK's
  voltage figures allow is lowered to that cap, just as a test's `supplies(...)`
  are, and each lowered instance measured by the check's tests is reported in
  `SpecReport.supply_cap` with both the requested and applied supply; a supply
  at or below the cap stays unchanged and unreported.

#### Binding a source role to a port group

A repeated `ledare.Source` role may be bound against a declared port group of
the block under test, `dut_port_group("...")`, with
`sources_for(group, sources, terminal = "p" | "n")`:

```python
plates = sources_for(
    dut_port_group("bottom_plates"),
    [source("VB0"), source("VB1"), source("VB2"), source("VB3"), source("VB4"), source("VBD")],
    terminal = "p",
)
```

`terminal` is required (`"p"` or `"n"`). Before simulation, Ledare checks on the
call's effective fixture (in `.bench` files and in `.look` inline or
`altered(...)` calls alike) that the group exists on the block under test, that
the source list has the same length with no repeated sources, that the group's
DUT pins land on distinct nets in the fixture, and that at each position `i` the
chosen source terminal (`S_i.p` or `S_i.n`) shares the resolved fixture net of
`DUT.<member_i>` (so renamed fixture nets work, while swapped sources or a stale
variant fail at the call). At runtime a valid `sources_for(...)` lowers to the
same ordered source list as an explicit list and implies no output-vector
convention. Keep an explicit source list when sources share a DUT net or connect
through intervening passives such as series drive resistors. In `bench_view`, a
`sources_for(...)` role displays its group name, member count, and checked
per-member correspondence (`port → DUT.port → S.terminal` on its fixture net) in
both HTML and the plain-text summary; invalid bindings fail before `bench_view`
builds.

Each variant is an instance of its own: the OTA's bench has `transfer_curve` and
`fine_transfer_curve`, one for each spec. A type measures one kind of fixture,
so a fixture configured otherwise is measured by another type, not by a flag:
the OTA's `dc_gain` is an `open_loop_response` of `follower`, whose loop is open
at the frequencies that it analyses, and its `loop` a `loop_gain` of `in_use`,
the follower in unity feedback. A loop closed inside the block, which passes
through no net of the fixture, is a `broken_loop_gain` of a fixture where the
loop works, broken at a MOSFET's terminal on it, as a fully differential
amplifier's common-mode loop at its sense pair's gate:

```python
"cmfb_loop": broken_loop_gain(
    follower,
    broken_at = term("DUT/M11.g"),
    start = q("1 Hz"),
    stop = q("10e9 Hz"),
    per_decade = 20,
),
```

### A terminal's or a port's voltage

A probe of a pin reads the voltage where it is named: a device's terminal,
`term("DUT/M1.g")`, or an instance's port, `port("DUT/X1.out")`, at any depth,
`port("DUT/X1/X3.out")`. Before layout it is the net that the terminal or the
pin is on, through a port to the parent's net, so `DUT/M1.g` reads `inp` where
M1's gate is on the port `inp`. After layout it is the mean of the voltages
where the extraction puts it:

- a MOSFET's `d`, `g` or `s`: the mean of its fingers' pins, a gate always its
  own, and of both channel pins of each finger where its drain and its source
  are on one net;
- a PDK resistor's or capacitor's `a` or `b`: the mean of its units' ends, a
  resistor's end by its net either way round and both ends of each unit where
  its two ends are on one net, a capacitor's plate by its place in the card. The
  units are the extraction's cards of the device's key, its cell, its nets and
  its sizes: every card of the key where the device is alone of it, and of
  devices that share their key, as passives in parallel do, the cards whose
  places, the strips and plates of the drawn cells that hold them, give them to
  it. A card of a shared key that no strip or plate of theirs holds is refused,
  naming it;
- a PDK diode's diffusion, an N+ diode's cathode `c` and a P+ diode's anode `a`,
  where the diode is alone of its key; one that shares its key is refused,
  naming the others, as no place gives a diode's cards;
- an instance's port: the mean over its points, each of equal weight, of each
  point's weighted mean of the extracted nodes that stand for it. The parent's
  extraction makes a point of each of the pin's shapes in each tile of the
  shape's conductor that the shape covers, at the point of the tile nearest the
  shape's lower left corner, so a shape over several tiles gives several points;
- an element that no layout draws, an ideal one: its net.

A node on the fixture's ground reads 0 V and keeps its weight. A body, a
MOSFET's `b`, a resistor's `body` and a diode's other side, is refused: the
substrate or a well, which devices share. The runner refuses what it can't read
before any type runs. Where the schematic has a net named after a pin, `M1.d`,
the path reads the terminal, so `net("DUT/M1.d")` is refused with
`term("DUT/M1.d")` to write: to read such a net as a net, give it a name of its
own ([writing_a_block.md](writing_a_block.md)). The figure keeps its name before
layout and after, `M1.g`.

A reading is the weighted sum of the vectors of the nodes that it reads, which
the solver's plot holds as they are; no simulator vector is the mean. The
verification view adds the mean as a curve of its own beside its nodes' curves,
titled with its label and its mean in words, `v(DUT/M1.g), mean of 2 fingers`,
and captioned with the ground's share where some of its weight is on the
fixture's ground. A reading that no role of the line names is offered under
"Read at a terminal or a pin". The views light the probe at the net that the
terminal or the pin is on, before layout, as they light a net's probe.

## A spec

```python
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC: ...",
    no_steering = "a follower: ...",
    tests = {
        "frequency_response": test(
            conditions = corners() * temperatures(-40, 27, 125),
            measures = [dc_gain := bench().dc_gain, loop := bench().loop],
            expect = [at_least(amplitude_db(dc_gain.dc_gain), r().min_dc_gain, label = "dc_gain")],
        ),
    },
)
```

- The hooks: `dc_states`, each a fixture of the bench, `bench().follower` or
  `testbench(bench().open_loop, ...)`, one `typical = True`, or
  `no_dc_state = "why"`; `activities`, each
  `activity(fixture, stop = ..., step = ..., max_step = ..., period = ..., steered = ...)`,
  its transient's stop and time step, the most step that its solver takes where
  it bounds it, as `Activity`'s `max_step_s`, and the period that it ends with,
  each in s, or `no_activity = "why"`; and `no_steering = "why"` where nothing
  is steered. The DC states and the activities are one namespace.
- A test is named without `test_`. Its `conditions` are a product of
  `corners(...)`, `passive_corners(...)`, `temperatures(...)` in degC,
  `supplies(...)` as fractions of the nominal supply, `sweep(...)` and
  `points(...)`, the block's own axes ([below](#axes-of-the-blocks-own)); none
  is the nominal condition. They may be a sum of products, as conditions.py's
  `+` joins two sets, each product's conditions after those of the products
  before it,
  `corners("tt") * temperatures(-40, 27, 125) + corners("ff", "fs") * temperatures(-40)`,
  which prints broken before a `+` where a line doesn't hold it. A sum isn't
  written inside a product, `a * (b + c)`: bind it to a formula, and multiply by
  its name. An axis or column of the block's own is assigned where every product
  assigns it.
- Its `measures` are what it reads of the bench, each labelled with the name
  that its derived values and expectations read it by:
  `dc_gain := bench().dc_gain`,
  `offsets := monte_carlo(bench().offset, samples = 50)` or
  `cases := gradients(bench().offset)`. A measure's name is its test's: another
  test may name its own measure so.
- Its `derived` values are named intermediate figures of the test, each labelled
  `name := expression` (for example `kick := greatest(cycles.cycles.kickback)`),
  evaluated lazily once per condition when first read and not recorded as
  measurements. A derived value is typed and read in written order: each may
  read earlier derived values of the test, the test's measures, the spec's
  formulas and framework words (`p()`, `r()`, `pdk()`, `process()`, `layout()`,
  `schematic()`, `condition()`), and is a single figure — either a plain
  expression or a whole collection reduction (`sum(...)`, `greatest(...)`,
  `least(...)`, `peak_to_peak(...)` or `greatest_to_least_ratio(...)`, never
  `each(...)` or `worst(...)`). A derived name may not duplicate another derived
  name, a measure of the same test or a formula of the spec, may not refer to
  itself or a later derived value, and must be read somewhere in the test.
  Another test may reuse the same derived name. Each derived value holds at most
  one reduction (a collection reduction or a statistic; never both, and never
  two statistics; a second reduction reads a derived value from the first, and
  nothing reduces a Monte Carlo estimate). Outside `derived`, expectations keep
  every form accepted without `derived` — including arithmetic combining
  gradient sensitivities, and `each(...)`, `worst(...)`, `sum(...)`,
  `greatest(...)`, `least(...)`, `peak_to_peak(...)` or
  `greatest_to_least_ratio(...)` around a gradient sensitivity.
- Optional
  `after_layout = after_layout(conditions = ..., samples = ..., pdks = [...], why = "...")`
  narrows a test's post-layout check (on the extracted netlist) to a stated
  strict subset of its pre-layout conditions, fewer Monte Carlo samples, or
  both, while keeping the pre-layout check and every expectation and limit
  unchanged:
  - `conditions` uses the same condition-set algebra and formulas as
    `test(conditions = ...)` and must resolve, on every matching PDK (after any
    supply cap), to a non-empty strict subset of the test's pre-layout
    conditions, with no repeated authored conditions (checked before supply-cap
    coalescing, so distinct supplies capped to one voltage remain valid). This
    is validated on both pre-layout and post-layout checks so typos fail before
    layout runs.
  - `samples` reduces the sample count of every `monte_carlo(...)` measure in
    the test after layout (`2 <= samples <` each measure's pre-layout count,
    using seeds `1..=samples`). Complete post-layout omission (`samples = 0`) is
    not allowed here; use `unsimulated` in `BUILD.bazel` to skip a whole
    population across checks.
  - At least one of `conditions` or `samples` must be given, and `why` is a
    required non-blank reason explaining why full post-layout coverage is
    narrowed.
  - Optional `pdks = ["sky130A"]` restricts the subset to the listed PDKs,
    leaving omitted PDKs on all pre-layout conditions and samples; every name in
    `pdks` is checked at plan time against the configured PDKs of the target
    that supplied the spec (so a single-PDK variant inheriting a multi-PDK spec
    works without error). Omit `pdks` to apply to every PDK.
  - `after_layout` is refused on tests that run only after layout (`gradients`
    or `layout().area` / `layout().width`).
  - Every post-layout subset is recorded in `SpecReport.postlayout_subsets` and
    shown in the spec test summary (`25/225 conditions`), qualification table
    (with a cell footnote), sign-off table and view (`Spec` and any affected
    spec-held guideline row stay `OK` with an `"after layout, ..."` resting
    clause shown beside the rating even when collapsed, a qualified `Spec` lead
    sentence, and a result note, keeping the block finished), verification view
    (omitted conditions shown calmly as `"not run after layout"`), and sweep
    tables (keyed footnote marks on affected post-layout cells and
    `"Worst value over checked conditions"` in the legend).
- `run_only = True` marks a test for a reading: while any test of the spec is
  marked, both of its checks, before and after layout, plan, simulate and report
  the marked tests alone. Use it to ask a few tests a quick question, after a
  redraw say, without cutting the spec by hand. The formatter prints the mark
  first in its test, beside the test's name. In place of `True`, the mark may
  state conditions, as `conditions` does, a product or a sum of products or a
  formula's name: `run_only = corners("tt") * temperatures(27)`. The checks then
  run the test at those of the conditions that they would run it at that the
  mark chooses, as a look's `where` chooses: each condition that agrees with one
  of a product's on the axes that the product names, so that `corners("tt")`
  keeps every condition at tt, whatever its temperature and supply. One formula
  bound at the top can mark several tests,
  `reading = corners("ff") * supplies(1.1) + corners("ss") * supplies(0.9)`,
  each test keeping what it has of it; a mark that keeps none of a test's
  conditions is refused, as the test would run nothing. A reduction over
  conditions (`over`, `per`) runs each of its groups whole or not at all, as
  `after_layout` does. A marked test keeps all its measures and expectations,
  and its calls are named as the whole spec's are, so that its transients' and
  DC sweeps' sessions are the whole check's and come from the cache when the
  marks are gone ([simulations.md](simulations.md#bazel-ownership-and-caching)).
  A narrowed check never passes: its test prints the marked tests' verdict, then
  fails, saying how many of the check's tests ran, and the sign-off table rates
  its Spec line Not OK. A project's lint (`ledare_lint` with its `spec` checker,
  which `bazel build --config=lint //...` builds) refuses a marked test, so that
  no commit keeps the mark; the formatter's check accepts it, as the formatter
  wrote it. A check whose target's `unsimulated` leaves out every marked test is
  refused, as it would run none.
- Its conditions and its expressions read the spec's formulas (Formulas).
- Its expectations are `at_least(value, limit, ...)`, `at_most`,
  `between(value, low, high, ...)`, `within(value, target, <band> = ..., ...)`
  ([Bands](#bands)) and `is_true(value, ...)`, a functional check of a bool of a
  measure's result or every one across a collection,
  `is_true(worst(cycles.cycles.decided), ...)` (never a derived value), of no
  limit, each with its `label`, of ASCII letters, digits, `_` and `-`, with `{}`
  where `each(...)`'s key stands, once, in its label alone, as the selectors and
  the view's row ids name a line by it, and, where its limit holds a guideline
  of the PDK's, the guideline by its name in `ledare.Holds`,
  `holds = "RESISTOR_SIZE"`: resistors' size by a spread of Monte Carlo samples,
  `sigma`, a supply's wiring by a drop in V; a geometric spread,
  `geometric_sigma`, holds none. A value reads a measure's result by its fields,
  `loop.phase_margin`, and a map by its key, `supply_current.currents["VDD"]`;
  the test's derived values by bare name; a population through a statistic,
  `3 * sigma(offsets.offset)`, `abs(mean(offsets.offset))`,
  `threshold_sensitivity(cases.offset)`; and the framework's `layout().area`,
  `layout().width`, `process().threshold_gradient` and
  `process().current_factor_gradient`. A limit's bound reads what an
  expectation's value reads, a measure's figure or a derived value among them,
  except a Monte Carlo statistic (an estimate, directly or through a derived
  value); gradient sensitivities are quantities and may stand in a limit.
- At a condition whose measure calls all extracted cleanly, each expectation is
  evaluated independently in written order: one that can't be evaluated or
  recorded (for example, because a result leaves a field unset) records its own
  `TestError` naming its `label` and its position among the test's expectations
  (`TestError.expectation`) without stopping later expectations of the same test
  (within a single `each(...)`, keys recorded before one whose record fails are
  kept and that `each(...)` records one error; a refused measure extraction
  fails the condition before any expectation).
- `layout().area` and `layout().width` are the size of the cell that the block's
  layout draws, which only the check after layout reads: the check before layout
  leaves a test that reads either — directly or through a derived value — out
  whole, Unchecked, as it does a test that measures under the gradients across
  the die. So a test that reads the size measures nothing, which the checker
  refuses otherwise: the size is a test of its own, as
  `"area": test(expect = [at_most(layout().area, r().max_area, label = "area")])`.
- The layout's coupling into a sensitive net of the block's schematic, a bias
  port's too, is `layout().coupling["ibias"]`, a map by aggressor of the
  capacitance that the extracted block's wiring couples into it (generated in F;
  a check uses the unit that the block under test states): a mirrored net's less
  its image's, 0 of each aggressor before layout. A value of several reads
  across it, by its aggressors sorted, `each(layout().coupling["ibias"])`, and
  an expectation reads one aggressor's, `layout().coupling["ibias"]["outa"]`;
  the run refuses a net that isn't sensitive.
- Several figures are `each(...)` and `worst(...)` as an expectation's whole
  value, and `sum(...)`, `greatest(...)`, `least(...)`, `peak_to_peak(...)` and
  `greatest_to_least_ratio(...)` as an expectation's or derived value's whole
  value (never inside arithmetic, another reduction, a statistic or a formula,
  nor in a limit, but for `each(...)` as a bound of an `each(...)` expectation,
  below): `each` holds each key's figure to the limit as a measurement of its
  own, labelled by its key in the label's `{}`; `worst` holds every one to it as
  one measurement of the one nearest failing, which records its key, how many
  there are, and every member's key and value (and point estimate for a
  statistic of Monte Carlo samples) in `Measurement.every`, its label without
  `{}`. Their figures are an expression with one path of a measure's result
  across a collection, every element's figure: across a map,
  `each(headroom.voltages)`, by its keys, sorted by their code points; across a
  list, `worst(curve.current_budget)`, by its positions from 0; across a range
  of a list's positions, `worst(cycles.cycles[1:].decision_time)`, by their
  positions in the whole list, as a slice keeps them; and through the elements
  to each one's field, `each(step.outputs.settling[0])`. In a statistic it
  crosses each sample's figure, each key's statistic of its samples,
  `each(3 * sigma(curves.linearity))`. An index is an integer, `[0]`, `[-1]`; a
  slice a range of them without a step, `[1:]`; a map is read by its key. The
  expression's other operands are figures, `each(headroom.voltages / 2)`, each
  key's half. A path that crosses a collection outside them, or two, is refused,
  and so are two paths across one, each written whole with its slices and the
  fields after the crossing, `each(errors[1:] + errors[:1])`, whose keys nothing
  aligns; the same path twice is one. `each`'s figures may instead be a dict
  written in the file, each key a name and each value an expression as an
  expectation's value is, all of one dimension, in its written order,
  `at_least(each({"low": low.phase_margin, "high": high.phase_margin}), r().min_phase_margin, label = "phase_margin_at_output_{}")`.
  A bound of `each`'s limit may be each key's own, `each(...)` of a path across
  a collection with the value's keys,
  `within(each(point.ratios), each(point.weights), relative = r().max_ratio_error, label = "ratio_{}")`;
  the run refuses keys other than the value's. `sum` adds the figures of its
  path across a collection, as `each` reads them, in their order, as Python's
  `sum` adds floats, one measurement, its label without `{}`,
  `at_most(sum(abs(layout().coupling["ibias"])), r().max_ibias_coupling, label = "ibias_coupling")`;
  it adds no statistic of Monte Carlo samples (and inside `derived`, no
  statistic at all), and none of a collection of none. `greatest`, `least`,
  `peak_to_peak` and `greatest_to_least_ratio` take `sum`'s operands, one
  measurement whose label names no key, refusing a dict literal, a statistic of
  Monte Carlo samples (and inside `derived`, any statistic), `is_true(...)`, and
  (at run time) an empty collection: `greatest` and `least` return the greatest
  and least figures in their operand's unit, `peak_to_peak` returns the greatest
  less the least in the unit of its operand's differences (`K` of `degC`, the
  operand's own unit otherwise), and `greatest_to_least_ratio` the greatest over
  the least ([A spread by ratio](#a-spread-by-ratio)), converting mixed-unit
  members into the first member's unit before comparing. `sum` and
  `peak_to_peak` take no values in dB, no levels and no compound unit with a
  logarithmic part, which compose by ratio or take no arithmetic
  ([Ratios in decibels](#ratios-in-decibels)); `greatest` and `least`, which
  only order, take each, and `greatest_to_least_ratio` is the spread of values
  in dB and of levels. When written directly as an expectation's value, each
  records the member or members that set the value in
  `Measurement.collection_reduction`, ordered by the collection's order (map
  keys sorted by Unicode code points, list or slice elements in list order keyed
  by their position in the whole list from 0, repeated named messages in list
  order keyed by `name`): on a tie, the first member in that order is named; if
  any member is NaN, `greatest`, `least` and `peak_to_peak` return NaN (failing
  the expectation) and record the first NaN member in that order, where
  `greatest_to_least_ratio` refuses it; if all members are the same infinity
  (`inf - inf`), `peak_to_peak` returns NaN and names the first member as both
  ends. (A scalar expectation reading a derived collection reduction leaves
  `Measurement.collection_reduction` unset.) A formula's dict by key weighs each
  element by its own key's value, `sum(abs(layout().coupling["inp"]) * swings)`
  ([Formulas](#formulas)).
- A reduction over the test's conditions is `greatest(...)`, `least(...)`,
  `peak_to_peak(...)` or `greatest_to_least_ratio(...)` with `over`, the axes of
  the conditions that it collapses, and `per`, those that it keeps, left out
  where it keeps none, as an expectation's or a derived value's whole value:
  `peak_to_peak(op.currents["VDD"], over = "temperature", per = ["corner", "supply"])`
  is, at each corner and supply, the spread over the temperatures. The
  conditions alike in every axis of `per` form a group, which gives one value.
  Its argument is a figure at each condition: it crosses no collection, which a
  derived value reduces first,
  `kick := greatest(abs(run.comparisons[1:].kickback))`, and reads no statistic
  of Monte Carlo samples or of the gradients' cases, as nothing reduces an
  estimate. A derived value's reduction may read a figure of one population of
  Monte Carlo samples, and no other measure of its test, itself or through a
  derived value: it is then a value of each sample, which a Monte Carlo
  statistic alone reads,
  `drift := peak_to_peak(offsets.offset, over = "temperature", per = "corner")`
  held as `at_most(3 * sigma(drift), ...)`, the spread over the parts of each
  part's drift, as sample k is one part at every condition. The statistic pairs
  the samples by their numbers across its group's conditions; anywhere else, an
  expectation's own value, a bound or another reduction, a value of each sample
  is refused, as a population is. The axes are the condition's own, `corner`,
  `passive_corner`, `temperature` and `supply`, which a test's conditions have
  where any of their products states one, a product that states none being at
  its nominal value; and the block's own, a `sweep(...)`'s name or a
  `points(...)` table's, never a column, which they have where every product
  sweeps it, so that a test in which only some products sweep one holds no
  reduction over conditions. `over` and `per` name each axis that the argument
  varies over once, in one of them, and no other: a measure's figure varies over
  every axis of its test's conditions; a read of the condition over its axis,
  where the test has it, `condition().vdd` and `condition().supply_scale` the
  supply, `condition().temperature` the temperature and `condition()["iin"]` its
  axis; a formula over what it reads; and a derived value that a reduction over
  conditions gave over the axes of its `per`. So a test that later sweeps
  another axis that the argument varies over, as a measure's figure varies over
  every axis, makes the reduction an error until a list names it, a choice in
  the spec's text; a reduction of what doesn't vary over the new axis, as of
  `condition().temperature` beside an added supply, stays as it was. Each list
  is an axis's name, `"temperature"`, a list of them, `["corner", "supply"]`, or
  a spec's formula of a list of axes' names by its name ([Formulas](#formulas)).
  `sum(...)` takes neither, as a sum over conditions is refused. What reads a
  reduction's result reads nothing that varies over an axis that it collapsed,
  itself or through a formula or a derived value: a derived value's operands,
  and an expectation's value and its bounds together, so that
  `at_most(spread, condition().vdd * ...)` of a spread over the supply is
  refused, and a bound may read a spread as a value may. `greatest` and `least`
  give their argument's unit, `peak_to_peak` its differences' and
  `greatest_to_least_ratio` its ratio's
  ([A spread by ratio](#a-spread-by-ratio)), and the label names no key. Where
  the check is planned, before anything simulates, the groups are of the
  conditions as they resolve, a supply above the PDK's cap at the cap: two
  values equal in one unit are one point, and a table of points' row is one by
  its columns' values. Every group covers the same points of the collapsed axes,
  by their values, not their count, and at least two, so that a spread over
  unlike sets is a test of its own each; and a test whose resolved conditions
  hold one point twice holds no reduction over conditions. An expectation whose
  value or a bound reads a reduction over conditions, itself or through derived
  values, is held at each group of the axes that its value and its bounds keep,
  a case of the check of its own after its test's conditions' cases, which run
  the test's other expectations, if it has any. Its measurement a group, of
  `each` one a key, records the group's condition, of its test's axes those that
  it keeps, those that a reduction collapsed absent, and of the condition's own
  axes that the test doesn't state the nominal values, which every condition of
  it has; and its record (`Measurement.group`): the axes that it keeps, its
  conditions by their indices, and each reduction over conditions that it reads,
  each group of each once, appended when it is first read, before its members
  are read, and reused by its position when read again, so that a member names
  the records that it reads by their positions, earlier or later ones, with the
  axes that it collapses and keeps, its group's values, its value in its unit,
  and every member, a point of the collapsed axes in the order of its first
  condition, with the conditions that have it, its value in the members' unit,
  the first's (`degC` of a spread in `K`), of a derived value of a collection's
  reduction read alone the members that set that, and the earlier reductions
  that it reads; the greatest and the least, of those that tie the first in the
  members' order, or, of `greatest`, `least` and `peak_to_peak`, the first
  member that is no number, which makes the value none.
  `greatest_to_least_ratio` takes no such member: one that is no number, as one
  that isn't finite, or, of linear members, positive, fails the group, which
  records the test's error at the group's condition naming the member's point,
  of a sample too, as a member that gives no value does
  ([A spread by ratio](#a-spread-by-ratio)). A key of `each({...})` keeps the
  records that its value and the bounds read, with those that their members
  read, and not another key's. Of a reduction of each sample, the record keeps
  its kind, derived value, axes and group, marked `each_sample`, and no value or
  member, as a sample's value isn't kept; a member that gives no value at a
  sample, or a value that is no number or no finite one, fails the group, naming
  the sample too. A member that gives no value, as of a call that failed, fails
  its group, which records the test's error at the group's condition, naming the
  reduction's group and the member's point, with the label of the expectation
  held at the group, the group's conditions and the expectation's position among
  its test's (`TestError.label`, `TestError.group_conditions`,
  `TestError.expectation`), by which a reader tells it from another
  expectation's error at the same group; a group's measurement records the
  expectation's position too, and of `each(...)` its member's key, run-time keys
  too (`Group.expectation`, `Group.key`), as a label is no expectation's
  identity. A report's words say a group's measurement by its record, the axes
  that it keeps and then every axis that its reductions collapse,
  `ss, vdd 1.98 V, over temperature`, `over input`; an error at a group's
  condition, which holds no record, is said by the corner, the temperature and
  the supply that its condition lacks, as the datasheet and the sign-off table
  say it; and the datasheet and a sweep's table count a group's expectation's
  evaluations in groups, its diagnostics too, `falls short at 1 of 3 group(s)`;
  the spec test's summary and the verification view say what it reduces back in
  words, which count its groups,
  `at each corner and supply (15 groups): the peak-to-peak over 3 points of temperature`,
  and the view gives each group a place of its own in its line, named by its
  record, with the conditions whose calls its members read. A label is of one
  kind: one that an expectation held at groups has labels no expectation held at
  each condition, as its evaluations would be counted as neither. The checker
  refuses it of every label that it knows, an `each(...)`'s too, its label with
  each key in its `{}`, of a dict that it writes, `each({"span": ...})`, or of a
  dict by key that it reads, whose keys are the collection's; of an `each(...)`
  over keys that only the run's measurements know, the run refuses the label,
  recording its test's error with the label, once however its shards came and in
  whatever order, and no summary of it. A test's
  `after_layout(conditions = ...)` runs each group of its reductions over
  conditions whole or not at all, which the plan holds on both checks: after
  layout a reduction covers the points that it covers before layout, and the
  post-layout check runs and reports the groups that it keeps.
- A statistic reads one figure of its population, or an expression of its
  figures, which each sample or case gives a value of before the statistic takes
  them: `3 * sigma(dividers.voltages["out"] / condition().vdd) / target`, each
  sample's output over the supply. It reads one population of the statistic's
  kind, no other measure, no Monte Carlo estimate (directly or through a derived
  value) and no statistic, and is a quantity; it may read earlier non-estimate
  derived values of the test, and a Monte Carlo statistic a derived value of
  each sample of its population, a reduction over the conditions, as above.
- The PDK's descriptor is `pdk()`, which a spec's expectations and formulas
  read, as `process()`, and the block's descriptors hold
  (`@ledare//ledare/pdk:pdk_proto`): its fields by name; a list of named
  messages, as its classes, by an element's name,
  `pdk().resistor_classes["poly_high"]`; its quantities in their dimensions; its
  integers named `*_nm` lengths in nm, as `min_width_nm`, and any other integer
  a number; and a list of numbers by an element's position, as
  `pdk().spacings_nm[0]` would read one of a list of integers named so, a length
  or a number as its kind's singular field is.
- The block's source schematic is `schematic()`, which every expression reads, a
  bench's, a spec's and a hook's: the circuit that its generator makes of its
  parameters on the PDK, the same before and after layout, never the extracted
  netlist. It reads a MOSFET by its device's name and its multiplier, a number,
  `schematic().mosfets["M3"].multiplier`; a name that the schematic lacks, and
  any other field or device, is refused.
- Like units cancel, as in SI: a ratio of two quantities of one dimension,
  `V/V`, `A/A`, `W/W`, `F/F` or `m/m`, is of no dimension, one with `1`, `%` and
  `ppm`. So `V*(V/V)` is a voltage, a feedback factor `Cf / (Cs + Cf)` scales a
  gain that is held to a limit in `V/V`, and a ratio of currents may be held to
  a limit in `V/V`. A ratio keeps the unit that it is written or computed in,
  the divider's output over its supply in `V/V`, which its report records and a
  reader reads as what was divided; nothing reads more into it, as nothing reads
  more into `%` than 0.01. A spec that wants its report to say `V/V` of a ratio
  held to a number states the number in it, `q("1 V/V") * target`.
- An exact length, a block's `ledare.Length`, as `p().unit_length`, or an
  element of a list or a map of them, `p().unit_lengths[0]`, is a quantity of
  length in nm, its whole nanometres. A length over a length is of no dimension,
  and a square, `sq`, is a number, so a strip's squares,
  `p().unit_length / width`, times a sheet resistance in `ohm/sq` is a
  resistance in `ohm`, as `ohm/sq` is.
- A Monte Carlo statistic is an estimate with its confidence bounds, whose
  arithmetic carries units as a quantity's does. A number scales it,
  `3 * sigma(...)`, and divides it. A quantity multiplies and divides it, in the
  product or the quotient of their units: three sigma of drops in `V` over a
  sense resistance is a current, the same whether the requirement says
  `0.01 ohm` or `10 mohm`, and over a quantity of its own dimension, as a
  target, it is their ratio, of no dimension. A quantity shifts it,
  `mean(...) - q("5 mV")`; a number shifts one of no dimension as the quantity
  that it is in `1`, so `to(mean(gains.gain) / target, "%") - 1` is the mean's
  relative error, the ratio less 100 %. `to(...)` converts it as it converts a
  quantity, a spread of 0.02 to 2 %, and refuses a unit of another dimension or
  in dB, a level or a compound unit with a logarithmic part; no value needs one.
  `abs` and `-` take it. A statistic that is infinite or not a number, of its
  samples or of its arithmetic, is refused, as no limit holds one, and a NaN
  never passes. A mean of temperatures in `degC` takes no product or quotient:
  it shifts by a difference in `K`, and less a temperature is a difference in
  `K`, which takes both. A statistic takes no product or quotient with a value
  in dB, a level or a temperature in `degC`, nothing divides by it, and two
  statistics don't combine. A number is one written, a number's field or
  `condition().supply_scale`; a quantity is any other value, in `1` or a ratio
  of like units too, which a statistic tells from a number by how it is written,
  never by its unit.
- A spread is never negated: `-sigma(...)`, and a negative number or quantity
  that scales, multiplies or divides one, are refused, as a spread below zero
  would pass any upper limit, however large it is. Over a branch current that
  may be negative, write its size,
  `3 * sigma(tails.current) / abs(nominal.current)`. The checker refuses what
  the spec's text shows, a negation or a negative number written in place, and
  the run a negative figure.
- `mean` and `sigma` take no samples in dB, no levels and no compound unit with
  a logarithmic part ([Ratios in decibels](#ratios-in-decibels)); a geometric
  statistic takes samples in dB and levels, and an arithmetic of its own, which
  none of the above widens ([Statistics by ratio](#statistics-by-ratio)). A
  limit is a quantity, never a Monte Carlo statistic (directly or through a
  derived value).
- Parenthesize an expression as its steps are to round,
  `r * (condition().vdd / 2)`: each operation rounds, so the order of the steps
  is part of the double that it gives.
- A computed value is in the unit that its operators give, and a report records
  a measurement in its limit's unit: state a limit in the unit of its dimension
  that the report should record,
  `to(budget / process().threshold_gradient, "m")` rather than `V/(V/m)`. A
  measure's quantity figure is in the exact unit string stated by its result
  field's `(ledare.dimension)`
  ([measurement_types.md](measurement_types.md#a-type)), and literals,
  constants, numbers (including numeric fields, `condition().supply_scale`, and
  `schematic().mosfets[...].multiplier`), `condition()`'s own figures, tables
  whose cases are all fixed in one unit, plain derived values whose own
  expressions are exact, `to(..., "<unit>")`, and the conversions between a
  ratio and dB, `amplitude_db(...)` in dB and `amplitude_ratio(...)` in `1` and
  their powers' alike, have fixed units. An expression has a statically exact
  unit only when every leaf outside those is one of them (for example
  `to(r().x, "dBm") * q("3 dB")`, `2 * to(r().x, "V")` or
  `amplitude_db(r().ratio)`). Where a limit's bounds are all exact, the checker
  refuses units that the run would refuse before anything simulates: a range's
  bounds of two kinds, or that don't convert into each other, and a band that
  its target doesn't take or a tolerance that the band doesn't take about it
  ([Bands](#bands)). The checker refuses a statistic (`sigma`, `mean`,
  `threshold_sensitivity`, `current_factor_sensitivity`) of samples in dB, of
  levels or of a compound unit with a logarithmic part, and a geometric one of a
  temperature in `degC` or of a compound unit with a logarithmic part, whatever
  their unit's exactness, as their kind is the typing's, naming what to write;
  and one whose samples have an exact unit whose normative spelling exceeds the
  unit grammar's bounds (such as `g^34`), stating that without suggesting a
  respelling. Where an expression or limit bound reads any unfixed operand
  outside `to(...)` (a requirement, parameter or PDK quantity, an exact length,
  a `layout()` figure, a `process()` gradient, a swept axis, a multi-unit or
  unfixed table, or a statistic), the checker applies only dimension checks, and
  refuses a band about a target that it types as a level, in `degC` or in a
  compound unit with a logarithmic part where the band isn't one that such a
  target takes (the checker first types a swept axis in its first stated unit,
  then checks the other swept units in combination), leaving exact-unit checks
  to planning and run time. A requirement, parameter or PDK quantity read alone
  keeps its file's unit, but one of a field of no dimension, which reads in its
  field's declared unit, `0.001` of a field of `%` as `0.1 %` and `500 mV/V` of
  a field of `V/V` as `0.5 V/V`. When the target's checks are planned, a
  `between` or `within` (including over `each`, `worst`, `sum`, `greatest`,
  `least`, `peak_to_peak` or `greatest_to_least_ratio`) whose required operands
  have exact scalar units fixed by the target's files (`p()`, `r()`, `pdk()`,
  `process()`, `layout()` from the target's `BlockUnderTest`, and
  `schematic()`), its planned sweeps (`condition()["<axis>"]`), non-population
  measures' declared fields (typed from each field's declared unit, or `nm` for
  `ledare.Length`), plain value formulas of those and plain scalar `derived`
  values of those is checked before anything simulates — both bounds for
  `between`, and for `within` its target, with its tolerance too where that is
  known (so a band with a scalar target and a crossing tolerance such as
  `each(...)` is still checked). The exclusions — tables, keyed dicts, crossing
  bounds, statistics, collection reductions in `derived` and unset file fields —
  apply only to the operands each rule needs. A plan refusal establishes a
  mismatch in those resolved bound units before simulating (even if a run would
  fail that condition at extraction or fail that expectation's value before
  recording its limit), naming the source of any file, sweep, layout or
  declared-field unit in parentheses (such as `(r().min_dc_gain is in dB)`);
  under `each(...)`, a plan refusal names the label as written (its template)
  rather than expanding `{}`. The same plan-time refusal applies where bench
  tests and characterization scripts plan a spec's tests in process
  (`data_run.calls`, through `runner_extension.rs`). Whenever a run records
  cleanly, planning accepts. Every unit check that neither the static checker
  nor planning makes — including required operands that read a table, keyed
  dict, crossing bound, statistic or unset file field, and `at_least` and
  `at_most` runtime unit checks — is deferred to recording after simulating,
  where it is checked if the expectation evaluates its limit.
- A label is recorded in one unit ([A label's unit](#a-labels-unit)).

### By difference and by ratio

Two values compare in one of two ways, by their difference or by their ratio.
Each way has its own words:

| What the spec says | By difference | By ratio |
| -- | -- | -- |
| Combine two values | `a + b` | `a * b` |
| How two values differ | `a - b` | `a / b` |
| Repeat n times | `n * a` | `a ** n` |
| Spread of several | `peak_to_peak(...)` | `greatest_to_least_ratio(...)` |
| A band about a target | `within(..., absolute = t)` | `within(..., factor = f)` |
| Centre of samples | `mean(...)` | `geometric_mean(...)` |
| Spread of samples | `sigma(...)` | `geometric_sigma(...)` |

`within(..., relative = r)` is a third band, by difference, whose width is a
fraction of its target ([Bands](#bands)). Comparisons, `greatest`, `least`,
`min` and `max` only order values, and are the same either way. The names in the
two columns don't mirror each other: find a word's partner by this table.

### Ratios in decibels

Which column of [By difference and by ratio](#by-difference-and-by-ratio) a
value takes depends on its kind, of which there are three:

- **A linear value**, in `V`, `F`, `V/V`, `1` or `%`, takes both columns.
- **A value in dB** is a ratio written as its logarithm, and takes the ratio
  column alone. Two stages in cascade are `q("12 dB") * q("8 dB")`, 20 dB;
  `r().min_gain / q("6 dB")` is 6 dB under the requirement; `q("6 dB") ** 2` is
  12 dB, and its exponent may be any number, a formula's too. Every word means
  the same of a gain whether it is written in dB or as a number.
- **A level**, in `dBV` or `dBm`, is a magnitude against a fixed reference,
  written as its logarithm. Of the ratio column it takes three operations:
  `level * gain` and `level / gain`, a gain in dB, each a level, and
  `level / level`, a gain in dB. So `q("-20 dBV") * q("20 dB")` is 0 dBV, and
  `q("-6 dBm") / q("-36 dBm")` is 30 dB. A product of two levels and a power of
  one are refused: `q("0 dBm") ** 2` would be 0 dBm, and of the same power
  written in dBW, -60 dBW. A level converts to and from its linear unit with
  `to()`, as its unit fixes the conversion: `to(q("-20 dBV"), "mV")` is 100 mV.

A value in dB and a linear value share no arithmetic, comparison, collection or
reduction, and `to()` doesn't convert between them, as dB doesn't say whether
its ratio is of amplitudes, at 20 log10, or of powers, at 10 log10. Four
functions convert, each naming which:

| Function | Takes | Gives |
| -- | -- | -- |
| `amplitude_db(x)` | a ratio | `20 log10(x)`, in dB |
| `power_db(x)` | a ratio | `10 log10(x)`, in dB |
| `amplitude_ratio(g)` | a value in dB | `10^(g/20)`, in `1` |
| `power_ratio(g)` | a value in dB | `10^(g/10)`, in `1` |

A ratio is a number or a quantity of no dimension, as `V/V`, `A/A`, `W/W`,
`F/F`, `1`, `%` or `ppm`, which are one dimension, and no conversion reads which
of them its unit is written in: `power_db` of a gain in `V/V` is half its
amplitude's dB, which the writer chose. A gain that a measurement gives in `V/V`
is held to a limit in dB through the conversion that the spec writes, and a
least gain that the spec computes as a ratio is stated in dB alike:

```python
min_dc_gain = amplitude_db(0.5 / (accuracy * beta))

at_least(amplitude_db(open_loop.dc_gain), min_dc_gain, label = "dc_gain")
at_least(amplitude_db(response.gain), r().min_gain, label = "gain")
within(amplitude_db(response.gain), q("0 dB"), factor = q("0.05 dB"), label = "passband_gain")
```

`at_least(response.gain, q("26 dB"), ...)`, `to(response.gain, "dB")` and
`at_least(amplitude_db(response.gain), 26, ...)` are refused: a bare number is
linear. Each refusal says what converts them.

- A conversion's value is a quantity, in dB or in `1`, of a number too, and is
  recorded in its limit's unit as any value is.
- Nothing checks the choice of amplitude or power against the argument:
  `power_db` of a voltage gain gives half its dB.
- `amplitude_db` of a value in dB is refused, as it is one already, and so is
  `amplitude_ratio` of a number or a ratio, as it is a ratio already. A level,
  as `dBm`, is no ratio: `to()` converts it to and from its linear unit. A
  linear value of another dimension, as `V`, is no ratio either, and
  `to(x, "dBV")` states it as a level against its reference.
- A number never scales a value in dB or a level. `0.9 * g` of a gain in dB
  could mean 0.9 of its dB, 90 % of its amplitude or 90 % of its power, so it is
  refused: write the one meant, `g ** 0.9` for 0.9 of its dB, or
  `amplitude_db(0.9 * amplitude_ratio(g))` for 90 % of its amplitude, 0.92 dB
  less. `g / q("1 dB")` is the gain less 1 dB.
- `+`, `-`, a negation, `abs`, `sum` and `peak_to_peak` refuse a value in dB and
  a level, and each refusal says what composes them instead:
  `q("12 dB") + q("8 dB")` is refused, with a refusal that says to write `*`. A
  negative literal, `q("-3 dB")` or `-q("3 dB")`, is a value.
- A level and a linear value of its dimension still meet in a comparison, a
  collection, `min`, `max` and `to()`, converted:
  `at_least(amp.output_power, q("-10 dBm"), ...)` of a power in `W` holds, and a
  statistic in `W` held to a limit in `dBm` too, judged in `W`, so that a limit
  written `0 dBm` or `1 mW` decides alike: a bound below zero fails a lower
  limit in either, its report showing −∞ dBm. Two levels of one dimension
  against different references, `dBm` and `dBW`, convert into the first's unit
  before they compose or compare.
- A value that a bench gives a type's parameter, an element or a fixture's
  parameter may be a level of the field's linear unit, converted as a comparison
  converts it, `span = q("-20 dBV")` for a parameter in `V`; a value in dB is of
  no linear unit's dimension: a gain of 20 dB for a parameter in `V/V` is
  `amplitude_ratio(q("20 dB"))`.
- A ratio of 0 is −∞ dB, which compares: a response of no gain fails a least
  gain or a band about 0 dB, and stops no test. A negative ratio has no level
  and is refused; `amplitude_db(abs(x))` is its magnitude's. −∞ dB, and a level
  of no magnitude, as `to(q("0 W"), "dBm")`, order as the least, as `min`,
  `max`, `greatest` and `least` take them, and compose as the 0 that they are:
  times or over a finite value, or to a positive power, the result is still −∞;
  a quotient by one is a division by 0, refused as a linear one is, and so is
  one to a power of 0 or less. So
  `amplitude_db(out.gain) / amplitude_db(ref.gain)` stops where the reference's
  gain is 0, instead of giving +∞, which would pass any floor.
  `greatest_to_least_ratio` takes no member of −∞, over which the greatest has
  no ratio ([A spread by ratio](#a-spread-by-ratio)). A band about −∞ dB is
  refused, as its edges would be infinite.
- `mean` and `sigma` are the arithmetic mean and the standard deviation, which
  refuse samples in dB and levels, and a sensitivity of either, which would be
  in a compound unit with a logarithmic part, is refused too: the mean power of
  samples in `dBm` is `mean(to(x, "W"))`, and a statistic of gains is of their
  ratios, `sigma(gains.gain)` of a gain in `V/V`. The mean and the spread of
  their figures in dB are `geometric_mean(x)` and `geometric_sigma(x)`
  ([Statistics by ratio](#statistics-by-ratio)).

A unit with a logarithmic part over another, a slope as `dB/K` or `dB/%` or a
density as `dB/Hz` or `dBm/Hz`, takes no arithmetic, and no arithmetic makes
one: `g / q("100 K")` of a gain in dB is refused. A value in such a unit is
written, compared with another in it, and held to a limit or a range in it,
`between(supply.gain_slope, q("-0.002 dB/K"), q("0.002 dB/K"), ...)`.
`greatest`, `least`, `min` and `max`, which only order, take one; no statistic,
sensitivity, `sum`, `peak_to_peak` or `greatest_to_least_ratio` does, and no
band ([Bands](#bands)). A density against a reference, as `dBm/Hz`, converts to
and from its linear unit with `to()`, as a level does:
`to(q("-140 dBm/Hz"), "W/Hz")` is 1e-17 W/Hz, and a density of none,
`to(noise.density, "dBm/Hz")` of 0 W/Hz, is −∞ dBm/Hz, which compares and orders
as a level's −∞ does. One of a ratio, as `dB/Hz`, converts to no other unit.

### Bands

`within(value, target, <band> = ...)` holds a value in a band about a target, of
the kind that exactly one keyword states:

```python
within(ratio, target, relative = r().max_ratio_error)                 # target ± 2 % of it
within(vout, q("0.9 V"), absolute = q("5 mV"))                        # target ± 5 mV
within(gain, q("100 V/V"), factor = 1.1)                              # target / 1.1 to target * 1.1
within(amplitude_db(response.gain), q("0 dB"), factor = q("0.05 dB")) # 0 dB ± 0.05 dB
```

`absolute` and `relative` compare by difference: the target less to the target
plus a tolerance, or a fraction of the target's magnitude, so that a negative
target's band is as wide as a positive one's. `factor` compares by ratio: the
target over a factor to the target times it. About a target of 100,
`relative = 0.1` accepts 90 to 110 and `factor = 1.1` accepts 90.91 to 110: they
are different contracts.

The target's kind decides which bands it takes, and the value converts into the
target's unit, in which it is recorded:

- A linear target, as `V`, `1` or `V/V`, takes any of the three. An `absolute`
  tolerance is in any unit of the target's differences that converts into it,
  `q("5 mV")` about a target in `V`; a `relative` fraction and a `factor` are
  numbers or quantities of dimension `1`, `0.02` or `q("2 %")`.
- A target in dB or a level, as `dBm`, takes `factor` alone, with a tolerance in
  dB, `factor = q("0.05 dB")`, the band that "within 0.05 dB" means.
- A temperature in `degC` takes `absolute` alone, in `K`, as a ratio of
  temperatures in `degC` depends on where their zero is.
- A compound unit with a logarithmic part, a slope as `dB/K` or a density as
  `dB/Hz` or `dBm/Hz`, takes no band, as a value or as a target: `dB/Hz` may be
  a noise density or a filter's slope, so the unit names no tolerance. State the
  ends of its range with `between`.

A value in dB about a linear target, or a linear value about one in dB, is
refused, as they share no comparison. A tolerance in dB about a linear target is
refused, as it bounds a ratio: hold the value and its target in dB instead, as
`amplitude_db(...)` states a ratio ([Ratios in decibels](#ratios-in-decibels)),
and state the band as a factor. A band's domain is held before it is formed: an
`absolute` tolerance and a `relative` fraction are finite and not negative, a
linear `factor` is finite and at least 1 and one in dB finite and at least 0 dB,
and a factor's target is finite, and positive where it is linear. A band whose
edge comes out infinite is refused.

A range's upper bound converts into its lower bound's unit, in which its value
is recorded, `between(swing, q("100 mV"), r().max_swing)` with a requirement in
`V`. Units of two kinds, as a linear unit and a level, and units that don't
convert into each other, as `dB/Hz` and `dB/kHz`, are refused. Two spellings of
one band or range are the same but for floating-point rounding: a value within a
rounding of an edge may fall either side of it.

### A spread by ratio

`greatest_to_least_ratio(...)` is the greatest over the least, where
`peak_to_peak(...)` is the greatest less the least. It takes `peak_to_peak`'s
operands, across a collection or over a test's conditions with `over` and `per`,
and records the two members that set it as `peak_to_peak` does. Of linear values
it is their quotient, in the quotient of their unit by itself, which is of no
dimension as like units cancel, `A/A` of currents in `A`, `(V/V)/(V/V)` of gains
in `V/V`, `1` of values in `1` and a number of numbers, held to a limit in any
unit of no dimension; of values in dB or of levels it is the greatest less the
least, in dB, which is their ratio:

```python
at_most(greatest_to_least_ratio(mirror.currents), q("1.02 A/A"), label = "output_match")
at_most(
    greatest_to_least_ratio(
        amplitude_db(open_loop.dc_gain),
        over = "temperature",
        per = ["corner", "supply"],
    ),
    q("0.1 dB"),
    label = "gain_variation",
)
```

Of a gain from 10.000 to 10.012 over temperature, the second records 0.0104 dB
and the two temperatures that set it. `amplitude_db` of a derived `peak_to_peak`
of the gain would record −38.4 dB, the level of a difference of 0.012, and pass
any difference of gains up to 1.01: a difference is an amount, not a ratio, and
converts to nonsense that still checks.

- Over conditions it is an expectation's or a derived value's whole value, as
  every reduction is, so a conversion goes inside it:
  `greatest_to_least_ratio(amplitude_db(response.gain), over = "supply")`.
- Its linear members are positive and finite, and its members in dB and its
  levels finite. A member that isn't is refused, naming it, where the other
  reductions take it: of currents of −2 mA and −1 mA the greatest over the least
  would be 0.5, under any limit of a spread, so write
  `greatest_to_least_ratio(abs(...))` where their magnitudes are meant. −∞ dB,
  the level of a ratio of 0, as `amplitude_db` gives of a zero, is refused too,
  and so is a member that is no number.
- A temperature in `degC` is no member, as a ratio of temperatures in `degC`
  depends on where their zero is: their spread is `peak_to_peak(...)`, in `K`.
  Nor is a figure in a compound unit with a logarithmic part, as `dB/K` or
  `dBm/Hz`, which takes no arithmetic.
- Its members are of one kind. A collection that mixes a level with linear
  values, which the other reductions convert into its first member's unit, is
  refused, as the first member would decide between their quotient and their
  difference in dB.
- A quotient of currents is in `A/A`, as a ratio of two quantities of one
  dimension is, so its limit is stated in one, `q("1.02 A/A")`.

Its record is a reduction of its own kind, which a report's words and the
verification view say by its name: "the greatest-to-least ratio of 4, [outa] to
[outc]", "the greatest-to-least ratio over 3 points of temperature". A margin in
dB of one over conditions is written in the view beside a percentage, the ratio
that it stands for, where its members are levels whose unit says which: a
power's of levels of a power, as `dBm`, and an amplitude's of levels of an
amplitude, as `dBV`. So 3 dB under a ceiling of a spread of levels in `dBm` is
about +99.5 %. Any other margin of one is written in dB alone, as of members in
plain dB, which `amplitude_db(...)` and `power_db(...)` both give, since plain
dB doesn't say which ratio it is of.

### Statistics by ratio

`mean` and `sigma` are the arithmetic mean and the standard deviation, the
difference column's, and refuse samples in dB and levels. The mean power of
samples in `dBm` is `mean(to(x, "W"))`; the mean of their figures in dBm is
`geometric_mean(x)`. `geometric_mean` and `geometric_sigma` are the mean and the
standard deviation of the samples' logarithms:

- `geometric_mean` is in its samples' unit: of 1 V and 4 V it is 2 V, the same
  2000 mV of the samples in `mV`. Of samples in dB or of levels it is the mean
  of their values in dB, in their unit.
- `geometric_sigma` is a factor: a number of at least 1 of linear samples, and a
  value in dB of samples in dB or of levels. A report never gives it its
  samples' unit, so its limit is a number, as `1.05` or the same factor written
  `q("105 %")`, or a value in dB.
- Linear samples are positive and finite, and samples in dB and levels finite,
  so that −∞, the level of none, is refused; all are of one kind, and none a
  temperature in `degC` or of a compound unit with a logarithmic part. A sample
  that isn't allowed is refused, naming it by its position: of sink currents of
  −2 uA and −1 uA, write `geometric_mean(abs(...))` where their magnitudes are
  meant.
- Their bounds are `mean`'s and `sigma`'s of the logarithms, Student's t and the
  chi-square, exact where the logarithms are normally distributed. Samples that
  don't spread are refused, by a test of their logarithms about their mean,
  decided once of the samples before any conversion or power, the same of a
  factor near 1, a value near 0 dB, levels against any reference and the
  statistic to any power.

A geometric statistic takes one piece of arithmetic, `geometric_sigma(x) ** n`
of a positive number `n`, its bounds raised alike. Three sigma is `** 3`:

```python
at_most(geometric_sigma(amplitude_db(gains.gain)) ** 3, q("0.3 dB"), label = "gain_3sigma")
at_most(geometric_sigma(mirrors.current) ** 3, 1.05, label = "current_3sigma")
at_least(geometric_mean(tones.level), q("-12 dBm"), label = "level_mean")
```

Everything else is refused, with an error that names what a geometric statistic
takes: `3 * geometric_sigma(x)`, a product or a quotient with a value in dB, as
a spread of 2 dB over `q("3 dB")` would be one of −1 dB, a negative or zero
exponent, any arithmetic, `abs`, function or `to()` of `geometric_mean`, which
is recorded in its limit's unit as any value is, and two statistics combined. A
derived value that names a geometric statistic is one, with the same arithmetic,
`spread := geometric_sigma(gains.gain)` held as `spread ** 3`. A factor records
no relative margin, as a factor of 1 is no spread, and a geometric spread holds
no guideline (`holds`). A statistic's record says that it is geometric
(`Sampled.geometric`), as do a report's words, "the 95% bound of 30 samples'
geometric estimate 1.02", and the verification view draws its samples on a
logarithmic axis, or those in dB or of levels in equal steps of dB, with their
geometric mean and, of a geometric sigma, its factor either side of the mean by
ratio.

### A label's unit

A label is recorded in one unit. Where its records take one unit, at every
condition and in every expectation that states it, it is recorded in that unit.
Where they take units that differ within a kind — as an axis written `500 mV`
and `1 V` gives, two requirements that a file states in `mV` and in `V`, or as
`0 dBm` and `-30 dBW` of fields declared in `dBm`, or a table whose cases a file
so states — each record is converted into the unit that the checker types the
limit in: a field's declared unit, a unit written in the spec, an axis's first
written value's, or a table's or a keyed dict's first case's, which depend on no
file. The report converts them where it assembles the label's records, and again
where a check's shards merge, so that a merge records what a whole run does; a
shard alone records a label as its own records give it. Each measurement records
the unit that the checker typed its limit in (`Measurement.typed_unit`). A key
of `each(...)` that some conditions lack keeps its records' unit where they take
one. A conversion changes how a record is shown, never its verdict: each keeps
the verdict that its expectation gave it.

Two expectations may share a label where the checker types their limits in one
unit, and are refused where it doesn't, however a file spells them. The checker
refuses them where it knows the labels, by its first typing, the one at each
axis's first written value, which the run records; where only a run's results
show that two share one, as a key of `each(...)` that a measurement names beside
a label written out, the report refuses the label, once, however its shards
came. A label whose records are in units of two kinds, as `mW` and `dBm`, is
refused, as it was.

## Axes of the block's own

A block's own axis of conditions, as the current mirror's input current, is
`sweep("<name>", <value>, ...)` in a product of conditions, as conditions.py's
`sweep`, and an expression reads its value at a condition as
`condition()["<name>"]`, the condition's word with the axis's name as a key:

```python
pvt = corners() * temperatures(-40, 27, 125)

spec(
    tests = {
        "ratio": test(
            conditions = pvt * sweep("iin", q("5e-6 A"), q("20e-6 A")),
            measures = [mirror := bench().swept_input],
            expect = [
                within(
                    mirror.currents["VOUT"] / condition()["iin"],
                    ...
```

- The name is a string, named as a test is, and none of the condition's own,
  conditions.py's (`corner`, `temperature_c`, `supply_scale`, `sample`, ...),
  its fields that `condition()` reads (`vdd`, `temperature`), and `supply`, the
  condition's own axis that a reduction over conditions names (`over`, `per`),
  which a sweep can't name: a spec that sweeps an axis named `supply` is
  refused.
- Its values are quantities written in place, `q("5e-6 A")`, a fraction or an
  index in `1`, `q("0.5 1")`, `q("-1 1")`; never a number, a name or a computed
  value. A report records each in its own unit, as written, `iin=5e-06 A`, and
  `condition()["iin"]` reads it so, a quantity.
- A sweep stands in a test's conditions or in a formula of conditions, with the
  condition's axes or alone, its values each with every later axis's.
- A test sweeps a name once. Every unit of every sweep of it in a spec is of one
  dimension and one kind with every other: `A` and `uA` together, but not `dBm`
  and `mW`, of one dimension, as a read is typed in one of them and a level's
  arithmetic isn't a linear value's; nor `dB` and `V/V` or `1`, while `V/V` and
  `1` are one dimension. An axis swept in `dB` is read in dB. Each read is typed
  at each of the axis's units, as the runner reads each condition's value in its
  own: an axis swept in `V` and `yV` can't be raised to the 20th power, as
  `yV^20` is past the bounds of a unit's expression.

A bench reads an axis where what it measures depends on it, as an instance's
fixture's parameter, which a test then sweeps: the mirror's bench has an
instance for each input that its tests measure at, the swept one among them,

```python
"swept_input": operating_point(
    testbench(mirror, input_current = condition()["iin"]),
    currents = [source("VOUT")],
),
"highest_input": operating_point(
    testbench(mirror, input_current = q("20e-6 A")),
    currents = [source("VOUT")],
),
```

and its ratio's test measures `bench().swept_input`, its current's test
`bench().highest_input`. The checker holds each read to a condition that has the
axis: a test whose measure's instance reads one, in its arguments, its fixture's
parameters' values or its fixture's elements, directly or through a formula,
sweeps it, and so does a test whose derived value or expectation reads one; a DC
state or an activity reads none, of its fixture's or its values or times, as a
check builds it at conditions of its own, the nominal one or its use's, which
sweep no axis of the block's own. Each refusal stands at the read, or at the
test's measure, naming where the bench reads it:

```text
current_mirror.spec:42:43: test current measures bench().swept_input, which reads condition()["iin"] at the bench's 27:47, and its conditions don't sweep iin: sweep it in them, as sweep("iin", ...), or measure an instance that reads none
```

### Points of several values

Where each point sets several correlated values at once,
`points("<name>", columns = [...], rows = [[...], ...])` states them as one axis
whose rows each assign every column together:

```python
"code_transition": test(
    conditions = pvt
    * points(
        "transition",
        columns = ["before", "after"],
        rows = [
            [q("0 1"), q("7 1")],
            [q("7 1"), q("0 1")],
            [q("3 1"), q("4 1")],
            [q("4 1"), q("3 1")],
        ],
    ),
    measures = [response := bench().transition],
    ...
```

The bench reads each column by its name, `condition()["before"]` and
`condition()["after"]`, just as it reads a swept axis (including for an integer
parameter when the column's values are in `1`, as `CodeTransition`'s `before`
and `after` are). A report records each column of the row in `Condition.swept`
in its written unit, with no record of the table's axis name.

- The axis's name and each column's name follow the same naming rules as
  `sweep(...)`: named as a test is, and none of the condition's own, but a
  column may be named `supply`, which names an axis alone, as `over` and `per`
  read a table by its axis's name, never by a column. `columns` lists at least
  one distinct column name, and `rows` lists at least one row, each with one
  written quantity (`q(...)`) per column. `points(...)` takes no `doc`.
- A column is read, and the axis's name is not: `condition()["transition"]` is
  refused, naming the table's columns, and a column may not share a `points`
  axis's name.
- An axis's name is a `sweep(...)`'s or a `points(...)`'s, never both in one
  spec, and every `points(...)` of the same axis name in a spec has the same
  columns in the same order.
- Each column's values are of one dimension and one kind across every row, every
  table and any `sweep(...)` of that name in the spec, and each read is typed at
  every unit the column takes.
- A product of conditions assigns any name at most once: a product that assigns
  the same name through `sweep(...)` and `points(...)`, or through two
  `points(...)`, is refused.
- A column of `points(...)` does not choose a table of cases: a table's key is
  an axis swept with `sweep(...)` in `1`, and a test whose conditions assign the
  key as a column where they reach the table is refused. Use `points(...)` where
  each point's values are quantities written in place (such as the current DAC's
  `transition`), and a table of cases where a case's values are computed
  formulas (such as its `output_case`, whose levels compute from `r()` and
  `condition().vdd`).

## File comments

A bench or spec can begin with a [file comment](stick_format.md#file-comments).
The model stores its leading `#` lines and the formatter writes them back in
order, unwrapped, with one blank line after them. Comments after the first
statement starts are refused.

## Entry documentation

A note is the `doc` of the entry that it describes, `doc = "..."`. The model
keeps the note, a GUI shows and edits it beside its entry, and the printer
writes it back.

- An entry takes a `doc`: in a bench, `fixture(...)`, each element's word
  (`dut`, `vsource`, `isource`, `resistor`, `capacitor`, `inductor`, `driver`,
  `switch`, `vcvs`, `vccs`) and each measurement, after its parameters and `at`;
  in a spec, `test(...)`, each expectation, after its `label`, `dc_state(...)`
  and `activity(...)`.
- A `doc` is optional, always the last keyword, one literal string, and neither
  empty nor blank. A formula takes none. It has no meaning: it describes its
  entry, with its reasons where they matter, as a docstring does.
- A `doc` is prose: a long one is a `"""` block, wrapped at its words, and so is
  a long reason ([Prose](#prose), below).
- `no_dc_state`, `no_activity` and `no_steering` stay what they are: the reasons
  that a spec must give for an absence.

## In the block's BUILD

A block's bench and the spec that its measurements are held to are its
verification, a target of its own, `ledare_verification` from
`@ledare//ledare:ledare.bzl`, which the block names in its `verification`, as
the low-offset OTA does:

```starlark
ledare_verification(
    name = "ota_low_offset_verification",
    bench = "ota.bench",
    spec = "ota_low_offset.spec",
    measurements = _TYPES,
    parameters_message = "blocks.ota.OtaParameters",
    requirements_message = "blocks.ota.OtaLowOffsetRequirements",
    process = "//blocks:process.txtpb",
    deps = [":ota_proto"],
)

ledare_block(
    name = "ota_low_offset",
    ...
    verification = ":ota_low_offset_verification",
)
```

`measurements` are the `ledare_measurement`s that the bench instantiates; `deps`
are the `proto_library` targets of the messages that the bench and the spec
read, whose descriptors, with the condition's
(`@ledare//ledare/spec:measurement_proto`), the verification gathers in
`name_descriptors`; the messages are named in full, as a spec of data declares
none, the parameters message too, which must be the block's, as the verification
can't depend on the block that names it; and `process` is the
`ledare.spec.ProcessGradients` textproto (`.txtpb`, compiled to binary as
`name_process.binpb`) or `.binpb` of the gradients that every spec assumes, for
a spec that reads `process()`. A bench held to two specs is two verifications,
as the OTA's and the low-offset OTA's are; blocks that share both name one, as
the voltage divider's two do. The values of the requirements stay each block's
and variant's, in its `requirements_files`. A verification stands without a
block too, as the sign-off checks' fixtures' specs do.

The block's spec checks are then the runner's (`name_<pdk>`,
`name_<pdk>_report`, ...), and so are its variants'. The verification's files in
one, `name_data_spec`, are the spec's class that the block's sweep imports
(`ledare.spec.data_spec:<file>`), and their hooks alone, `name_hooks_spec`, the
class that the checks that read its DC states and activities, the requirements'
tool and the children test import, each file an input of what reads it alone, so
that an edit of a test or a `doc` reruns no layout and no check of a hook. Of
its Python, what imports the spec as a class (`name_spec_deps`) reaches the
programs that read the spec, and the measurement types' libraries
(`name_measurement_types`) the sweep and a variant's alone, which the block's
`name_measurement_types` forwards.

## Checking

The checker reads a bench and a spec with the descriptors of the block's
parameters and requirements and of the condition, each type's description, which
`ledare_measurement` makes (its messages' full names and descriptors and its
roles), and the block's ports, typing each measure's quantity figures in the
exact units their result fields state so that mismatched units in `between` and
`within` limits are refused before any simulation runs. Each error stands at its
place, with what to write instead:

```text
ota.bench:97:22: CL is a capacitor of follower, where source binds a voltage source of the fixture: of its elements, VDD and VIN are
```

A form of an earlier version of the format is refused with what to write now:
`parameters.bias_current` with `p().bias_current`, a fixture named by a string
with its name, `open_loop(common_mode = ...)` with
`testbench(open_loop, common_mode = ...)`, `bench.offset` with `bench().offset`,
`at = condition(...)` with `at = pvt(...)`, `pi` with `pi()`, and an entry's
comment with `doc = "..."`. A formula's errors stand where it reads what it
can't, or at its name where it is bound twice or read nowhere.

```text
ota_low_offset.spec:2:1: the formula gradient_budget is read nowhere: read it, or remove it
```

The build reads and checks each block's `.bench` and `.spec` files against its
descriptors, measurement types, and schematic ports, and
`bazel run //:format.check` holds them to their canonical text (below).

## Formatting

A file has one canonical text, which the printer writes of its model
(`print_bench`, `print_spec`), as Stick's does
([stick_format.md, Formatting](stick_format.md#formatting)): a GUI that edits
the model prints it so, and the text reads back to the model. The formatter
reads a file's shape alone, as the reader does, without its block's parameters,
requirements or types, and prints it: in a Ledare checkout (or a project
configured with `ledare_format` from `@ledare//ledare/format:defs.bzl`),
`bazel run //:format` formats every `.bench` and `.spec` file with `spec_fmt`,
and `bazel run //:format.check` checks them; both take paths after `--`. A file
whose shape doesn't read is left as it is, and its diagnostics fail both. A
project's lint (`ledare_lint`, which `bazel build --config=lint //...` builds)
checks each file so too, and refuses besides a spec's test marked
`run_only = True`, a reading's mark that no commit keeps; the formatter prints
the mark, and its check accepts it.

- The [file comment](#file-comments) first, with its lines unwrapped.

- Other lines are up to 100 characters. A call, list or dict stays on one line
  where it fits. Longer ones break after the opening bracket with one element
  per line and a trailing comma. `fixture(...)`, `bench(...)`, `spec(...)` and
  `test(...)` are always broken, and so are the dicts `elements`,
  `measurements`, `dc_states`, `activities` and `tests`, and the geometry lists
  `wires` and `labels`; a test's `measures`, `derived` and `expect` stay on one
  line where they fit.

- A file's formulas follow the file comment, one to a line, and a blank line
  after them, as Stick writes a diagram's; then a bench's fixtures, each bound
  to its name and followed by a blank line, then `bench(...)`; a spec's
  `spec(...)` follows its formulas.

- A formula that doesn't fit on its line is broken before its outermost
  operators, as an expression is, in parentheses, which a statement at the top
  of a file needs to continue over lines, as Stick parenthesizes a broken
  formula: `budget = (` and the operands below it, then `)`. A call is broken
  after its own bracket, without them.

- Keywords in the order of each word's signature: a fixture's `parameters`,
  `ground`, `elements`, `wires` and `labels`; an element's value keywords (a
  source's `ac`, `ac_phase` and `transient`, a driver's `child` and `input`, a
  switch's `on`, `off`, `threshold` and `width`), then `at`, `flip` and `turn`;
  a label's `at` and `side`; a spec's `dc_states`, `no_dc_state`, `activities`,
  `no_activity`, `no_steering` and `tests`; a test's `conditions`, `measures`,
  `derived` and `expect`; a DC state's `typical` and `steered`; an activity's
  `stop`, `step`, `max_step`, `period` and `steered`; `pvt(...)`'s `corner`,
  `temperature` and `supply`; `points(...)`'s `columns` and `rows`; a pulse's
  `delay`, `rise`, `fall`, `width` and `period`; an expectation's `label`. An
  instance's type's parameters stand in the model's order, as the formatter
  knows no type's fields, and then `at`. `doc` is last.

- What says nothing is left out: an empty `parameters`, `wires`, `labels`,
  `dc_states`, `activities`, `conditions`, `measures`, `derived` or `steered`,
  `flip = False`, `turn = 0`, `typical = False`, and a `testbench(...)` that
  gives no parameter. An activity's `steered` is a port where it is one, as a DC
  state's is, else a list.

- A dict or a list keeps the model's order and isn't sorted: an element's order
  is the netlist's, a derived value's its typing order, and a test's, a
  measure's and an expectation's the report's. A label stands before its value,
  `curve := bench().transfer_curve`, with a space on each side of `:=`.

- An expression prints from the tree that Ruff's parser reads of it, so that its
  order of evaluation, and so the doubles that it gives, are kept: an operator
  between spaces, `q("1 V") + q("2 V")`, a sign against its operand, `-x`, and
  parentheses only where Python's precedences need them to keep the tree:
  `a * (b / 2)` keeps them, and `(a * b) / 2` is `a * b / 2`. An integer is
  written in decimal, `0x14` as `20`, and a float as Python's `repr` writes it,
  `1E3` as `1000.0`. Where it doesn't fit, it is broken before the operators of
  its outermost operation, the first line holding as many operands as fit and
  each other on a line of its own at the first's indent, which the brackets
  around it continue, or a call after its opening bracket; `q(...)` and a word's
  call, `p()`, are never broken.

- A temperature of a condition that is a whole number is an integer,
  `temperatures(-40, 27, 125)`, and a supply's fraction a float,
  `supplies(0.9, 1.0, 1.1)`, `supply = 1.0`.

- A string is written as JSON writes it, in double quotes with `"`, `\` and the
  control characters escaped, on one line, which may be longer for it; only
  prose is broken (below).

A text that reads formats as one that reads, as the reader holds a text and its
canonical text alike. Brackets are counted as tokens, so a bracket inside a
string, a block's too, is none. An expression is charged its operators, brackets
and keywords as the format writes it too, among the brackets that the format
writes around it, so a sum of 37 operands `(+++++q("1 V"))` is refused, whose
parentheses, which the format leaves out, closed their operators' charge; a
formula's expression is charged its binding's `=` too, and the parentheses that
the format writes where it breaks it. An expression is at most 1000 bytes long
as the format writes it on one line, so `1e15` repeated 48 times is refused
though its text is 239 bytes long; and a file is at most 256 KiB as written and
as the format writes it, each line of its blocks indented. An expression that
the printer can't write is refused where it is read. And the formatter reads its
output back, leaving a file as it is, with a diagnostic, where its canonical
text wouldn't read to the same model.

The low-offset OTA's limit per threshold gradient, an expectation's argument,
breaks so:

```python
to(
    0.1 * r().max_offset_3sigma_per_reference * (condition().vdd / 2)
    / process().threshold_gradient,
    "m",
),
```

### Prose

A `doc`, wherever it stands, and a reason, `no_dc_state`, `no_activity` and
`no_steering`, is prose, which the printer writes as a `"""` block, wrapped at
its words, where it doesn't fit on its line, as `doc = "...",` would stand past
100 columns, or holds a paragraph break; else as a `"..."` string. Nothing else
is prose: a name, a reference's name, a label and a unit are `"..."` strings.
The OTA's transfer curve's doc:

```python
            step = q("0.0001 V"),
            doc = """
                The output range over which the open-loop gain is at least half its peak, inp swept
                200 mV either way of half the supply, so that the output reaches where the gain
                falls to half at the lowest gains that the OTA is sized for, ota_fast's about 30 dB,
                in steps of 0.1 mV, 3 to 36 mV of output at 30 to 51 dB.
            """,
```

- The block opens with `keyword = """` at the keyword's indent; its text stands
  one level deeper, as many words to a line as fit in 100 columns with the
  indent, a word longer than that on a line of its own; a blank line parts its
  paragraphs; and `""",` closes it at the keyword's indent.
- A block reads as its words. Each line's indent and trailing blanks, a blank
  being a space or a tab, are dropped, and so are the blank lines before and
  after its text; within a paragraph, its line breaks and runs of blanks read as
  one space; and a blank line, or several, parts paragraphs, which the model
  holds apart by `"\n\n"`. Its text may start right after the opening `"""`, and
  end at the closing one; `'''` reads as `"""`. Any other character is a word's,
  a space that isn't ASCII's too, as U+00A0 or U+3000.
- A block holds no `\`, which a string reads as an escape, and isn't raw
  (`r"""`): the reader refuses both, and a triple-quoted string where no prose
  stands, a label's or a unit's, saying what to write.
- So the printer writes a block only where it reads back as its string exactly.
  A string with whitespace at either end, two spaces in a row, a line break but
  a paragraph's `\n\n`, a tab, any other whitespace but a space, a control
  character, a `\` or `"""` stays a `"..."` string, however long: prose whose
  whitespace is exact is written so. The formatter never changes a string's
  value, nor refuses one, of a file or of a GUI's model.
