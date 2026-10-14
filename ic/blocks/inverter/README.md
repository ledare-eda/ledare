# Inverter

A CMOS inverter: the smallest useful block, and the reference block for checking
that Ledare works on every PDK.

* `inverter.py`: the schematic.
* `inverter_bench.py`: measures the DC transfer curve and the propagation delay.
* `inverter_layout.py`: the layout, the PMOS above the NMOS; the first block
  with a layout, checked by DRC and LVS on both PDKs. Post-layout, the delay
  driving 10 fF at the slow corner is 40 % (SKY130) and 22 % (GF180MCU)
  longer than in the schematic, which has the transistors' junction
  capacitance but no wiring; the wiring's resistance accounts for 21 and 1
  points of that.
* `inverter_spec.py`: output levels, switching threshold and gain over corners,
  temperatures and supply; delay driving 10 fF over corners.
