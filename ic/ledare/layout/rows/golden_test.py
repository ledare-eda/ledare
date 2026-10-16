"""Golden hashes of what the rows engine draws (see ic/ledare/layout/golden.py),
on every PDK of the tests: the pictures of `testing` with their transistors,
with their ports and without; the pictures that can't be laid out, by their
errors; and random pictures from fixed seeds, those that can't be laid out
by their errors too. golden.textproto has an entry per picture and PDK,
e.g. "sky130A quad", "sky130A quad without ports", "sky130A unknown_device",
"sky130A random 17" and "sky130A tall 4".

The random pictures are `testing.random_picture`'s: the first 100 of a PDK
are those that routing_test checks, from the same seed, and "tall" ones
have up to 6 rows of transistors between two tap rows, so that more of them
are routed turned another way than the cheapest, or not at all. The
pictures that the stages' tests draw inline aren't pinned, nor are the
layouts of the layout package's tests (rows_check_test, layout_test,
hierarchy_test, check_test and the passives' tests in ic/ledare/layout):
see "The rows engine's golden test" in ic/ledare/docs/decisions.md.

    golden_test --golden=<rlocation> --source=<path> --target=<label>
                [--update] [--dump=<dir>]
"""

from __future__ import annotations

import random
from collections.abc import Iterator, Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import golden, rows
from ic.ledare.layout.rows import RowsError, testing
from ic.ledare.layout.tech import Tech

# Random pictures per PDK: of two to four rows, and tall ones.
RANDOM = 300
TALL = 100


def _entry(
    name: str,
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> golden.Entry:
    try:
        plan = rows.generate(tech, picture, devices, ports)
        drawn = rows.draw(tech, plan, devices, ports)
    except RowsError as error:
        return golden.failed(name, error)
    drawing = golden.shapes_drawing(
        drawn.shapes, drawn.pins, drawn.fingers, drawn.bbox, drawn.description
    )
    return golden.drawn(name, drawing)


def entries() -> Iterator[golden.Entry]:
    for pdk in testing.PDKS:
        tech = testing.tech(pdk)
        for name, (picture, devices, ports) in testing.pictures(tech.pdk).items():
            yield _entry(f"{pdk} {name}", tech, picture, devices, ports)
            yield _entry(f"{pdk} {name} without ports", tech, picture, devices, [])
        for name, (picture, devices, ports) in testing.faulty(tech.pdk).items():
            yield _entry(f"{pdk} {name}", tech, picture, devices, ports)
        for family, count, seed, most, tap_above in (
            ("random", RANDOM, pdk, 4, False),
            ("tall", TALL, f"{pdk} tall", 6, True),
        ):
            rng = random.Random(seed)
            for k in range(count):
                picture, transistors, ports = testing.random_picture(
                    rng, most, tap_above
                )
                devices = testing.nmos(tech.pdk, *transistors)
                yield _entry(f"{pdk} {family} {k}", tech, picture, devices, ports)


if __name__ == "__main__":
    golden.main(entries())
