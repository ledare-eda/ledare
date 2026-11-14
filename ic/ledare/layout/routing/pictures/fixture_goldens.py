"""The picture fixtures' finished drawings, through the shared golden format.

Keep each case's native placement, picture, overlays, symmetry and techniques:
these are the same constructions that the families' DRC/LVS tests draw. Frames
also pin the two explicitly spaced placements that frames_check_test checks.
"""

from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass
from functools import partial

from ic.ledare.layout import golden
from ic.ledare.layout.layout import Gap, Layout, NativeRows
from ic.ledare.layout.routing.pictures import (
    Picture,
    Stated,
    Symmetry,
    capacitor_cases,
    crossing_cases,
    draw,
    dummy_cases,
    dummy_switch_cases,
    expand,
    frame_cases,
    landing_cases,
    resistor_cases,
    width_cases,
)
from ic.ledare.layout.taps.tap_distance_testing import fixture_pdk
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Block

FAMILIES = (
    "capacitors",
    "crossings",
    "dummies",
    "dummy_switches",
    "frames",
    "landings",
    "resistors",
    "widths",
)
PDKS = ("gf180mcuD", "sky130A")


@dataclass(frozen=True)
class Fixture:
    """One named construction, ready to draw on either supported PDK."""

    name: str
    block: Callable[[pdks.Pdk], Block]
    place: Callable[[Layout], NativeRows]
    routing: Callable[[str], Picture]
    symmetry: Sequence[Symmetry] = ()
    techniques: Callable[[Tech], Sequence[Stated]] | None = None
    at_fixture_tap_distance: bool = False

    def entry(self, pdk_name: str) -> golden.Entry:
        layout = self.drawn(pdk_name)
        return golden.drawn(
            f"{pdk_name} {self.name}",
            golden.cell_drawing(
                layout.cell, layout.drawn, layout.describe(), layout.completed
            ),
        )

    def drawn(self, pdk_name: str) -> Layout:
        """The construction drawn on ``pdk_name`` and finished."""
        pdk = (
            fixture_pdk(pdk_name)
            if self.at_fixture_tap_distance
            else pdks.load(pdk_name)
        )
        layout = Layout(self.block(pdk), pdk)
        native = self.place(layout)
        expansion = expand(
            self.routing(pdk_name),
            native,
            name=self.name.split()[0],
            symmetry=self.symmetry,
            techniques=() if self.techniques is None else self.techniques(layout.tech),
        )
        draw(layout, expansion, native)
        # These fixtures have passing DRC/LVS tests: losing a finished
        # drawing must fail, rather than adding an error to their baseline.
        layout.finish()
        return layout


def _any_pdk(routing: Callable[[], Picture], pdk: str) -> Picture:
    """Adapt a picture shared by the PDKs without changing its construction."""
    return routing()


def _pinned(
    place: Callable[[Layout, Sequence[Gap]], NativeRows], layout: Layout
) -> NativeRows:
    """The checked frame placement at its two explicitly pinned gaps."""
    return place(layout, frame_cases.PINNED)


def fixtures(family: str) -> Iterator[Fixture]:
    """Every case in a family, in stable source order, including frame gaps."""
    if family == "capacitors":
        for name, case in capacitor_cases.CASES.items():
            yield Fixture(name, case.block, case.place, case.routing)
    elif family == "crossings":
        for name, case in crossing_cases.CASES.items():
            yield Fixture(
                name,
                case.block,
                case.place,
                case.routing,
                case.symmetry,
                at_fixture_tap_distance=name
                in {"latch_below_resets", "quad", "two_quads"},
            )
    elif family == "dummies":
        for name, case in dummy_cases.CASES.items():
            yield Fixture(name, case.block, case.place, partial(_any_pdk, case.routing))
    elif family == "dummy_switches":
        for name, case in dummy_switch_cases.CASES.items():
            yield Fixture(name, case.block, case.place, partial(_any_pdk, case.routing))
    elif family == "frames":
        for name, case in frame_cases.CASES.items():
            gaps = "at_least_2500_1000" if name == "bottom" else "auto"
            yield Fixture(
                f"{name} gaps={gaps}",
                case.block,
                case.place,
                case.routing,
                case.symmetry,
            )
        for name in ("top", "bottom"):
            case = frame_cases.CASES[name]
            yield Fixture(
                f"{name} gaps=2000_2500",
                case.block,
                partial(_pinned, frame_cases.PLACES[name]),
                case.routing,
                case.symmetry,
            )
        mirrored = frame_cases.MIRRORED
        yield Fixture(
            "mirrored gaps=auto",
            mirrored.block,
            mirrored.place,
            mirrored.routing,
            mirrored.symmetry,
        )
    elif family == "landings":
        for name, case in landing_cases.CASES.items():
            yield Fixture(
                name,
                case.block,
                case.place,
                partial(_any_pdk, case.routing),
                case.symmetry,
            )
    elif family == "resistors":
        for name, case in resistor_cases.CASES.items():
            yield Fixture(
                name,
                case.block,
                case.place,
                partial(_any_pdk, case.routing),
                case.symmetry,
            )
    elif family == "widths":
        for name, case in width_cases.CASES.items():
            yield Fixture(
                name,
                partial(width_cases.switch, fingers=case.fingers),
                case.place,
                partial(_any_pdk, case.routing),
                techniques=case.techniques,
                at_fixture_tap_distance=True,
            )
    else:
        raise ValueError(f"unknown picture fixture family: {family}")


def entries(
    family: str, *, shard: golden.Shard = golden.Shard()
) -> Iterator[golden.Entry]:
    """Select the shard before drawing, retaining the unsharded entry order."""
    pending = [
        partial(fixture.entry, pdk) for pdk in PDKS for fixture in fixtures(family)
    ]
    for entry in shard.select(pending):
        yield entry()
