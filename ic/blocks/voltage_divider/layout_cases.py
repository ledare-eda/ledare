"""Parameter cases for physical coverage, beyond the qualified nominal sizes."""

from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParams

# name, top units, bottom units, unit length in nm.
CASES = (
    ("base", 2, 1, 5000),
    ("units1_1", 1, 1, 5000),
    ("units1_2", 1, 2, 5000),
    ("units2_2", 2, 2, 5000),
    ("units3_1", 3, 1, 5000),
    ("units4_3", 4, 3, 5000),
    ("length2", 2, 1, 2000),
    ("length20", 2, 1, 20000),
)


def params(top: int, bottom: int, length: int) -> VoltageDividerParams:
    p = VoltageDividerParams(top_units=top, bottom_units=bottom)
    p.unit_length.nm = length
    return p
