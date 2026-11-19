"""The lowering's first request of every block's and variant's layout that
lowers, for the tests of its messages (graph_messages_test.py,
statements_messages_test.py, lowering_messages_test.py): each layout drawn
from its parameters library's parameters on each PDK that it has, as the
layout action draws it, and stopped where it first asks the lowering's first
request (`lowered.first`), before any solve (`first_request`)."""

from __future__ import annotations

import importlib
from dataclasses import dataclass
from typing import Any
from unittest import mock

from google.protobuf.message import Message

from ledare.layout.layout import LayoutGenerator
from ledare.layout.routing import lowered
from ledare.layout.routing.lowering.request import Request
from ledare.pdk import pdk as pdk_lib

BOTH = ("gf180mcuD", "sky130A")


@dataclass(frozen=True)
class Target:
    """A block's or a variant's layout: its layout generator
    (module:attribute, of blocks), its parameters library (module, of
    blocks) and its PDKs."""

    generator: str
    parameters: str
    pdks: tuple[str, ...] = BOTH


_MIRROR = "current_mirror.current_mirror_layout:current_mirror_layout"
_DIVIDER = "voltage_divider.voltage_divider_layout:voltage_divider_layout"

# Every block's and variant's layout of Python's that lowers a graph of its
# own, 49 on their PDKs: the 51 layouts that profile the lowering, as the
# solve-hash runs counted them, but the mirror bank's two, which its stick
# diagram draws in the build's actions (proposals/stick_blocks.md, step 4). The buffer's,
# the DAC comparator's, the CDAC's and the RC lowpass's own cells lower
# none.
LAYOUTS = (
    Target("buck_stage.buck_stage_layout:buck_stage_layout", "buck_stage.buck_stage"),
    Target(
        "current_dac.current_dac_layout:current_dac_layout",
        "current_dac.current_dac",
    ),
    *(
        Target(_MIRROR, f"current_mirror.{name}")
        for name in (
            "current_mirror",
            "current_mirror_length0p9",
            "current_mirror_length1p1",
            "current_mirror_ratio1",
            "current_mirror_width3p6",
            "current_mirror_width4p4",
        )
    ),
    *(
        Target("double_tail.double_tail_layout:double_tail_layout", f"double_tail.{n}")
        for n in ("double_tail", "double_tail_authored")
    ),
    Target(
        "folded_cascode.folded_cascode_layout:folded_cascode_layout",
        "folded_cascode.folded_cascode",
        ("gf180mcuD",),
    ),
    Target("inverter.inverter_layout:inverter_layout", "inverter.inverter"),
    Target("inverter.inverter_layout:inverter_layout", "buffer.inverter_x3"),
    Target("miller_ota.miller_ota_layout:miller_ota_layout", "miller_ota.miller_ota"),
    Target("ota.ota_layout:ota_layout", "ota.ota"),
    Target("ota.ota_layout:ota_layout", "ota.ota_fast"),
    Target("ota.ota_low_offset_layout:ota_low_offset_layout", "ota.ota_low_offset"),
    Target(
        "power_switch.power_switch_layout:power_switch_layout",
        "power_switch.power_switch",
    ),
    Target("preamp.preamp_layout:preamp_layout", "preamp.preamp", ("gf180mcuD",)),
    Target(
        "resistor_preamp.resistor_preamp_layout:resistor_preamp_layout",
        "resistor_preamp.resistor_preamp",
        ("sky130A",),
    ),
    *(
        Target("strongarm.strongarm_layout:strongarm_layout", f"strongarm.{n}")
        for n in ("strongarm", "strongarm_four_tracks")
    ),
    *(
        Target(_DIVIDER, f"voltage_divider.{name}")
        for name in (
            "voltage_divider",
            "voltage_divider_units2_2",
            "voltage_divider_authored",
            "voltage_divider_units2_2_authored",
        )
    ),
)


class _Stop(Exception):
    """Stops a layout where it first asks the lowering's first request."""


def draw(target: Target, pdk_name: str) -> None:
    """Draw ``target``'s layout on ``pdk_name`` from its parameters
    library's parameters, as the layout action draws it."""
    module, _, attribute = f"blocks.{target.generator}".partition(":")
    found = getattr(importlib.import_module(module), attribute)
    assert isinstance(found, LayoutGenerator)
    generator: LayoutGenerator[Message] = found
    params = importlib.import_module(
        f"blocks.{target.parameters}_parameters"
    ).parameters(pdk_name)
    generator.draw(params, pdk_lib.load(pdk_name))


def first_request(target: Target, pdk_name: str) -> Request:
    """The first request of the lowering that ``target``'s layout asks on
    ``pdk_name``, stopped there."""
    requests: list[Request] = []

    def first(request: Request, run: Any = None) -> Any:
        requests.append(request)
        raise _Stop

    with mock.patch.object(lowered, "first", first):
        try:
            draw(target, pdk_name)
        except _Stop:
            pass
    (request,) = requests
    return request
