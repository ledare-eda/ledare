# Buffer

Two inverters in a chain, the second three times as wide as the first, to
drive larger loads than an inverter. The simplest block built from other
blocks: both inverters are instances of [the inverter block](../inverter),
sized by the buffer's parameters.

* `buffer.proto`: the parameters are the two inverters' own parameters
  (`InverterParams`), so one parameter file sizes the whole buffer.
* `buffer.py`: the schematic, a drawing that places the two inverters with
  pin lists, `X1([a] y [vdd] [vss])`: the bracketed pins are on the nets of
  their names.
* `buffer_layout.py`: the layout places the inverters' layouts
  (`Layout.instance`), made from the sizes in the buffer's parameters, side
  by side, and joins their pins by net with wires across them
  (`Layout.connect`). Its GDS has three cells: the buffer, with the two
  inverters' cells as references. LVS compares each inverter's cell with
  its subcircuit and then the buffer with them as black boxes.
* `buffer_bench.py`: measures the DC transfer curve and the rising and
  falling delays driving a capacitive load.
* `buffer_spec.py`: output levels, switching threshold and gain over corners,
  temperatures and supply; delays driving 100 fF over corners.

| Worst over corners, driving 100 fF | sky130A schematic | sky130A post-layout | gf180mcuD schematic | gf180mcuD post-layout |
|---|---|---|---|---|
| Rising delay | 190 ps | 284 ps (limit 400) | 253 ps | 289 ps (limit 500) |
| Falling delay | 182 ps | 246 ps (limit 400) | 266 ps | 297 ps (limit 500) |
