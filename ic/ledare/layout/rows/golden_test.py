"""Golden hashes of what the rows engine draws (see ic/ledare/layout/golden.py),
on every PDK of the tests: the pictures of `testing` with their transistors,
with their ports and without; the pictures that can't be laid out, by their
errors; the quad of `testing` with its pairs crossing elsewhere than above
the rows, as `crossing` items place them; some of the pictures with one
or two dummies at each end of every row, which a picture can't state,
with the dummies that the rows report (`DrawnRows.dummies`, which LVS,
the names check and the fingers take); and random pictures from fixed
seeds, those that can't be laid out by their errors too. golden.textproto
has an entry per picture and PDK, e.g.
"sky130A quad", "sky130A quad without ports", "sky130A unknown_device",
"sky130A quad, i1 crossing in channel 3", "sky130A quad, 2 dummies at
each end", "sky130A random 17" and "sky130A tall 4".

The quad's places are the inputs' in each of its seven channels, from
above the rows (above the outputs, which the generator puts there) to
below the bottom row, and both pairs between the quad's rows, in either
order: a picture can't place a crossing, and every other pinned layout
crosses its pairs above the rows.

The shared pictures also include a latch in one row, back-to-back taps
between an inverter's devices, and an inverter whose NMOS is below its
substrate tap. The unit and layout checks use these same pictures.

The random pictures are `testing.random_pictures`, which fingers_test
checks too, of `testing.random_picture`: the first 100 of a PDK are those
that routing_test checks, from the same seed, and "tall" ones
have up to 6 rows of transistors between two tap rows, so that more of them
are routed turned another way than the cheapest, or not at all. The
pictures that the stages' tests still draw inline aren't pinned, nor are
all the layouts of the layout package's tests (rows_check_test, layout_test,
hierarchy_test, check_test and the passives' tests in ic/ledare/layout):
see "The rows engine's golden test" in ic/ledare/docs/decisions/rows.md.

    golden_test --golden=<rlocation> --source=<path> --target=<label>
                [--update] [--dump=<dir>]
"""

from __future__ import annotations

import dataclasses
from collections.abc import Iterator, Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import golden, rows
from ic.ledare.layout.rows import PartialRow, RowsError, testing
from ic.ledare.layout.rows.plan import Plan, Stack, Transistors, crossing
from ic.ledare.layout.tech import Tech


def _entry(
    name: str,
    tech: Tech,
    picture: str | Sequence[PartialRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> golden.Entry:
    """The entry of `picture`, or of a partial plan's rows, drawn."""
    try:
        if isinstance(picture, str):
            plan = Plan(placement=rows.generate(tech, picture, devices, ports))
        else:
            plan = rows.complete(
                tech, Plan(placement=Stack(rows=tuple(picture))), devices, ports
            )
        drawn = rows.draw(tech, plan, devices, ports)
    except RowsError as error:
        return golden.failed(name, error)
    drawing = golden.shapes_drawing(
        drawn.shapes,
        drawn.pins,
        drawn.fingers,
        drawn.bbox,
        drawn.description,
        drawn.dummies,
    )
    return golden.drawn(name, drawing)


def _placed(picture: str) -> Iterator[tuple[str, list[PartialRow]]]:
    """The quad's rows with its places, by the entry's name: its inputs'
    crossing in each channel, and both pairs between the quad's rows, in
    either order (the higher place's pair crosses above)."""
    quad = list(testing.rows_of(picture))
    for k in range(len(quad) + 1):
        yield f"i1 crossing in channel {k}", [*quad[:k], crossing("i1"), *quad[k:]]
    for upper, lower in (("i1", "o1"), ("o1", "i1")):
        places = [crossing(upper), crossing(lower)]
        yield (
            f"{lower} crossing below {upper} in channel 3",
            [*quad[:3], *places, *quad[3:]],
        )


# The pictures drawn with dummies at each end of every row too: rows that
# end on their bulk and on other nets, mirrored and not.
_DUMMIED = ("inverter", "pair", "mirror", "quad", "mirror_load", "turned")


def entries() -> Iterator[golden.Entry]:
    for pdk in testing.PDKS:
        tech = testing.tech(pdk)
        for name, (picture, devices, ports) in testing.pictures(tech.pdk).items():
            yield _entry(f"{pdk} {name}", tech, picture, devices, ports)
            yield _entry(f"{pdk} {name} without ports", tech, picture, devices, [])
        for name, (picture, devices, ports) in testing.faulty(tech.pdk).items():
            yield _entry(f"{pdk} {name}", tech, picture, devices, ports)
        picture, devices, ports = testing.pictures(tech.pdk)["quad"]
        for name, placed in _placed(picture):
            yield _entry(f"{pdk} quad, {name}", tech, placed, devices, ports)
        quad = list(testing.rows_of(picture))
        for k in range(len(quad) + 1):
            placed = [*quad[:k], crossing("i1", style="two_tracks"), *quad[k:]]
            yield _entry(
                f"{pdk} quad, two-track inputs in channel {k}",
                tech,
                placed,
                devices,
                ports,
            )
        placed = [
            crossing("o1", style="two_tracks", pins="both"),
            *quad[:3],
            crossing("i1", style="two_tracks"),
            *quad[3:],
        ]
        yield _entry(
            f"{pdk} quad, two-track inputs and outputs with both output pins",
            tech,
            placed,
            devices,
            ports,
        )
        for name in _DUMMIED:
            picture, devices, ports = testing.pictures(tech.pdk)[name]
            for count in (1, 2):
                dummied = [
                    dataclasses.replace(r, dummies=count)
                    if isinstance(r, Transistors)
                    else r
                    for r in testing.rows_of(picture)
                ]
                yield _entry(
                    f"{pdk} {name}, {count} {'dummy' if count == 1 else 'dummies'} at "
                    "each end",
                    tech,
                    dummied,
                    devices,
                    ports,
                )
        for name, picture, devices, ports in testing.random_pictures(tech):
            yield _entry(f"{pdk} {name}", tech, picture, devices, ports)


if __name__ == "__main__":
    golden.main(entries())
