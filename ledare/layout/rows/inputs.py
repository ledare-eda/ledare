"""The rows' placement's inputs beside the declarations: what a layout's
schematic and statements give the placement, and the check of the rows'
pairs against the schematic's symmetry, each the rows' inputs' crate's
(rows/inputs.rs), which these call through the rows' extension on
messages: the module and the package as circuit.proto's, the statements
as statements.proto's (statements_messages.py), the declarations as
declarations.proto's, as Python's API writes them (`native.declared`).

`place` places the rows through the request that the crate derives
(`_placement.request`) from the declarations, the schematic's module, the
layout's statements and the rules: the devices whose cuts the rows enclose
as matched, the matched groups that ask for one current direction, the
nets that keep single cuts, and the rows' figures kept at the PDK's least.
`least_rows` and `matched` give two of those to `Layout`'s other callers:
the rules that `Layout.state` and `Snapshot.state` keep (`least_rows`,
which `with_least_rows` puts in the rules), and the resistors that
`Layout.resistors` draws directly (`matched`).

`check_pairs` compares the rows' mirror images with the schematic's
symmetric and mirrored pairs (`_placement.Pairs`), in the crate's words,
which are those of the Python that it replaced.

It relies on nothing of `Layout`, which passes in what these read.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ledare.circuit import circuit_pb2, symmetry
from ledare.layout import statements_messages, statements_pb2
from ledare.layout.rows import _placement, native, placement_pb2
from ledare.layout.rows.native import (
    Align,
    Frame,
    Gap,
    Native,
    NativeRows,
)
from ledare.layout.rows.placed import RowsError
from ledare.layout.statements import Stated, mosfets
from ledare.layout.tech import Tech

# The pairs' check, which raises Python's classes of its errors.
_PAIRS = _placement.Pairs(RowsError, symmetry.SymmetryError)


def _statements(statements: Sequence[Stated]) -> bytes:
    """``statements`` as a `Statements` message's bytes."""
    return statements_pb2.Statements(
        statements=[statements_messages.message_of(s) for s in statements]
    ).SerializeToString()


def least_rows(statements: Sequence[Stated]) -> set[str]:
    """The rows' figures that `statements` keep at the PDK's least
    (`least_spaces` of "poly" or "diff"), the block's own
    (`rows_inputs::least_rows`)."""
    return set(_placement.least_rows(_statements(statements)))


def with_least_rows(tech: Tech, statements: Sequence[Stated]) -> Tech:
    """`tech` with the rows' figures that `statements` keep at the least
    too (`least_rows`), `tech` itself where it keeps them already."""
    rows = least_rows(statements)
    if rows <= tech.least_rows:
        return tech
    return tech.with_least_rows(tech.least_rows | rows)


def matched(module: circuit_pb2.Module, stated: Sequence[Stated]) -> frozenset[str]:
    """The devices of `module`, by name, whose cuts the rows and the
    resistors enclose as the PDK asks for a matched device's: those in any
    of its matched groups and those that carry a net that it states
    resistance-critical (`intents.enclosed_as_matched`), but those that
    `stated` keeps at their layers' own least enclosures
    (`no_matched_enclosures`; `rows_inputs::matched`)."""
    return frozenset(
        _placement.matched(module.SerializeToString(), _statements(stated))
    )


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
    ``stated``, through the request that the rows' inputs' crate derives
    of them (`rows_inputs::request`); placed again at the gaps that a
    lowering found where ``at`` and ``apart`` give them."""
    declared = native.declared(
        rows=rows,
        frames=frames,
        gaps=gaps,
        align=align,
        rail_widths=rail_widths,
        at=at,
        apart=apart,
    )
    found = placement_pb2.PlaceRequest.FromString(
        _placement.request(
            declared.SerializeToString(),
            tech.pdk.descriptor.SerializeToString(),
            module.SerializeToString(),
            _statements(stated),
        )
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
    rows: Sequence[Native],
) -> None:
    """Checks that rows with an axis mirror each of the symmetric and
    mirrored pairs of `module`, a schematic's module in `package`, that
    they draw, and put on the axis no device that is in one; and that the
    schematic declares each pair of transistors and of resistors that they
    mirror, so that their parasitics are checked as far as the circuit
    allows (`rows_inputs::check_pairs`). Pairs that are a symmetry of the
    circuit, with the pairs of other parts that it needs, must be symmetric
    pairs; others, such as a current mirror's, whose diode is on one side,
    and which the layout mirrors only to match them, mirrored pairs.
    `rows` are native placement's rows, of every frame, each mirrored
    about its frame's axis, each with the line that declared it as its
    source, which a problem of a row starts with, then its declaration: a
    capacitor row's capacitor is in a row without an axis. Where no row has
    an axis, rows of transistors aren't checked, as a common centroid row
    is symmetric another way; but a device that the schematic pairs, in a
    passive row without an axis, is refused whatever the other rows, as a
    passive row names each device once and so one without an axis mirrors
    no pair. Raises a RowsError, or the circuit's `SymmetryError` where its
    pairs are no pairs."""
    _PAIRS.check(
        package.SerializeToString(),
        module.SerializeToString(),
        native.declarations(rows).SerializeToString(),
    )
