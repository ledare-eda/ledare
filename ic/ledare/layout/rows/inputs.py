"""The rows' placement's inputs beside the declarations: what a layout's
schematic and statements give the placement, and the check of the rows'
pairs against the schematic's symmetry.

`place` builds the placement's request (`native.request`) from the
declarations, the schematic's module, the layout's statements and the
rules, and places the rows through it (`native.placed`): the devices whose
cuts the rows enclose as matched (`matched`), the matched groups that ask
for one current direction (`current`), the nets that keep single cuts
(`single`), and the rows' figures kept at the PDK's least (`least_rows`,
which `with_least_rows` puts in the rules).

`check_pairs` compares the rows' mirror images, which the rows' crate
gives (rows/mirroring.rs's `images`, `Resistors.images`), with the schematic's
symmetric and mirrored pairs (`circuit.symmetry`). That symmetry is the
circuit's, which its validation, its canonical form and sign-off read
too, so the check is Python's, beside it.

It relies on the statements' types (ic/ledare/layout/statements.py) and
the circuit's intents and symmetry, and on nothing of `Layout`, which
passes in what these read.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence

from ic.ledare.circuit import circuit_pb2, symmetry
from ic.ledare.circuit import intents as circuit_intents
from ic.ledare.layout.rows import native
from ic.ledare.layout.rows.declarations import (
    CellRow,
    RowsError,
    Transistors,
    crate,
    located,
)
from ic.ledare.layout.rows.native import (
    Align,
    Capacitors,
    Frame,
    Gap,
    Native,
    NativeRows,
    PassiveRow,
    Resistors,
)
from ic.ledare.layout.statements import (
    LeastSpaces,
    NoMatchedEnclosures,
    Stated,
    mosfets,
    single_nets,
)
from ic.ledare.layout.tech import Tech


def least_rows(statements: Sequence[Stated]) -> set[str]:
    """The rows' figures that `statements` keep at the PDK's least
    (`least_spaces` of "poly" or "diff"), the block's own."""
    return {
        layer
        for s in statements
        if isinstance(s, LeastSpaces) and {"poly", "diff"} & set(s.layers)
        for layer in s.layers
    }


def with_least_rows(tech: Tech, statements: Sequence[Stated]) -> Tech:
    """`tech` with the rows' figures that `statements` keep at the least
    too (`least_rows`), `tech` itself where it keeps them already."""
    rows = least_rows(statements)
    if rows <= tech.least_rows:
        return tech
    return tech.with_least_rows(tech.least_rows | rows)


def declined_cuts(
    module: circuit_pb2.Module, stated: Sequence[Stated]
) -> frozenset[str]:
    """The matched devices of `module` whose cuts `stated` keeps at their
    layers' own least enclosures (`no_matched_enclosures`): each that a
    statement names, or every matched device where one names none."""
    statements = [s for s in stated if isinstance(s, NoMatchedEnclosures)]
    if any(not s.devices for s in statements):
        return circuit_intents.matched_members(module)
    return frozenset(d for s in statements for d in s.devices)


def matched(module: circuit_pb2.Module, stated: Sequence[Stated]) -> frozenset[str]:
    """The devices of `module`, by name, whose cuts the rows and the
    resistors enclose as the PDK asks for a matched device's: those in any
    of its matched groups and those that carry a net that it states
    resistance-critical (`intents.enclosed_as_matched`), but those that
    `stated` keeps at their layers' own least enclosures
    (`declined_cuts`)."""
    return circuit_intents.enclosed_as_matched(module) - declined_cuts(module, stated)


def current(module: circuit_pb2.Module) -> tuple[frozenset[str], ...]:
    """The matched groups of `module` that ask for the same current
    direction, by their members, whose rows the planning turns for it
    where turning them can (rows/planning.rs's `plan`)."""
    return circuit_intents.asking(module, circuit_pb2.MatchGroup.CURRENT_DIRECTION)


def single(stated: Sequence[Stated]) -> frozenset[str]:
    """The nets whose connections keep single cuts, as `stated` states
    them whole (`single_cuts` without `at`): the rows' heads make no room
    for a second cut on them."""
    return single_nets(stated)


def place(
    tech: Tech,
    module: circuit_pb2.Module,
    stated: Sequence[Stated],
    *,
    rows: Sequence[Native] | None = None,
    frames: Sequence[Frame] | None = None,
    gaps: Sequence[Gap] = (),
    align: Align | None = None,
    rail_widths: Mapping[str, int] | None = None,
    at: Sequence[Sequence[int]] | None = None,
    apart: Sequence[int] | None = None,
) -> NativeRows:
    """The rows that `place_rows` places, ``rows`` with ``gaps`` between
    them, or else ``frames`` side by side as `place_frames` places them,
    with ``gaps`` between them and aligned as ``align`` says, on ``tech``'s
    rules, of ``module``'s devices, with the layout's statements
    ``stated`` (`matched`, `current`, `single`), through the placement's
    request (`native.request`); placed again at the gaps that a lowering
    found where ``at`` and ``apart`` give them."""
    found = native.request(
        tech,
        module,
        rows=rows,
        frames=frames,
        gaps=gaps,
        align=align,
        rail_widths=rail_widths,
        matched=matched(module, stated),
        current=current(module),
        single=single(stated),
        at=at,
        apart=apart,
    )
    return native.placed(
        found,
        rows=rows,
        frames=frames,
        mosfets=mosfets(module),
        rail_widths=rail_widths,
    )


def check_pairs(
    package: circuit_pb2.Package,
    module: circuit_pb2.Module,
    rows: Sequence[CellRow],
    passive: Sequence[PassiveRow] = (),
) -> None:
    """Checks that rows with an axis mirror each of the symmetric and
    mirrored pairs of `module`, a schematic's module in `package`, that
    they draw, and put on the axis no device that is in one; and that the
    schematic declares each pair of transistors and of resistors that they
    mirror, so that their parasitics are checked as far as the circuit
    allows. Pairs that are a symmetry of the circuit, with the pairs of
    other parts that it needs, must be symmetric pairs; others, such as a
    current mirror's, whose diode is on one side, and which the layout
    mirrors only to match them, mirrored pairs. `rows` are native
    placement's rows of transistors and taps, each with the line that
    declared it as its source, which a problem of a row starts with, then
    its declaration; `passive`, its passive rows, whose problems start
    with the row: a capacitor row's capacitor is in a row without an axis.
    Where no row has an axis, rows of transistors aren't checked, as a
    common centroid row is symmetric another way; but a device that the
    schematic pairs, in a passive row without an axis, is refused whatever
    the other rows, as a passive row names each device once and so one
    without an axis mirrors no pair. Raises a RowsError."""
    cells: tuple[CellRow, ...] = tuple(rows)
    listed: tuple[CellRow | PassiveRow, ...] = (*cells, *passive)
    # Each device in a mirrored row of `cells`, its image under the axis
    # (itself on the axis) and the number of the first row that mirrors
    # it; halves of different lengths a RowsError, after the row's source
    # (rows/mirroring.rs's `images`).
    pictured: dict[str, tuple[str, int]] = dict(crate.images(cells))
    for k, passive_row in enumerate(passive, start=len(cells)):
        for device, image in passive_row.images().items():
            pictured.setdefault(device, (image, k))
    if not pictured and not passive:
        return
    mirrors = "the rows mirror"

    def at(k: int, text: str) -> str:
        """`text` about row `k`, after where it was declared."""
        stated = listed[k]
        if isinstance(stated, PassiveRow):
            return f"{stated!r}: {text}"
        return located(stated.source, f"{stated!r}: {text}")

    declared = symmetry.pairs(module)
    mirrored_pairs = symmetry.mirrored(module)
    kinds = ((declared, "pairs"), (mirrored_pairs, "mirrors"))
    problems: list[str] = []
    for device, (image, k) in sorted(pictured.items()):
        for pairs, verb in kinds:
            paired = pairs.get(device)
            if paired is None or paired == image:
                continue
            where = "on the axis" if image == device else f"mirrored to {image}"
            problems.append(
                at(
                    k,
                    f"{device} is {where}, but the schematic {verb} it with {paired}",
                )
            )
    # Each device drawn, and the first row it is in: where no row has an
    # axis, the passive rows' only.
    drawn: dict[str, int] = {}
    for k, r in enumerate(listed):
        if isinstance(r, Transistors) and pictured:
            for name in r.left + (r.right or ()):
                drawn.setdefault(name, k)
        elif isinstance(r, PassiveRow):
            for name in r.names:
                drawn.setdefault(name, k)
    for device, k in sorted(drawn.items()):
        for pairs, verb in kinds:
            if device in pairs and device not in pictured:
                why = (
                    "a row of a capacitor has no axis: draw paired capacitors "
                    "with Layout.capacitor"
                    if isinstance(listed[k], Capacitors)
                    else f"{device} is in no row with an axis"
                )
                problems.append(
                    at(
                        k,
                        f"the schematic {verb} {device} with {pairs[device]}, "
                        f"but {why}",
                    )
                )
    if problems:
        raise RowsError("; ".join(problems))
    if not pictured:
        return
    modules = {m.name: m for m in package.modules}
    problems += _turned(
        modules,
        module,
        [r for r in passive if isinstance(r, Resistors)],
        declared,
        mirrored_pairs,
    )
    if problems:
        raise RowsError("; ".join(problems))
    # Each pair that the rows mirror but the schematic doesn't
    # declare symmetric, mirrored or not, is tried in turn: the first
    # symmetry found is to be declared, and the pairs in none mirrored.
    symmetric: tuple[list[tuple[str, str]], list[tuple[str, str]]] | None = None
    unmatched: list[tuple[str, str]] = []
    for pair in sorted(
        (device, image)
        for device, (image, _) in pictured.items()
        if device < image and device not in declared
    ):
        if symmetric is not None and pair in symmetric[0]:
            continue
        found = _undeclared_symmetry(
            modules, module.name, pair, declared, mirrored_pairs, pictured, drawn
        )
        if found is None:
            if pair[0] not in mirrored_pairs:
                unmatched.append(pair)
        elif symmetric is None:
            symmetric = found
    if symmetric is not None:
        mirrored, others = symmetric
        names = ", ".join(f"({a}, {b})" for a, b in mirrored)
        rest = ", ".join(f"({a}, {b})" for a, b in others)
        instead = any(a in mirrored_pairs for a, _ in mirrored + others)
        problems.append(
            f"{mirrors} {names}, which "
            + (f"with {rest} " if others else "")
            + "is a symmetry of the circuit: declare them as symmetric "
            + "pairs in the schematic"
            + (", not as mirrored ones" if instead else "")
            + "; add ParasiticSymmetry() to require equal parasitics"
        )
    if unmatched:
        names = ", ".join(f"({a}, {b})" for a, b in unmatched)
        problems.append(
            f"{mirrors} {names}, which the schematic neither pairs "
            "nor mirrors, and which are no symmetry of the circuit: declare "
            "them as mirrored pairs (`Mirrored(...)` in `intents=`); add "
            "ParasiticSymmetry() to require equal parasitics"
        )
    if problems:
        raise RowsError("; ".join(problems))


def _turned(
    modules: Mapping[str, circuit_pb2.Module],
    module: circuit_pb2.Module,
    passive: Sequence[Resistors],
    declared: Mapping[str, str],
    mirrored_pairs: Mapping[str, str],
) -> list[str]:
    """How mirrored rows of resistors turn a pair that `module`, among
    `modules`, declares symmetric or mirrored other than as mirror images:
    its two resistors' terminals at mirrored places, each at the top or the
    bottom as `flipped` turns it, must be on nets that are each other's
    mirror images where they have one (`symmetry.partial`: every net, for a
    symmetric circuit; with mirrored pairs, those that its pairs map), as a
    resistor's ends are either way round in the circuit's symmetry. None,
    if its pairs aren't a symmetry, which validation reports."""
    try:
        images = symmetry.partial(modules, module.name)
    except symmetry.SymmetryError:
        return []
    resistors = {
        device.name: device.pdk_resistor
        for device in module.netlist.devices
        if device.WhichOneof("kind") == "pdk_resistor"
    }
    problems: list[str] = []
    for turned_row in passive:

        def ends(name: str, row: Resistors = turned_row) -> tuple[str, str]:
            """The nets at the top and the bottom of resistor `name`."""
            r = resistors[name]
            return (r.b, r.a) if name in row.flipped else (r.a, r.b)

        for a, b in sorted(turned_row.images().items()):
            if a > b or b not in (declared.get(a), mirrored_pairs.get(a)):
                continue
            here, there = ends(a), ends(b)
            wrong = [
                (place, net, other)
                for place, net, other in zip(
                    ("top", "bottom"), here, there, strict=True
                )
                if images.get(net, other) != other
            ]
            if not wrong:
                continue
            place, net, other = wrong[0]
            turned = all(
                images.get(net, other) == other
                for net, other in zip(here, there[::-1], strict=True)
            )
            fix = ""
            if turned:
                named = "leave it out of" if b in turned_row.flipped else "name it in"
                fix = f": turn {b} over ({named} flipped), or {a}"
            problems.append(
                f"{turned_row!r}: {a} and {b} are mirror images, but {a}'s {place} is "
                f"on {net} and {b}'s on {other}, which isn't {net}'s mirror "
                f"image, {images[net]}{fix}"
            )
    return problems


def _undeclared_symmetry(
    modules: Mapping[str, circuit_pb2.Module],
    name: str,
    pair: tuple[str, str],
    declared: Mapping[str, str],
    mirrored_pairs: Mapping[str, str],
    pictured: Mapping[str, tuple[str, int]],
    drawn: Collection[str],
) -> tuple[list[tuple[str, str]], list[tuple[str, str]]] | None:
    """The pairs that the rows mirror, `pair` among them, which with the
    declared symmetric pairs and those of the parts drawn elsewhere that
    they need (resistors or blocks, say) are a symmetry of module `name`
    among `modules`, but which the schematic doesn't declare symmetric, and
    those other pairs; None if there is no such symmetry.

    The rows' other pairs may be pairs or their own mirror images, as a
    current mirror's, which the rows mirror only to match it, and so may
    mirrored pairs drawn elsewhere. Every other device that the rows draw
    is its own mirror image: those on the axis, and those in rows without
    one."""
    choices: dict[str, list[str]] = {d: [d] for d in drawn}
    choices |= {d: [other, d] for d, other in mirrored_pairs.items()}
    for device, (image, _) in pictured.items():
        choices[device] = [image, device] if image != device else [device]
    choices |= {d: [image] for d, image in declared.items()}
    a, b = pair
    choices |= {a: [b], b: [a]}
    found = symmetry.complete(modules, name, choices)
    if found is None:
        return None
    mirrored = sorted(
        (d, image)
        for d, image in found.items()
        if d < image and d in pictured and d not in declared
    )
    others = sorted(
        (d, image)
        for d, image in found.items()
        if d < image and d not in drawn and d not in declared
    )
    return mirrored, others
