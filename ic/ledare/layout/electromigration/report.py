"""What fails an electromigration report, and what it says: a wire or cut
over its limit on a net and layer that the target's `known_overcurrents`
doesn't list or bound, and an entry that no longer falls short or names
nothing (`known_problems`, `Known`); the wires in a child's cell whose own
target lists them too, marked for a reader (`mark_inner`, `Placed`); and
the report for people (`summary`)."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from ic.ledare import child as child_lib
from ic.ledare.child import Child
from ic.ledare.layout import verification_pb2
from ic.ledare.layout.electromigration.entering import At
from ic.ledare.layout.tech import NODE_LAYERS
from ic.ledare.schematic.schematic import Block


@dataclass(frozen=True)
class Known:
    """A net's layer whose wires the block knows to fall short, from
    `known_overcurrents` in its BUILD.bazel: the worst of its limit that it
    accepts, and why."""

    at_most: float
    why: str


def known_overcurrents(entries: Sequence[str]) -> dict[tuple[str, str], Known]:
    """`--known` arguments, "<net>|<layer>|<at_most>|<why>", by net and
    layer."""
    found: dict[tuple[str, str], Known] = {}
    for entry in entries:
        net, layer, at_most, why = entry.split("|", 3)
        found[(net, layer)] = Known(float(at_most), why)
    return found


def placed(
    children: Sequence[str],
    known: Sequence[str],
    locate: Callable[[str], Path] = Path,
) -> list[Placed]:
    """The children that `--child` arguments name (`child.parse`, their
    parameters read from the files that `locate` finds), each with what its
    own target's known_overcurrents lists, from `--known-child` arguments,
    "<field>|<net>|<layer>|<at_most>|<why>"."""
    by_field: dict[str, list[str]] = defaultdict(list)
    for entry in known:
        field_, _, rest = entry.partition("|")
        by_field[field_].append(rest)
    found = [child_lib.parse(argument, locate) for argument in children]
    unknown = sorted(set(by_field) - {c.field for c in found})
    if unknown:
        raise ValueError(f"--known-child names no child's field: {', '.join(unknown)}")
    return [Placed(c, known_overcurrents(by_field.get(c.field, []))) for c in found]


@dataclass(frozen=True)
class Placed:
    """A child that a parent places, as the parent's test reads it: the
    child (ic/ledare/child.py), and what its own target's
    `known_overcurrents` lists on the process, by the net as the child
    names it and the layer."""

    child: Child
    known: Mapping[tuple[str, str], Known]


def mark_inner(
    report: verification_pb2.ElectromigrationReport,
    schematic: Block,
    children: Sequence[Placed],
) -> None:
    """Marks, for a reader, each wire and cut over its limit in `report`
    that a child's own target lists too (`WireCurrent.inner`): one that
    the cell of an instance one level down holds whole (`instance`), which
    `schematic`, the parent's, places as one of `children`, by the child's
    generator at its parameters, whose own `known_overcurrents` lists the
    net as the child names it (`instance_net`) and the layer. It is
    information only: the shortfall counts against the parent all the
    same, which lists it in its own `known_overcurrents`, as the parent's
    test has no figure of the child's own to compare its own with
    (decisions/verification.md, "A block of blocks is measured flat, ...").
    It doesn't check that the cell placed is the one that the child's own
    test measures, which the matching test checks ("A cell placed that
    another block's code made is one that a block's own test draws, ...")."""
    for net in report.nets:
        for measured in net.layers:
            for wire in measured.over:
                placed = schematic.blocks.get(wire.instance) if wire.instance else None
                origin = placed.origin if placed is not None else None
                if origin is None:
                    continue
                child = next(
                    (
                        c
                        for c in children
                        if c.child.generator is origin.generator
                        and c.child.parameters == origin.parameters
                    ),
                    None,
                )
                if (
                    child is not None
                    and (wire.instance_net, measured.layer) in child.known
                ):
                    wire.inner = child.child.target


def known_problems(
    report: verification_pb2.ElectromigrationReport,
    known: Mapping[tuple[str, str], Known],
) -> list[str]:
    """What fails `report` by what `known` lists: a wire over its limit on
    a net and layer that it doesn't list, or more over it than the entry
    accepts; and an entry of a net and layer that no longer falls short, or
    that the report doesn't have, or that no source limits. A shortfall in
    a child's cell counts as any other, whether or not the child's own
    target lists it too (`mark_inner`). Marks each listed layer in `report`
    with its entry."""
    problems: list[str] = []
    nets = {net.net: net for net in report.nets}
    for (net, layer), entry in sorted(known.items()):
        found = nets.get(net)
        measured = (
            next((m for m in found.layers if m.layer == layer), None)
            if found is not None
            else None
        )
        if found is None:
            problems.append(
                f"known_overcurrents lists {net}, which carries no current in "
                f"{report.cell}'s wires"
            )
            continue
        if measured is None:
            problems.append(
                f"known_overcurrents lists {layer} of {net}, which has no current "
                f"on {layer}"
            )
            continue
        measured.known = entry.why
        measured.at_most = entry.at_most
        if not measured.worst.limit_ma:
            problems.append(
                f"known_overcurrents lists {layer} of {net}, which no source limits"
            )
        elif not measured.over:
            problems.append(
                f"known_overcurrents lists {layer} of {net}, whose worst wire is "
                f"{measured.worst.ratio:.3g} of its limit: remove it from the list"
            )
        elif measured.worst.ratio > entry.at_most:
            problems.append(
                f"{net}'s {layer} is {measured.worst.ratio:.3g} of its limit, more "
                f"than the {entry.at_most:g} that known_overcurrents accepts: "
                f"{_describe(measured.worst, layer)}"
            )
    for net in report.nets:
        for measured in net.layers:
            if measured.over and (net.net, measured.layer) not in known:
                problems.append(
                    f"{net.net}'s {measured.layer} is over its limit, which "
                    f"known_overcurrents doesn't list: {_describe(measured.worst, measured.layer)}"
                )
    return problems


# A figure of a wire's current (`FIGURES`) in words, after its value; none
# for the average, a DC state's current.
_FIGURE_WORDS = {
    "bidirectional": " averaged over the direction with the higher peak",
    "each direction": " averaged in one direction",
    "rms": " RMS",
}


def _describe(wire: verification_pb2.WireCurrent, layer: str) -> str:
    """A wire's current, for people."""
    if wire.cuts:
        on = f" on {wire.below}" if wire.below in NODE_LAYERS else ""
        size = f"{wire.cuts} cut{'s' if wire.cuts > 1 else ''} of {layer}{on}"
        unit = "mA a cut"
    else:
        shapes = ", ".join(wire.shapes[:2]) + (
            f" and {len(wire.shapes) - 2} more" if len(wire.shapes) > 2 else ""
        )
        size = f"{layer} {wire.width_um:.3g} um wide across {shapes}"
        unit = "mA per um"
    figure = _FIGURE_WORDS.get(wire.figure, "")
    text = (
        f"{wire.value_ma:.3g} {unit}{figure}, {size}, at ({wire.x_um:.2f}, "
        f"{wire.y_um:.2f}) um"
    )
    if wire.limit_ma:
        text += f", {wire.ratio:.2f} of its limit, {wire.limit_ma:g}"
    else:
        text += ", which no source limits"
    at = At(wire.state, wire.condition).describe()
    return text + f"; {at}, {wire.resistances} resistances, {wire.exit}"


def _split(split: verification_pb2.SteeredSplit) -> str:
    """How a steered DC state's pair splits its current, for people."""
    return (
        f"{split.state} holds {split.input} above {split.image}: the pair's "
        f"drains split {100 * split.input_share:.1f} % "
        f"({', '.join(split.input_devices)}, on {split.input}) to "
        f"{100 * (1 - split.input_share):.1f} % "
        f"({', '.join(split.image_devices)}, on {split.image}) at its most even, "
        f"{split.amperes * 1e3:.3g} mA in all, at {split.condition}"
    )


def summary(report: verification_pb2.ElectromigrationReport) -> str:
    """What `report` says, for people."""
    if report.unchecked:
        return f"Electromigration of {report.cell} on {report.pdk}: unchecked: {report.unchecked}"
    if not report.states and not report.activities:
        # Nothing simulated or measured: the use, the layout or the circuit
        # that the check couldn't take as they are.
        return f"Electromigration of {report.cell} on {report.pdk}: not measured: {report.error}"
    at = f" at {report.conditions}" if report.conditions else ""
    measured = [
        *(f"the DC state {state}" for state in report.states),
        *(f"the activity {name}" for name in report.activities),
    ]
    lines = [
        f"Electromigration of {report.cell} on {report.pdk}, at a junction of "
        f"{report.temperature_c:g} °C, held to the limits of {report.limits_c:g} °C; "
        f"{', '.join(measured)}{at}"
    ]
    lines += [f"  {_split(split)}" for split in report.steered]
    wires = cuts = 0
    for net in report.nets:
        lines.append(f"  {net.net}: {net.amperes * 1e3:.3g} mA at most")
        for measured in net.layers:
            known = (
                f"; known, at most {measured.at_most:g}: {measured.known}"
                if measured.known
                else ""
            )
            # A cut layer's entries are compact arrays or cuts alone.
            many = sum(wire.cuts for wire in measured.over)
            what = "cut" if many else "wire"
            many = many or len(measured.over)
            childs = sorted({wire.inner for wire in measured.over if wire.inner})
            count = (
                f"; {many} {what}{'s' if many > 1 else ''} over the limit"
                + (
                    f", some in children's cells whose targets list them too: "
                    f"{', '.join(childs)}"
                    if childs
                    else ""
                )
                if measured.over
                else ""
            )
            lines.append(
                f"    {measured.layer}: {_describe(measured.worst, measured.layer)}{count}{known}"
            )
            if what == "cut":
                cuts += many
            else:
                wires += many
    lines.append(
        f"  {wires} wire{'' if wires == 1 else 's'} and {cuts} "
        f"cut{'' if cuts == 1 else 's'} over their limits"
    )
    if report.error:
        lines.append("  Current with no way out as drawn:")
        lines += [f"    {line}" for line in report.error.splitlines()]
    return "\n".join(lines)
