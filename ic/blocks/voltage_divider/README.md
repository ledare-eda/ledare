# Voltage divider

A resistive divider from chains of identical poly unit resistors, so that the
ratio does not depend on the sheet resistance. An example of a generator
written as code: the chains follow from the parameters.

* `voltage_divider.py`: the generator. The unit resistors are a matched
  group at the moderate level, as resistors that set a ratio are (see
  "Symmetry and matching" in `ic/ledare/docs/concepts.md`).
* `voltage_divider_bench.py`: measures the ratio and the total resistance.
* `voltage_divider_layout.py`: the layout: the matched unit resistors in one
  row, in the order of the chain, every other one turned over so that each
  meets the next at the end they share, with the output's column over the
  gap where the two legs meet and the input's and ground's on either side of
  the row. Post-layout, the ratio is 0.05 % higher than in the schematic on
  both PDKs, and the total resistance 0.3 % (SKY130) and 0.15 % (GF180MCU)
  higher, from the wiring between the pins and the resistors' heads (the
  heads themselves are in the models' end resistance).
* `voltage_divider_spec.py`: the ratio is within 0.1 % over corners and
  temperatures; the total resistance is within 10 % of the estimate from the
  PDK's sheet and end resistance. The divider draws its input's voltage
  over its resistance from what drives `vin`, the supply in the bench. No
  use gives it a budget, so over corners and temperatures it may draw at
  most a quarter more than it drew when the limit was set: 99.6 µA on
  SKY130 (at -40 °C, where its 18.1 kΩ is lowest) and 224 µA on GF180MCU
  (at 125 °C, 14.7 kΩ), before layout and within 0.4 µA after. Its area
  may be at most a quarter more than the cell's, 5.32 × 10.29 µm on SKY130
  and 6.84 × 7.84 µm on GF180MCU. As the divider of a reference, such as
  the one that `ota_low_offset` buffers, it would draw several times the
  buffer's 30 µA: such a divider needs longer units.

## Matching

The unit resistors R0 to R2 are a matched group at the moderate level
(`voltage_divider.py`), as resistors that set a ratio are: the spec
holds the ratio within 0.1 %. The matching test
(`:voltage_divider_<pdk>_matching`) lists the group as not checked, as
its rules are for transistors so far (see "Checks" in
[layout.md](../../ledare/docs/layout.md#checks)), and the symmetry test
reports it as not compared, as its parasitic rules are for MOSFETs. By
moderate's techniques, the layout draws units of one size, side by side
in one row, but in the chain's order: the top leg's two units at the
row's left and the bottom leg's one at its right, so a gradient along
the row moves the ratio, which the bottom leg's unit between the top
leg's two would cancel; and nothing beside the row's end units. The
simulations have no gradients, so the spec can't show it.