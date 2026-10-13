# Voltage divider

A resistive divider from chains of identical poly unit resistors, so that the
ratio does not depend on the sheet resistance. An example of a generator
written as code: the chains follow from the parameters.

* `voltage_divider.py`: the generator.
* `voltage_divider_bench.py`: measures the ratio and the total resistance.
* `voltage_divider_spec.py`: the ratio is within 0.1 % over corners and
  temperatures; the total resistance is within 10 % of the estimate from the
  PDK's sheet and end resistance.
