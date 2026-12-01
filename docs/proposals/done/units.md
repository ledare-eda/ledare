<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: quantities and their units

Status: built, steps 1 to 3. Step 1 is the library, `ledare/quantity`: the
registry, the grammar, dimensions, conversions and the loader's checks, in Rust
with its Python extension. Step 2 made `expect` take quantities. Step 3 made
every figure that a spec compares or a block is given a quantity, outright: the
loader's checks run wherever parameters and requirements are read or merged, an
aspect and `//ledare/lint:every_proto` hold every `Quantity` field to its
dimension, and the PDK's figures, a report's conditions, every block's
parameters, requirements, benches and specs, `SAR_ADC` and Ledare's fixtures are
quantities. Its last change removed the old forms: `ledare/units.proto` keeps
`Length` and `Ratio` alone, `units.quantity` and `units.length_m` are gone, and
`expect`, `every`, `each`, `sigma`, `mean` and the gradient sensitivities refuse
a number, a unit string and a unit message, each naming what to write instead; a
functional check, `expect_true`, records 1 or 0 of no unit, and no table reads a
number with a unit string. Its decisions are in decisions/specs.md, "Quantities
and units", "Expectations" and "Monte Carlo statistics", in
decisions/pdks_and_tools.md, "A PDK's figures are quantities, ...", and, in a
few lines, in decisions.md.

## Why

- **A figure's unit is stated where nothing checks it.** A bench's comment says
  "in seconds", a spec gives `expect` "s", and a requirement's field is read as
  `.seconds`. Since commit d41834859 the OTA's results but its gain are unit
  messages, whose type gives `expect` their unit, but specs state about 180
  units as strings.
- **A message for each quantity can't hold the units that analog specs need.**
  Noise densities (V/Hz^(1/2), V^2/Hz), slopes (V/s, Hz/V, ppm/K) and
  transconductances (A/V) would each need the framework to declare a message, so
  that a measurement's writer would wait on Ledare for each new kind of figure.
- **The units that datasheets state can't be stated.** A gain is in dB, a level
  in dBV or dBm, a converter's linearity in LSB. Today the OTA's gain is a
  number whose name, `dc_gain_db`, and unit string say dB, and the DACs' DNL and
  INL are numbers whose unit string says "LSB".
- **A bench and a spec each state a figure in their own unit.** A bench computes
  a gain as a ratio of voltages, and its requirement states dB. Each should
  state its figure in the unit most common for it, or in any equivalent one that
  is easier for its writer, and the framework converts.
- **The checks are to run in Rust.** The user plans for specs and benches to
  become data, read and checked in Rust, while measurements may stay in Python
  (the user's decisions of 2026-11-16 and 2026-11-18); decisions.md's "Python
  for block code" changes when that is decided. So units are protobuf and data,
  with one library in Rust, rather than a Python package.

## Quantities

Every figure that a spec compares or a block is given is a `Quantity`: a
measured value that `expect` holds to a limit, a requirement's limit, a block's
parameter but an exact length, a PDK's supply. Its value is a double, and the
code that reads it computes in floating point. Exact lengths stay as they are
(What stays out).

```proto
message Quantity {
  double value = 1;
  // An expression of the registry's units: "V", "A/V", "V/Hz^(1/2)", "dBm".
  string unit = 2;
}
```

A requirements file states `min_dc_gain { value: 40 unit: "dB" }` and
`load { value: 1 unit: "pF" }`, a parameters file
`reference_current { value: 5 unit: "uA" }`, and a measured gain reaches
`expect` as `Quantity(value=gain, unit="V/V")`. A number of no dimension, a
fraction, is a quantity too, in the unit `1`, as SI writes it, so that `1/K`
reads as SI's (the user's decision of 2026-11-18). A count that configures a
block, as a converter's bits, stays an integer.

Code reads a quantity's value in a unit that it names, `value_in(load, "F")`,
which converts and refuses another dimension. A quantity's own `value` is in
whatever unit its file states, 1 where the file says `pF`.

A field states the dimension that it holds, as an option:

```proto
Quantity min_dc_gain = 2 [(ledare.dimension) = "V/V"];
```

The loader checks it: a file that states the gain in dBm, or a load in volts, is
refused when it's read, before anything is built from it, as is a quantity
without its value or its unit. A quantity merges whole: a variant's, a sweep's
or a BUILD file's `{"value": 100}` over a file's `{ value: 40 unit: "dB" }` is
refused rather than read as 100 dB, where messages merged field by field
(`ledare/parameters.py`).

Every `Quantity` field of every proto states its dimension, and a test refuses
one that doesn't, so that no quantity's dimension is left unstated by omission
(the user's decision of 2026-11-18). A field whose dimension differs from record
to record says so, `(ledare.dimension) = "any"`, as a report's conditions' block
dimensions do (step 3). A report's measurement keeps its value, its limit and
its margins as doubles, of the one unit that the record states beside them.

## The registry

The units are data: a textproto that the library compiles in, so that block code
reads no file.

- **Base dimensions:** those of SI's that analog figures use (length, mass,
  time, current, temperature); angle, which SI counts as a number but which a
  phase margin needs kept apart from a gain; and a converter's step, as below.
- **Normative units:** SI's unit for each dimension, as `m`, `s`, `A` and `rad`,
  and `V`, `W`, `J`, `C`, `F`, `H`, `ohm`, `S` and `Hz` for the products of base
  dimensions that SI names, so that `V*A` is `W` and `A/V` is `S`. Temperature's
  is `degC` rather than K, which SI admits as well, and mass's `g` rather than
  kg, so that no normative unit has a prefix (the user's decisions of
  2026-11-18). A product with a mass converts by its factor, as `W` is 1000
  `g*m^2/s^3`, which no figure states. A step's is `LSB`.
- **Derived units,** each with its normative unit and its conversion to and from
  it, of one of three kinds:
  - **Scale:** `%` is 0.01 of `1`, `ppm` 1e-6 of it, `deg` π/180 `rad`.
  - **Temperature:** `degC` is an absolute temperature, and `K` is a difference
    of temperatures, the unit of a temperature's margin, spread or tolerance. In
    a compound, a temperature is always a difference, so `ppm/degC` is `ppm/K`.
    An absolute temperature in kelvin isn't stated.
  - **Level:** a logarithm of a ratio to a reference, as below.
- **Prefixes:** SI's, from `q` to `Q`, on the normative units but `1`, `degC`
  and `LSB`, and on `K` (the user's decision of 2026-11-18), so that `kg` is a
  kilogram. A prefix belongs to the symbol after it, and the symbol's exponent
  applies to both, so `um^2` is 1e-12 `m^2`, as reports' printing reads it today
  (`ledare/spec/prefixes.py`). `1`, `degC`, `LSB`, the scales and levels take
  none: there's no `mdB` or `kLSB`.

The symbols are ASCII, as above, with `u` for micro; `C` is the coulomb.

### Levels

A unit's power degree says how a power depends on it. Mass has 1, current ½ and
the other base dimensions 0, and a unit's degree is the sum of its dimensions'
degrees times their exponents: `V` and `A` have ½, `W` and `J` 1, `ohm`, `S`,
`F` and `Hz` 0, `V/Hz^(1/2)` ½, `V^2/Hz` and `A^2` 1. A level of a unit of
degree ½ is 20 log10 of its ratio to the reference, of degree 1 is 10 log10, and
a unit of any other degree has none: a temperature, a time, an impedance (no
dBΩ) or a fraction has no dB.

- **`dBV`, `dBu`, `dBm`, `dBW`:** levels against a stated reference: 20 log10(x
  / 1 V), 20 log10(x / √0.6 V), 10 log10(x / 1 mW), 10 log10(x / 1 W). Those of
  voltages are of RMS values, so a bench that computes one for them computes an
  RMS value.
- **`dB`:** a level of a ratio of a unit to itself, as `V/V` or `W/W`. Such a
  ratio keeps its unit as written rather than cancelling it to `1`, and its
  degree is its unit's, not the sum's 0. A voltage gain of 100 `V/V` is 40 dB, a
  power gain of 100 `W/W` is 20 dB, and 100 `V^2/V^2` is 20 dB, as it is the
  same power ratio as 10 `V/V`. So the measured value's unit says which, and a
  spec writes dB. A field of dimension `V/V` takes `V/V` and `dB`, not `1` or
  `A/A`; one of dimension `1` takes `1`, `%` and `ppm`, and no dB. As a rule of
  thumb, a signal's transfer, as a gain, an attenuation or a rejection ratio, is
  in `V/V`, `A/A` or `W/W`, which datasheets state in dB. A fraction is in `1`,
  as a duty cycle, a relative mismatch, or the double tail's swept
  `common_mode`, a fraction of its supply, though that is a ratio of volts, as
  it places a bias rather than transferring a signal; datasheets state the first
  two in `%`. A level of a fraction isn't stated: no one writes a common mode at
  half the supply as −6 dB of it.
- **Densities:** a level over `Hz` or `Hz^(1/2)` is a level of a density, as
  datasheets write them: `dBm/Hz` is 10 log10(x / 1 mW/Hz), and `dBV/Hz^(1/2)`
  is 20 log10(x / 1 V/Hz^(1/2)).
- **Slopes:** a level over any other unit, as a gain's drift in `dB/K` or its
  slope in `dB/V`, is a difference of levels per unit. It converts only by its
  denominator, and has no linear unit.
- **Magnitudes:** a level holds a magnitude of a positive reference. Zero
  converts to −∞, which compares; a negative value has no level, and converting
  one raises. A bench that means a magnitude, as of an inverting gain, computes
  one.

### A converter's step

`LSB` is a dimension of its own, which converts to no other (the user's decision
of 2026-11-18). A value in `LSB` is held only to a limit in `LSB`, as a
datasheet's ±0.5 LSB is, and its report says LSB. It stands in compounds, as the
current DAC's gradient sensitivity in `LSB*m/V` does, and its power degree is 0,
so it has no dB. A block declares nothing: which step a figure is of, the
current DAC's differential LSB, its endpoint step, for its DNL and INL or its
nominal one, twice its reference current, for its offset
(`blocks/current_dac/current_dac.proto`), stays in its field's comment, as
datasheets say it in a note. Every bench computes its figures in `LSB` today, so
none needs a conversion.

## Expectations

- **The spec's unit is the report's.** `expect(value, label)` takes a quantity,
  and its limit is a quantity in the unit that the spec states. The value is
  converted into the limit's unit, compared there and recorded in it: a spec
  that holds a gain to at least 30 dB reads a failure in dB, though it was
  measured in `V/V` (the user's decision of 2026-11-18). Converting the value
  rather than the limit keeps a requirement's 30 exactly 30. A label's
  measurements are in one unit at every condition.
- **No unit strings.** A value whose dimension differs from its limit's raises,
  as a unit message of another type did. A range's bounds are in one unit, and a
  range in two raises. `within`'s tolerance is in its target's difference unit:
  `dB` for a level, `K` for `degC`, the target's own for a scale.
  `within_relative` is refused on levels and on `degC`.
- **Margins are in the spec's unit, by kind.** Pass and fail don't depend on the
  unit, as every conversion increases with its value, but margins do: for a
  range, the bound nearer in dB isn't always the bound nearer in `V/V`. A margin
  is a difference in the limit's unit: in dB for a level (a dBm figure's too),
  in `K` for `degC`. A relative margin is recorded for every unit whose zero is
  none of the quantity, as `V`, `uA`, `%` and `LSB`, and not for levels or
  `degC`. A measurement that records none says so, `measurement.proto`'s
  `no_relative_margin`, rather than leaving its relative margin unset, which is
  one of 0, proto3's default (decisions/specs.md, "A margin is the signed
  distance from the value to the bound that applies, ..."): no reader infers it
  from a missing field. The worst of a label's measurements, which reports pick
  by relative margin (`ledare/spec/reports.py`, and `reading.py` as it merges
  shards and prints them), is picked by margin where any is marked.
- **Computed limits are made by hand.** A limit that the spec computes is made
  into a quantity where it's computed, `Quantity(value=0.95 * vdd, unit="V")`,
  unchecked, until the data format's expressions combine units. No Python
  arithmetic carries units (the user's decision of 2026-11-16). The crate now
  evaluates such expressions, from a tree that a file's parser builds
  (decisions/specs.md, "The crate evaluates expressions of quantities ..."),
  which the data format will use; until then specs make them by hand.
- **The framework gives the units of what it derives.** A statistic's unit is
  its samples', and a gradient sensitivity's is its values' unit over the
  gradient's, which the library combines as expressions, not as values.
- **A statistic is of samples in one unit:** the normative unit, unless the spec
  names another. The mean of levels isn't the level of their mean, so a mean of
  gains is of `V/V` unless the spec asks for dB. A spread of gains in dB is the
  spread of their levels, a difference in dB, as datasheets state a gain's
  spread; the spread of temperatures in `degC` is in `K`. An `Estimate` keeps
  its unit as it scales by a number, shifts by a quantity of its unit and takes
  an absolute value, as the specs' `3 * sigma(...)` and `abs(mean(...))` do
  (decisions/specs.md, "A statistic of Monte Carlo samples is checked by its
  one-sided 95 % confidence bound, ..."); divided by a quantity, as a target, it
  is a number whose unit the spec states where it computes it, as a computed
  limit's.

## What stays out

- **The prefix that a table prints.** A report records a figure in its spec's
  unit, prefix and all, and tables choose the prefix that suits each figure that
  they print, as they do today (`ledare/spec/prefixes.py`,
  `ledare/spec/datasheet.py`, `ledare/sweep/sweep.py`), on the units that take
  one, so that 0.5 dBm doesn't print as 500 mdBm. Which prefix a reader sees is
  the GUI's to choose, later.
- **Arithmetic on quantities,** as above.
- **`LSB` in amperes or volts, and `dBFS` and `dBc`** (the user's decision of
  2026-11-18). No spec converts a step today, and no block measures a level
  against its full scale or carrier. A figure in `LSB` may later carry its step,
  an optional field of `Quantity`, as its measurement knows it: the endpoint
  step differs from sample to sample, and a parent converter's from condition to
  condition, as the Miller OTA's half an LSB follows its supply. That adds
  conversions, and the degree that `dBFS` and `dBc` need, without changing what
  is written in `LSB`.
- **Exact lengths and the code that reads them** (the user's decision of
  2026-11-18). `ledare.Length`, a whole number of nanometers that parameters
  state in nm or µm, and `ledare.Ratio`, an exact fraction of whole sizes, as a
  dummy switch's width to its switch's, stay as they are, and so do their
  readers, the layout's and Stick's; the PDK's layout rules in integer
  nanometers (`min_width_nm`); and circuits, whose geometry is integer
  nanometers and whose values are SI doubles
  ([decisions.md](../../internal/decisions.md), "Circuits are fully elaborated,
  with geometry in integer nanometers", and `ledare/circuit/circuit.proto`).
  Quantities are for figures computed in floating point, and specs use them
  everywhere and layout code nowhere: the framework now gives a layout's size as
  quantities, and the five requirements' widths that specs compare, which no
  layout code reads, become quantities (step 3).
- **What a measurement is** (the user's decision of 2026-11-18): how it declares
  the figures that it returns and the arguments that it takes before it runs, so
  that a spec can be checked against its benches without simulating. That is a
  project of its own. Its results will be messages whose quantities state their
  dimensions, as every proto's do, arrays of figures among them, as the OTA's
  transfer curve's, which are doubles today. Until then a measurement gives
  quantities, or a result whose figures are quantities, in the unit in which its
  bench computes them; arrays that it computes with stay numbers
  (decisions/specs.md, "A measurement gives its figures as quantities, ...").

## The library

One implementation, in Rust: the registry, the grammar of units, dimensions and
power degrees, conversions, comparisons, and products and quotients of units.
Python reaches it through PyO3, as it reaches the layout's core, so that the
spec runner and the requirements' loader use it now and the data format's loader
later, with no second implementation to keep in step.

It is the package `ledare/quantity`, which depends on no other package of
Ledare's (the user's decision of 2026-11-18):

- `quantity.proto`: `Quantity` and the `dimension` option, in the proto package
  `ledare`, so that files write `ledare.Quantity` and `(ledare.dimension)`;
- `registry.proto` and `registry.txtpb`: the registry's format and its units,
  which the crate compiles in;
- the crate;
- its extension, `ledare.quantity._quantity`, which only `quantity.py` imports,
  giving Python `value_in` and the loader's checks.

It is not `ledare/units`, which in Python would clash with `ledare/units.py`;
that module stays, with `Length`'s readers. Its extension is one of its own, so
that specs don't import the layout's `_core`, and the "Two extensions, as the
Bazel targets are kept apart" of pdks_and_tools.md's "Ledare's Rust reaches
Python through PyO3 extensions, ..." become three (the user's decision of
2026-11-18). The layout's `tech` crate, which reads the PDK's current limits in
step 3, depends on the crate, so `_core` links a copy of it, as the rows'
extension links copies of `_core`'s crates; no Rust value crosses between
`_core` and `_quantity`.

The grammar: the registry's symbols, with or without a prefix, `*`, `/`, `^`
with an integer or a fraction in parentheses (`Hz^(1/2)`), parentheses, and `1`.
A symbol is read whole where the registry has it, and otherwise as one prefix
and a symbol that takes it: `m` is the meter, `mm` the millimeter and `ms` the
millisecond, and `ppm`, `dBm` and `degC` are the registry's own. A product is
written with `*`, so no symbol is read as two. The registry is checked to hold
no symbol that a prefix and another symbol would spell. `degC` alone is an
absolute temperature, and in a compound reads as `K`; a level stands alone or
over a unit, as a density or a slope.

## Steps

1. **The library.** `Quantity`, the dimension option and its `any`, the
   registry, the grammar with its prefixes, the conversions of the three kinds,
   products and quotients of units, `value_in`, and the loader's checks (a
   field's dimension, a quantity's value and unit present, a quantity merged
   whole), in Rust with its Python extension. Nothing uses it yet. Done when its
   tests cover each kind: scales; prefixes, under an exponent (`um^2`) and
   inside a compound (`V/(%/mm)`), and the units that take none; `degC` and `K`,
   alone and in compounds; the degrees of `V`, `A`, `W`, `J` and `ohm`; `V/V`
   and `W/W`; densities and slopes; zero and negative levels; `LSB`, alone and
   in compounds; and the refusals, as a value in `LSB` held to a limit in
   amperes.

2. **`expect` takes quantities,** beside today's numbers and unit messages,
   which step 3 removes: the value converted into the limit's unit, margins and
   relative margins by kind, the worst picked by margin where there's no
   relative margin, `within`'s tolerance, one unit per label, and statistics in
   one unit. Done when `spec_test.py` covers each and every report is unchanged,
   as no spec uses them yet. It replaces the entry of decisions/specs.md that
   Commit d41834859 added, "A measurement returns its figures as unit messages
   ...", and edits its section Monte Carlo statistics.

3. **Every figure that a spec compares becomes a quantity, outright,** with no
   shorthand for the old messages kept (the user's decision of 2026-11-18):

   - the 135 fields of unit messages but `Length` in 24 protos, the PDK's among
     them; the five requirements' widths that specs compare (`units.length_m`);
     and the doubles whose names give their unit, the requirements'
     (`min_dc_gain_db`, `min_gain_db`, the DACs' `*_lsb`) and the PDK's
     (`density_ff_per_um2` in `fF/um^2`, `unidirectional_ma`,
     `coefficient_percent_um` in `%*um`);
   - the 62 textprotos and the Starlark files that state them
     (`blocks/cdac/requirements/sar_adc.bzl`, the buffer's and the power
     switch's BUILD files, and fixtures' in `ledare`), each figure in the unit
     that it's stated in today, `amperes: 5e-05` as
     `{ value: 5e-05 unit: "A" }`, so that reports keep their figures; a block
     may restate its own in other units later;
   - their readers, about 440 in Python and 4 in Rust, each through `value_in`
     in the unit that it reads today;
   - a report's conditions (the user's decision of 2026-11-18):
     `measurement.proto`'s `Condition` records its temperature, its supply and
     the block's own dimensions as quantities, the last in a field of dimension
     `any`, `conditions.Condition`'s `proto` making quantities of its
     temperature and supply, so that a report prints `iin=2e-05 A` where it
     prints `iin=2e-05` today (`describe_condition` in `ledare/spec/reading.py`,
     and `conditions.Condition`'s `describe`). `sweep` takes quantities, a
     fraction such as the double tail's `common_mode` and an index such as the
     current DAC's `output_case` in `1`, and `condition[name]` gives them, which
     its readers in five specs take through `value_in`. `conditions.Condition`'s
     `vdd` and `temperature_c` stay numbers in volts and °C, as benches give
     them to circuits;
   - the values that specs hold to limits: the OTA's unit messages since commit
     d41834859 become quantities, its transfer curve's arrays staying doubles
     (What stays out), and its gain, a number of dB, one in `V/V`, held to its
     requirement in dB; measurements now give their figures as quantities, as
     the DACs' DNL and INL in `LSB`, which their specs pass straight to `expect`
     (What stays out); the framework's gradient sensitivities are over `%/mm`;
   - `units.proto`'s messages of one quantity but `Length` go, and so do
     `expect`'s numbers with unit strings and its unit messages; `units.proto`
     keeps `Length` and `Ratio`.

   Done when `bazel test //...` passes, a test finds no `Quantity` field of the
   repository's protos without its dimension, and every report keeps its
   figures, but for conversions' last digits, the relative margins that levels
   and `degC` no longer record, and the units that its conditions now state. It
   edits the entries of decisions/specs.md that write a figure as a unit
   message, as Requirements' `max_area { square_meters ... }`, and
   writing_a_block.md's requirements.

## Rejected

- **A message for each quantity** (`units.proto`, commit d41834859). Each
  compound unit would need one, which the framework declares. A oneof of units
  in each message, with conversions as field options, would add dB and dBV, but
  no compound unit.
- **The old messages kept as shorthand for a quantity.** A compatibility layer,
  which would stay (the user's decision of 2026-11-18); porting outright is
  mechanical.
- **An existing library.** pint is Python's: the Rust loader would need a second
  implementation, and the format's meaning would be pint's. uom checks
  dimensions in Rust's types, at compile time, where a unit that a data file
  states is known only once it's read. UCUM's grammar has integer exponents, so
  no Hz^(1/2).
- **dB of amplitudes and dB of powers as two units of a number.** The writer of
  a limit would choose, and a voltage gain of 100 `V/V` would pass a limit of 20
  dB of power. The measured value's unit, `V/V`, says which.
- **No dB at all,** gains linear and each spec computing its 20 log10: dBm, LSB
  and their like would stay unstated.
- **Every value converted to its normative unit when it's read.** Readers would
  be simpler, but the unit that the spec states, which its report uses, would be
  lost.
- **A step that a block declares,** as `LSB` = 2 × its reference current. A
  measured step isn't the block's to declare, and the current DAC's two steps
  would need two names, where datasheets write LSB for both.
- **A unit of its own for temperature differences,** as pint's `delta_degC`.
  Specs state slopes per kelvin, and no figure here is an absolute temperature
  in kelvin, so `K` is the difference.
