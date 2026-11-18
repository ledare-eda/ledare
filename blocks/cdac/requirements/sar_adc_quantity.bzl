"""A value of `SAR_ADC` (sar_adc.bzl) in the form of a unit message's dict,
`{"seconds": 5e-9}`, as a quantity's dict, `{"unit": "s", "value": 5e-9}`,
for a requirements field that is a `ledare.Quantity`.

`SAR_ADC` keeps its unit messages' dicts while some of the blocks that load
it are ported to quantities and some aren't (docs/proposals/units.md,
step 3). Each ported block's BUILD file converts what it takes, here, and
when `SAR_ADC` states quantities, this file goes and they take its values
as they are. It holds data and simple composition, as a .bzl file of
blocks' values does (decisions/blocks.md, "A .bzl file of blocks' values
holds data and simple composition, never sizing logic").
"""

load("//blocks:users.bzl", "USERS")

# Who may load it: the packages of //blocks:users, as sar_adc.bzl.
visibility(USERS)

# Each unit message's field, as `SAR_ADC` writes it, and the unit that it
# is in.
_UNITS = {
    "amperes": "A",
    "degrees": "deg",
    "farads": "F",
    "seconds": "s",
    "um": "um",
    "volts": "V",
}

def sar_adc_quantity(value):
    """A unit message's dict of SAR_ADC's as a quantity's dict.

    `value` has one field, whose unit the quantity takes:
    `{"um": 57.58}` is `{"unit": "um", "value": 57.58}`.

    Args:
      value: a dict of `SAR_ADC`'s, as `SAR_ADC[process]["stage_load"]`.

    Returns:
      The dict of the quantity, in the unit that `value` is stated in.
    """
    if len(value) != 1:
        fail("a unit message's dict has one field: %r" % value)
    field, number = value.items()[0]
    if field not in _UNITS:
        fail("no unit for %r in %r" % (field, value))
    return {"unit": _UNITS[field], "value": number}
