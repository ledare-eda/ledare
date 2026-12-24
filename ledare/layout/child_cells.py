# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The cells of the blocks that a layout places, as data.

A parent's layout places each block that its schematic instantiates as the
cell that the block's own layout drew, never drawing it itself
(decisions/layout_library.md, "A placed block's cell is the one that its
own layout drew, given to the parent as data, ..."). The cells come as a
`Library` each, its top cell the child's, with what drew them: the child's
schematic generator and the parameters that its layout was drawn from, by
which `ChildCells.cell` finds the cell of an instance from the generator
and the parameters that made the instance's block (`Block.origin`), for a
test's fixture that places it by the cell's own `Cell.place`. Each entry may
also carry its schematic parameter `field`, canonical `target_label`, resolved
`physical_interface`, and producer-supplied `expected_identity`.

Canonical public interface comparison and validation delegate directly to the
Rust model (`ledare.layout.model._physical_interface`) rather than
reimplementing field-by-field comparison in Python: competing candidates are
checked on both geometry and canonical public semantics before deduplicating by
`(generator, parameters_bytes)`, and unqualified lookups fail naming competing
target labels whenever geometry or public semantics differ.

The build gives a parent's layout action the cells that its children's own
layout actions drew; a tool or a test that draws a parent in its process,
at parameters that no target declares, draws the children first, with
their own layouts, and hands their cells over the same way (`drawn`): each
by the layout of the child of the parent's target that lays it out, which
the build gives such a tool as `--child-layout` arguments (`child_layouts`),
as the parent's target declares its children, and theirs in turn.
"""

from __future__ import annotations

import hashlib
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Protocol

from google.protobuf.message import Message

from ledare.circuit import devices as circuit_devices
from ledare.layout import cell_pb2, golden_pb2, physical_interface_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.errors import LayoutError
from ledare.layout.model import _physical_interface
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural import declarations_pb2
from ledare.schematic.schematic import Block, Generator, Origin


def schematic_bindings_of(schematic: Block) -> declarations_pb2.SchematicBindings:
    """Builds deterministic, span-free `SchematicBindings` for `schematic`,
    matching `script_circuit --bindings`."""
    module = schematic.module
    port_names = {port.name for port in module.ports}
    net_pin_counts: dict[str, int] = {}
    for device in module.netlist.devices:
        for _, net in circuit_devices.terminals(device):
            net_pin_counts[net] = net_pin_counts.get(net, 0) + 1
    for inst in module.netlist.instances:
        for conn in inst.connections:
            net_pin_counts[conn.net] = net_pin_counts.get(conn.net, 0) + 1
    is_manufacturable = not schematic.ideal

    group_order: list[str] = []
    last_group: str | None = None
    port_bindings: list[declarations_pb2.PortBinding] = []
    for port in module.ports:
        if port.group and last_group != port.group:
            group_order.append(port.group)
            last_group = port.group
        elif not port.group:
            last_group = None
        is_no_connect = port.name in schematic.no_connect_ports or (
            is_manufacturable
            and not schematic.no_connect_ports
            and net_pin_counts.get(port.name, 0) == 0
        )
        port_bindings.append(
            declarations_pb2.PortBinding(
                name=port.name,
                no_connect=is_no_connect,
                group=port.group,
            )
        )
    instance_bindings: list[declarations_pb2.InstanceBinding] = []
    for inst in sorted(module.netlist.instances, key=lambda item: item.name):
        declared_open = schematic.open_ports.get(inst.name)
        if declared_open is not None:
            open_ports = [
                declarations_pb2.OpenPort(port=port, net=net)
                for port, net in declared_open
            ]
        elif is_manufacturable and not schematic.open_ports:
            open_ports = [
                declarations_pb2.OpenPort(port=conn.port, net=conn.net)
                for conn in sorted(inst.connections, key=lambda item: item.port)
                if conn.net not in port_names and net_pin_counts.get(conn.net, 0) == 1
            ]
        else:
            open_ports = []
        instance_bindings.append(
            declarations_pb2.InstanceBinding(
                name=inst.name,
                child_field=schematic.child_fields.get(inst.name, ""),
                open_ports=open_ports,
            )
        )
    return declarations_pb2.SchematicBindings(
        module=module.name,
        ports=port_bindings,
        port_group_order=group_order,
        instances=instance_bindings,
    )


def schematic_bindings_digest(schematic: Block) -> str:
    """SHA-256 hex digest of canonical `SchematicBindings` for `schematic`."""
    return hashlib.sha256(
        schematic_bindings_of(schematic).SerializeToString(deterministic=True)
    ).hexdigest()


def verify_block_bindings_digest(
    block: Block,
    iface: physical_interface_pb2.PhysicalInterface | None,
    label: str,
) -> None:
    """Rejects a checked interface whose `identity.bindings_digest` disagrees
    with `block`'s canonical `SchematicBindings` (catching swapped occurrence
    assignments or changed open-pin metadata on identical geometry)."""
    if iface is None or iface.identity.unchecked or not iface.identity.bindings_digest:
        return
    actual = schematic_bindings_digest(block)
    if actual != iface.identity.bindings_digest:
        raise LayoutError(
            f"{label}: checked interface bindings_digest "
            f"{iface.identity.bindings_digest} does not match `{block.name}` "
            f"SchematicBindings digest {actual}"
        )


def _label_of(child: ChildCell) -> str:
    """Best diagnostic label for `child`: canonical target_label or source."""
    return child.target_label or child.source


def effective_target_label(child: ChildCell) -> str:
    """Canonical target label governing validation, cache identity, and CLI
    binding serialization for `child`.

    Returns explicit `child.target_label` when non-empty; otherwise falls back
    to `child.source.removesuffix("'s layout")` whenever a physical interface
    or expected identity is attached; returns `""` for legacy unbound children
    so cache entries continue to share across diagnostic source strings.
    """
    if child.target_label:
        return child.target_label
    if child.physical_interface is not None or child.expected_identity is not None:
        return child.source.removesuffix("'s layout")
    return ""


def _expected_bytes(child: ChildCell) -> bytes | None:
    """Deterministic wire bytes of `child.expected_identity`, or None."""
    if child.expected_identity is None:
        return None
    return child.expected_identity.SerializeToString(deterministic=True)


def _canonical_public_bytes(
    iface: physical_interface_pb2.PhysicalInterface,
    label: str,
) -> bytes:
    """Canonical public bytes of `iface` computed in Rust (normalizing regions
    and excluding only `identity.target_label`)."""
    try:
        return _physical_interface.canonical_public_bytes(
            iface.SerializeToString(deterministic=True)
        )
    except ValueError as err:
        raise LayoutError(f"{label}: {err}") from err


def _same_public_semantics(a: ChildCell, b: ChildCell) -> bool:
    """Whether `a` and `b` carry identical resolved public interface semantics
    as judged by the Rust canonical public protobuf comparison."""
    if a.physical_interface is None and b.physical_interface is None:
        return True
    if a.physical_interface is None or b.physical_interface is None:
        return False
    try:
        return _physical_interface.same_public_interface(
            a.physical_interface.SerializeToString(deterministic=True),
            b.physical_interface.SerializeToString(deterministic=True),
        )
    except ValueError as err:
        raise LayoutError(f"{_label_of(a)} / {_label_of(b)}: {err}") from err


def _check_target_label(
    child: ChildCell,
    expected: physical_interface_pb2.ExpectedInterfaceIdentity | None = None,
) -> None:
    """Verifies that any attached `expected` identity and `physical_interface`
    agree with `effective_target_label(child)` whenever non-empty."""
    target = effective_target_label(child)
    if not target:
        return
    if expected is not None and expected.target_label != target:
        raise LayoutError(
            f"{_label_of(child)}: expected interface identity target_label "
            f"{expected.target_label!r} does not match selected binding "
            f"target_label {target!r}"
        )
    if (
        child.physical_interface is not None
        and child.physical_interface.HasField("identity")
        and child.physical_interface.identity.target_label != target
    ):
        raise LayoutError(
            f"{_label_of(child)}: physical interface target_label "
            f"{child.physical_interface.identity.target_label!r} does not "
            f"match selected binding target_label {target!r}"
        )


def _pdk_rules_digest(pdk: Pdk) -> str:
    """Canonical SHA-256 hex digest of `pdk`'s descriptor."""
    return hashlib.sha256(
        pdk.descriptor.SerializeToString(deterministic=True)
    ).hexdigest()


def _validate_child_interface(
    child: ChildCell,
    expected: physical_interface_pb2.ExpectedInterfaceIdentity,
    *,
    pdk_rules_digest: str | None = None,
) -> None:
    """Validates `child.physical_interface` against `child.library`,
    `expected`, and optional current `pdk_rules_digest` in Rust, raising
    `LayoutError` on any mismatch, stale PDK rules, or unchecked interface."""
    _check_target_label(child, expected)
    if child.physical_interface is None:
        raise LayoutError(
            f"{_label_of(child)}: expected interface identity provided without "
            "a PhysicalInterface"
        )
    try:
        _physical_interface.validate_child_interface(
            child.physical_interface.SerializeToString(deterministic=True),
            child.library.SerializeToString(deterministic=True),
            expected.SerializeToString(deterministic=True),
            pdk_rules_digest,
        )
    except ValueError as err:
        raise LayoutError(f"{_label_of(child)}: {err}") from err


def _validate_attached_interface(
    child: ChildCell,
    *,
    pdk_rules_digest: str | None = None,
) -> None:
    """Whenever `physical_interface` or `expected_identity` is attached to
    `child`, requires BOTH to be present and validates via Rust (never
    self-deriving expectations)."""
    if child.physical_interface is None and child.expected_identity is None:
        return
    _check_target_label(child, child.expected_identity)
    if child.expected_identity is None:
        raise LayoutError(
            f"{_label_of(child)}: PhysicalInterface was provided without a "
            "producer-supplied expected_identity"
        )
    _validate_child_interface(
        child, child.expected_identity, pdk_rules_digest=pdk_rules_digest
    )


@dataclass(frozen=True)
class ChildCell:
    """The cells that a child's layout drew: `library`, whose top cell is
    the child's, drawn from `parameters` by the layout of the block that
    `generator`, its schematic generator, makes; `source`, what drew
    them, which errors name ("//blocks/inverter:inverter's layout"); and
    optional schematic parameter `field`, canonical `target_label`, resolved
    `physical_interface`, and `expected_identity`. Cells given by their
    module alone (`of_library`) have no generator and no parameters."""

    generator: Generator[Any] | None
    parameters: Message | None
    library: cell_pb2.Library
    source: str
    field: str | None = None
    target_label: str | None = None
    physical_interface: physical_interface_pb2.PhysicalInterface | None = None
    expected_identity: physical_interface_pb2.ExpectedInterfaceIdentity | None = None

    @staticmethod
    def of_library(
        library: cell_pb2.Library,
        source: str,
        *,
        field: str | None = None,
        target_label: str | None = None,
        physical_interface: physical_interface_pb2.PhysicalInterface | None = None,
        expected_identity: physical_interface_pb2.ExpectedInterfaceIdentity
        | None = None,
    ) -> ChildCell:
        """The cells of `library`, from `source`, found by the module that
        they lay out alone (`Library.top`) or by explicit `field`, as a row of
        cells finds them: what a diagram parent's draw step is given of each
        child."""
        return ChildCell(
            None,
            None,
            library,
            source,
            field=field,
            target_label=target_label,
            physical_interface=physical_interface,
            expected_identity=expected_identity,
        )

    @property
    def key(self) -> tuple[int, bytes] | None:
        """What finds the cell by the block's origin (`_key`), None for
        cells given by their module alone."""
        if self.generator is None or self.parameters is None:
            return None
        return _key(self.generator, self.parameters)


def _key(generator: Generator[Any], parameters: Message) -> tuple[int, bytes]:
    """What finds a child's cells: the generator that made its block, by
    its identity, as a layout's schematic is held to it, and the
    parameters' bytes."""
    return (id(generator), parameters.SerializeToString(deterministic=True))


class ChildCells:
    """The cells of the blocks that a layout places, each a `ChildCell`,
    found by explicit schematic child `field` (`of_field` / `binding_for_field`
    / `cell(..., field=...)`), by generator and parameters (`cell`), or by
    module (`of_module`). Each distinct library is made into a `Cell` once and
    shared across instances and distinct field bindings whose libraries are
    byte-identical, while preserving distinct `(field, target_label,
    physical_interface)` bindings."""

    def __init__(self, cells: Iterable[ChildCell] = ()) -> None:
        self._cells: dict[tuple[int, bytes], ChildCell] = {}
        # All distinct keyed candidates per (generator, parameters_bytes) key,
        # retaining entries whose field, effective target label, or expected
        # identity differs so validation is order-independent.
        self._key_candidates: dict[tuple[int, bytes], list[ChildCell]] = {}
        # Competing keyed candidates with distinct fields whose geometry or
        # canonical public semantics differ: retained by field, refused on
        # unqualified lookup.
        self._ambiguous_keys: dict[tuple[int, bytes], list[ChildCell]] = {}
        # Distinct keyed entries retained beyond the first per key (for
        # distinct fields, effective target labels, or expected identities).
        self._extra_keyed: list[ChildCell] = []
        # Distinct schematic field bindings.
        self._by_field: dict[str, ChildCell] = {}
        # Those given by their module alone, each once.
        self._modular: list[ChildCell] = []
        # Cached parsed Cell per deterministic Library wire bytes so
        # byte-identical libraries share geometry even across distinct fields.
        self._made_by_library: dict[bytes, Cell] = {}

        for child in cells:
            _check_target_label(child, child.expected_identity)
            if child.physical_interface is not None:
                # Validate region / canonicalization eagerly via Rust.
                _canonical_public_bytes(child.physical_interface, _label_of(child))
            if child.expected_identity is not None:
                _validate_child_interface(child, child.expected_identity)

            if child.field is not None:
                existing_field = self._by_field.get(child.field)
                if existing_field is not None:
                    same_target = effective_target_label(
                        existing_field
                    ) == effective_target_label(child)
                    same_geom = existing_field.library == child.library
                    same_sem = _same_public_semantics(existing_field, child)
                    same_expected = _expected_bytes(existing_field) == _expected_bytes(
                        child
                    )
                    if not (same_target and same_geom and same_sem and same_expected):
                        raise LayoutError(
                            f"child field `{child.field}` has competing bindings: "
                            f"from {_label_of(existing_field)} and from "
                            f"{_label_of(child)}"
                        )
                else:
                    self._by_field[child.field] = child

            key = child.key
            if key is None:
                if child not in self._modular:
                    self._modular.append(child)
                continue

            known = self._cells.get(key)
            if known is None:
                self._cells[key] = child
                self._key_candidates[key] = [child]
                continue

            same_geom = known.library == child.library
            same_sem = _same_public_semantics(known, child)
            if same_geom and same_sem:
                same_target = effective_target_label(known) == effective_target_label(
                    child
                )
                same_expected = _expected_bytes(known) == _expected_bytes(child)
                distinct_field = child.field is not None and child.field != known.field
                if distinct_field or not (same_target and same_expected):
                    candidates = self._key_candidates[key]
                    if child not in candidates:
                        candidates.append(child)
                    if child not in self._extra_keyed:
                        self._extra_keyed.append(child)
                continue

            # Competing candidates at the same (generator, parameters_bytes)
            # differ in geometry or resolved public semantics.
            distinct_fields = (
                known.field is not None
                and child.field is not None
                and known.field != child.field
            )
            if distinct_fields:
                competing = self._ambiguous_keys.setdefault(key, [known])
                if child not in competing:
                    competing.append(child)
                if child not in self._extra_keyed:
                    self._extra_keyed.append(child)
                continue

            assert child.generator is not None
            reason = (
                "different drawings"
                if not same_geom
                else "different physical interfaces"
            )
            raise LayoutError(
                f"the cells of {child.generator.name} at one set of parameters "
                f"come twice, different ({reason}): from {_label_of(known)} "
                f"and from {_label_of(child)}"
            )

    def __iter__(self) -> Iterator[ChildCell]:
        return iter([*self._cells.values(), *self._extra_keyed, *self._modular])

    def __len__(self) -> int:
        return len(self._cells) + len(self._extra_keyed) + len(self._modular)

    def _made_of(self, child: ChildCell) -> Cell:
        """`child`'s library made into a `Cell`, once per distinct library."""
        wire = child.library.SerializeToString(deterministic=True)
        made = self._made_by_library.get(wire)
        if made is None:
            made = from_library(child.library)
            self._made_by_library[wire] = made
        return made

    def binding_for_field(self, field: str) -> ChildCell:
        """Returns the `ChildCell` bound to schematic parameter `field`."""
        child = self._by_field.get(field)
        if child is None:
            raise LayoutError(f"no child binding is given for field `{field}`")
        return child

    def _check_child_matches(
        self,
        name: str,
        block: Block,
        pdk: Pdk,
        child: ChildCell,
    ) -> Cell:
        if child.library.pdk != pdk.name:
            raise LayoutError(
                f"{name} ({block.name}): the cells given of it, from "
                f"{_label_of(child)}, are drawn on {child.library.pdk}, not on "
                f"{pdk.name}"
            )
        if child.library.top != block.name:
            origin = block.origin
            gen = origin.generator.name if origin is not None else block.name
            raise LayoutError(
                f"{name}: the cells given of {gen} at its "
                f"parameters, from {_label_of(child)}, are of {child.library.top}, "
                f"not of {block.name}, the module that the schematic made"
            )
        _validate_attached_interface(child, pdk_rules_digest=_pdk_rules_digest(pdk))
        verify_block_bindings_digest(block, child.physical_interface, _label_of(child))
        return self._made_of(child)

    def of_field(self, name: str, field: str, block: Block, pdk: Pdk) -> Cell:
        """The cell of instance `name` bound explicitly via schematic child
        `field` on `pdk`, validating module, PDK, and any attached checked
        physical interface in Rust."""
        child = self._by_field.get(field)
        if child is None:
            raise LayoutError(
                f"{name} ({block.name}): no child binding is given for field `{field}`"
            )
        return self._check_child_matches(name, block, pdk, child)

    def cell(
        self,
        name: str,
        block: Block,
        pdk: Pdk,
        *,
        field: str | None = None,
    ) -> Cell:
        """The cell of instance `name`, `block`, made by a generator from
        parameters (`block.origin`), on `pdk`: a LayoutError, naming the
        instance, the block and the fix, where none is given, where competing
        candidates require an explicit `field`, or where the cells given are
        another module's or another PDK's."""
        if field is not None:
            return self.of_field(name, field, block, pdk)
        origin = block.origin
        assert origin is not None
        key = _key(origin.generator, origin.parameters)
        competing = self._ambiguous_keys.get(key)
        if competing is not None:
            labels = " and ".join(_label_of(c) for c in competing)
            raise LayoutError(
                f"{name} ({block.name}): unqualified lookup of "
                f"{origin.generator.name} is ambiguous between competing "
                f"targets {labels}: pass an explicit child `field` binding"
            )
        child = self._cells.get(key)
        if child is None:
            raise LayoutError(self._missing(name, block, origin))
        made = self._check_child_matches(name, block, pdk, child)
        for extra in self._key_candidates.get(key, ())[1:]:
            self._check_child_matches(name, block, pdk, extra)
        return made

    def of_module(
        self,
        name: str,
        module: str,
        pdk: str,
        *,
        field: str | None = None,
        pdk_rules_digest: str | None = None,
    ) -> ChildCell:
        """Looks up the `ChildCell` for `module` on `pdk` (optionally scoped to
        explicit `field` and checked against `pdk_rules_digest`). For
        unqualified module lookups (`field is None`), verifies that all
        candidates for `module` have identical geometry AND identical canonical
        public interface semantics via Rust, failing naming competing target
        labels and requiring an explicit `field` binding if ambiguous."""
        if field is not None:
            child = self.binding_for_field(field)
            if child.library.pdk != pdk:
                raise LayoutError(
                    f"{name} ({module}): the cells given of field `{field}`, "
                    f"from {_label_of(child)}, are drawn on {child.library.pdk}, "
                    f"not on {pdk}"
                )
            if child.library.top != module:
                raise LayoutError(
                    f"{name}: the cells given of field `{field}`, from "
                    f"{_label_of(child)}, are of {child.library.top}, not of "
                    f"{module}"
                )
            _validate_attached_interface(child, pdk_rules_digest=pdk_rules_digest)
            return child

        candidates = [c for c in self if c.library.top == module]
        if not candidates:
            raise LayoutError(f"{name}: no cells of its module, {module}, are given")
        first = candidates[0]
        for other in candidates[1:]:
            if first.library != other.library:
                raise LayoutError(
                    f"{name}: the cells given of its module, {module}, differ "
                    f"between {_label_of(first)} and {_label_of(other)}: bind "
                    "by child field instead of unqualified module lookup"
                )
            if not _same_public_semantics(first, other):
                raise LayoutError(
                    f"{name}: the physical interfaces given of its module, "
                    f"{module}, differ between {_label_of(first)} and "
                    f"{_label_of(other)}: bind by child field instead of "
                    "unqualified module lookup"
                )
        if first.library.pdk != pdk:
            raise LayoutError(
                f"{name} ({module}): the cells given of it, from "
                f"{_label_of(first)}, are drawn on {first.library.pdk}, not on "
                f"{pdk}"
            )
        for candidate in candidates:
            _validate_attached_interface(candidate, pdk_rules_digest=pdk_rules_digest)
        return first

    def _missing(self, name: str, block: Block, origin: Origin) -> str:
        others = sorted(
            {c.source for c in self._cells.values() if c.generator is origin.generator}
        )
        given = (
            f"; its cells are given at other parameters, from {', '.join(others)}"
            if others
            else ""
        )
        return (
            f"{name} ({block.name}) is a block of {origin.generator.name}'s, and "
            "no cells of it are given at the parameters that the schematic gave "
            f"it{given}. A layout places a block as the cell that the block's own "
            "layout drew, given to it as data: name the block's target in the "
            "parent's `children` (ledare_block), whose layout's cells the build "
            "then gives the parent's layout action; a tool or a test that draws "
            "the parent in its process draws the block first and gives its cells "
            "to the layout (ledare.layout.child_cells.drawn, a layout's "
            "`draw`'s `children`)"
        )


class Drawing(Protocol):
    """What a `Drawer` draws afresh (`Drawer.draw`), the drawing program's
    drawing read back from what it wrote
    (ledare/layout/drawers/diagram_drawer.py, `DrawnLayout`): the layout's
    cell, its schematic's block and the golden's Drawing of it."""

    @property
    def cell(self) -> Cell: ...

    @property
    def schematic(self) -> Block: ...

    @property
    def drawing(self) -> golden_pb2.Drawing: ...


class Drawer(Protocol):
    """What draws a block's layout in a tool's or a test's process: a
    block's stick diagram drawn by the framework's chain of programs
    (ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), or a block's
    procedural layout drawn so (ledare/layout/drawers/script_drawer.py,
    `ScriptLayout`). `name` names it in errors, and `schematic` is the
    schematic generator that it lays out."""

    @property
    def name(self) -> str: ...

    @property
    def schematic(self) -> Generator[Any]: ...

    def __call__(
        self, parameters: Any, pdk: Pdk, children: ChildCells | None = None
    ) -> Cell:
        """The cell drawn from `parameters` on `pdk`, once."""
        ...

    def draw(
        self, parameters: Any, pdk: Pdk, children: ChildCells | None = None
    ) -> Drawing:
        """The layout drawn afresh and finished, by the drawing program."""
        ...


@dataclass(frozen=True)
class ChildLayout:
    """The layout of a child that a parent's target declares (`children`,
    ledare_block): `field`, the field of the parent's parameters that the
    child fills in, `layout`, the layout of the child's target, `children`,
    those of the children that the child's target declares in turn, and
    optional canonical `target_label`, resolved `physical_interface`, and
    producer-supplied `expected_identity`."""

    field: str
    layout: Drawer
    children: tuple[ChildLayout, ...] = ()
    target_label: str | None = None
    physical_interface: physical_interface_pb2.PhysicalInterface | None = None
    expected_identity: physical_interface_pb2.ExpectedInterfaceIdentity | None = None


def child_layouts(
    arguments: Sequence[str],
    resolve: Callable[[str], Drawer],
    *,
    targets: Sequence[str] = (),
    contracts: Sequence[str] = (),
    pdk: str | None = None,
    locate: Callable[[str], Path] | None = None,
) -> tuple[ChildLayout, ...]:
    """The layouts of a parent's children, at any depth, that `--child-layout`
    arguments name, as the build gives them to a tool that draws the parent
    in its process: each "<path>|<reference>", the path of fields from the
    parent's parameters to the child's ("first", or "first.stage" for a
    child of the child in `first`) and the reference to its target's
    layout, its stick diagram's or its script's, which `resolve` finds
    (ledare/layout/references.py, `resolver`).

    Optional `targets` (`--child-target=<path>|<label>`) supply each child's
    canonical target label, and optional `contracts`
    (`--child-contract=<path>|<pdk>|<interface>|<identity>`) supply published
    checked `PhysicalInterface` and `ExpectedInterfaceIdentity` files per
    process; when `pdk` is given, matching contracts are loaded via `locate`
    and attached to each `ChildLayout`.

    Raises ValueError for duplicate or malformed arguments, or a nested path
    whose parent is omitted."""
    found: dict[str, Drawer] = {}
    for argument in arguments:
        path, _, reference = argument.partition("|")
        if path in found:
            raise ValueError(f"--child-layout gives {path}'s layout twice")
        found[path] = resolve(reference)
    for path in found:
        parent, dot, _ = path.rpartition(".")
        if dot and parent not in found:
            raise ValueError(
                f"--child-layout gives the layout of {path}, but not of {parent}"
            )

    found_targets: dict[str, str] = {}
    for argument in targets:
        path, sep, label = argument.partition("|")
        if not sep or not path or not label:
            raise ValueError(f"--child-target must be <path>|<label>, got {argument!r}")
        if path in found_targets:
            raise ValueError(f"--child-target gives {path}'s target label twice")
        if path not in found:
            raise ValueError(
                f"--child-target gives the target label of {path}, but "
                f"--child-layout does not name {path}"
            )
        found_targets[path] = label

    found_contracts: dict[tuple[str, str], tuple[str, str]] = {}
    for argument in contracts:
        parts = argument.split("|")
        if len(parts) != 4 or not all(parts):
            raise ValueError(
                "--child-contract must be <path>|<pdk>|<interface>|<identity>, "
                f"got {argument!r}"
            )
        path, contract_pdk, iface_path, ident_path = parts
        if path not in found:
            raise ValueError(
                f"--child-contract gives the contract of {path}, but "
                f"--child-layout does not name {path}"
            )
        if (path, contract_pdk) in found_contracts:
            raise ValueError(
                f"--child-contract gives {path}'s contract for {contract_pdk} twice"
            )
        found_contracts[(path, contract_pdk)] = (iface_path, ident_path)

    loaded_contracts: dict[
        str,
        tuple[
            physical_interface_pb2.PhysicalInterface,
            physical_interface_pb2.ExpectedInterfaceIdentity,
        ],
    ] = {}
    if pdk is not None:
        for path in found:
            pair = found_contracts.get((path, pdk))
            if pair is None:
                continue
            if locate is None:
                raise ValueError(
                    f"--child-contract for {path} ({pdk}) requires a `locate` callback"
                )
            iface_rloc, ident_rloc = pair
            iface = physical_interface_pb2.PhysicalInterface.FromString(
                locate(iface_rloc).read_bytes()
            )
            ident = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
                locate(ident_rloc).read_bytes()
            )
            loaded_contracts[path] = (iface, ident)

    def under(prefix: str) -> tuple[ChildLayout, ...]:
        result: list[ChildLayout] = []
        for path, layout in found.items():
            if path.startswith(prefix) and "." not in path[len(prefix) :]:
                contract = loaded_contracts.get(path)
                result.append(
                    ChildLayout(
                        path[len(prefix) :],
                        layout,
                        under(path + "."),
                        target_label=found_targets.get(path),
                        physical_interface=contract[0]
                        if contract is not None
                        else None,
                        expected_identity=contract[1] if contract is not None else None,
                    )
                )
        return tuple(result)

    return under("")


@dataclass(frozen=True)
class _Chosen:
    layout: Drawer
    choose: _Choose
    children: tuple[ChildLayout, ...]
    field: str | None = None
    target_label: str | None = None
    physical_interface: physical_interface_pb2.PhysicalInterface | None = None
    expected_identity: physical_interface_pb2.ExpectedInterfaceIdentity | None = None
    alternatives: tuple[ChildLayout, ...] = ()


# Which layout draws an instance of a block that a parent places, with which
# the blocks that it places in turn, and the children that its target declares,
# if its layout is a declared child's: given the parent's block, the instance
# name, and the child's block.
type _Choose = Callable[[Block, str, Block], _Chosen | None]


def drawn(
    block: Block,
    pdk: Pdk,
    layouts: Iterable[Drawer] | Sequence[ChildLayout],
) -> ChildCells:
    """The cells of the blocks that `block` places, each drawn in this
    process, on `pdk`, from the parameters that `block`'s schematic gave
    it, the blocks that it places drawn so in turn: for a tool or a test
    that draws a parent in its process, as a sweep draws a variant that
    places a child at parameters that no target declares. The build gives
    a parent's layout action the cells that its children's own layout
    actions drew instead.

    `layouts` are either the children that `block`'s target declares, as
    `ChildLayout`s, the layout of each of the blocks that `block` places
    its target's (decisions/layout_library.md, "Blocks' layouts are made
    from the parameters ..."); or, for a fixture, layouts (`Drawer`s), any
    of which draws a block at any depth whose generator it lays out, at
    most one a generator (a ValueError for two). Of declared children, a
    block is drawn by the child whose target's layout lays out the
    generator that made it; where two such children's targets have
    different layouts or physical interfaces, by the one whose field of the
    parent's parameters holds the parameters that made the block (a ValueError
    where none does, or two do with different layouts or interfaces)."""
    found = list(layouts)
    declared = [c for c in found if isinstance(c, ChildLayout)]
    if len(declared) == len(found):
        return _drawn(block, pdk, _declared(tuple(declared)), tuple(declared))
    if declared:
        raise TypeError("layouts are either ChildLayouts or Drawers")
    by_schematic: dict[int, Drawer] = {}
    for layout in found:
        assert not isinstance(layout, ChildLayout)
        known = by_schematic.setdefault(id(layout.schematic), layout)
        if known is not layout:
            raise ValueError(
                f"{known.name} and {layout.name} both lay out "
                f"{layout.schematic.name}: give the one that draws its cells"
            )
    return _drawn(block, pdk, _any(by_schematic))


def _any(layouts: dict[int, Drawer]) -> _Choose:
    """Any of `layouts`, by the schematic generator that it lays out, at
    any depth."""

    def choose(parent: Block, instance: str, child: Block) -> _Chosen | None:
        assert child.origin is not None
        layout = layouts.get(id(child.origin.generator))
        if layout is None:
            return None
        return _Chosen(
            layout,
            choose,
            (),
            field=parent.child_fields.get(instance),
        )

    return choose


def _child_layouts_agree(a: ChildLayout, b: ChildLayout) -> bool:
    """Whether two `ChildLayout` candidates agree on layout and canonical
    public interface semantics."""
    if a.layout is not b.layout:
        return False
    if a.physical_interface is None and b.physical_interface is None:
        return True
    if a.physical_interface is None or b.physical_interface is None:
        return False
    return _physical_interface.same_public_interface(
        a.physical_interface.SerializeToString(deterministic=True),
        b.physical_interface.SerializeToString(deterministic=True),
    )


def _declared(children: tuple[ChildLayout, ...]) -> _Choose:
    """The layout of the one of `children`, declared by the parent's
    target, that draws an instance placed by the parent (`drawn`). When
    `Block.child_fields` names an instance's field, looks up that exact
    declared field and returns `None` if it is missing (never substituting
    another target). Generator and parameter-equality matching applies strictly
    to occurrences where `declared_field` is `None`."""
    by_field: dict[str, ChildLayout] = {}
    for c in children:
        if c.field in by_field:
            raise ValueError(
                f"duplicate child field `{c.field}` in declared child layouts"
            )
        by_field[c.field] = c

    def choose(parent: Block, instance: str, child: Block) -> _Chosen | None:
        origin = child.origin
        assert origin is not None
        declared_field = parent.child_fields.get(instance)
        if declared_field is not None:
            chosen = by_field.get(declared_field)
            if chosen is None:
                return None
            if chosen.layout.schematic is not origin.generator:
                raise ValueError(
                    f"{instance} ({child.name}), bound to child field "
                    f"`{declared_field}`, was built by {origin.generator.name}, "
                    f"not by {chosen.layout.schematic.name} ({chosen.layout.name})"
                )
            return _Chosen(
                chosen.layout,
                _declared(chosen.children),
                chosen.children,
                field=chosen.field,
                target_label=chosen.target_label,
                physical_interface=chosen.physical_interface,
                expected_identity=chosen.expected_identity,
            )

        found = [c for c in children if c.layout.schematic is origin.generator]
        if not found:
            return None
        given = parent.origin.parameters if parent.origin is not None else None
        competing = any(not _child_layouts_agree(found[0], c) for c in found[1:])
        if competing:
            held = [
                c
                for c in found
                if given is not None
                and getattr(given, c.field, None) == origin.parameters
            ]
            held_competing = not held or any(
                not _child_layouts_agree(held[0], c) for c in held[1:]
            )
            if held_competing:
                fields = ", ".join(
                    f"{c.field} ({c.target_label or c.layout.name})" for c in found
                )
                raise ValueError(
                    f"{child.name}, a block of {origin.generator.name}'s that "
                    f"{parent.name} places, is laid out by the targets of "
                    f"{fields}, and {'more than one' if held else 'none'} of "
                    "those fields holds the parameters that made it"
                )
            found = held
        chosen = found[0]
        field = (
            chosen.field
            if len(found) == 1
            and given is not None
            and getattr(given, chosen.field, None) == origin.parameters
            else None
        )
        return _Chosen(
            chosen.layout,
            _declared(chosen.children),
            chosen.children,
            field=field,
            target_label=chosen.target_label,
            physical_interface=chosen.physical_interface,
            expected_identity=chosen.expected_identity,
            alternatives=tuple(found[1:]),
        )

    return choose


def _verify_nested_child_interfaces(
    child_block: Block,
    pdk: Pdk,
    iface: physical_interface_pb2.PhysicalInterface | None,
    nested_cells: ChildCells,
    label: str,
) -> None:
    """Verify that a checked child's `identity.child_interfaces` matches the
    actual grandchild contracts consumed when drawing `child_block` in process."""
    if iface is None or iface.identity.unchecked:
        return
    verify_block_bindings_digest(child_block, iface, label)
    pdk_rules_digest = _pdk_rules_digest(pdk)
    consumed_by_field: dict[str, tuple[str, str]] = {}
    for inst_name, grandchild in child_block.blocks.items():
        if grandchild.origin is None:
            continue
        declared_field = child_block.child_fields.get(inst_name)
        if declared_field is not None:
            gc_cell = nested_cells.binding_for_field(declared_field)
        else:
            gc_key = _key(grandchild.origin.generator, grandchild.origin.parameters)
            if gc_key in nested_cells._ambiguous_keys:
                raise LayoutError(
                    f"{label}: checked child `{child_block.name}` placed `{inst_name}` "
                    f"({grandchild.name}) ambiguously without a schematic child field"
                )
            gc_cell = nested_cells._cells.get(gc_key)
            if gc_cell is None:
                raise LayoutError(
                    f"{label}: checked child `{child_block.name}` placed `{inst_name}` "
                    f"({grandchild.name}) with no resolved grandchild binding"
                )
            declared_field = gc_cell.field
        if declared_field is None:
            raise LayoutError(
                f"{label}: checked child `{child_block.name}` placed `{inst_name}` "
                f"({grandchild.name}) without a schematic child field"
            )
        if gc_cell.physical_interface is None or gc_cell.expected_identity is None:
            raise LayoutError(
                f"{label}: checked child `{child_block.name}` consumed unchecked "
                f"grandchild `{declared_field}` ({_label_of(gc_cell)})"
            )
        _validate_attached_interface(gc_cell, pdk_rules_digest=pdk_rules_digest)
        gc_digest = _physical_interface.interface_digest(
            gc_cell.physical_interface.SerializeToString(deterministic=True)
        )
        gc_target = effective_target_label(gc_cell)
        existing = consumed_by_field.get(declared_field)
        if existing is not None and existing != (gc_target, gc_digest):
            raise LayoutError(
                f"{label}: conflicting grandchild contracts for field `{declared_field}`"
            )
        consumed_by_field[declared_field] = (gc_target, gc_digest)

    actual = sorted(
        (field, target, digest) for field, (target, digest) in consumed_by_field.items()
    )
    declared = sorted(
        (c.field, c.target_label, c.interface_digest)
        for c in iface.identity.child_interfaces
    )
    if actual != declared:
        raise LayoutError(
            f"{label}: checked interface child_interfaces {declared!r} do not match "
            f"consumed grandchild contracts {actual!r}"
        )


def _drawn(
    block: Block,
    pdk: Pdk,
    choose: _Choose,
    declared: tuple[ChildLayout, ...] = (),
) -> ChildCells:
    """The cells of the blocks that `block` places, drawn by `choose`, and
    those of `declared`, the children that `block`'s target declares, that
    the build would give too (`_unplaced`). Each placed occurrence resolves
    through `choose` (using `Block.child_fields` when present) before
    deduplicating by `(chosen.field, generator, parameters)` so two child
    fields sharing identical parameter values keep distinct bindings."""
    found: dict[tuple[str | None, int, bytes], ChildCell] = {}
    alternatives: list[ChildCell] = []
    for instance, child in block.blocks.items():
        origin = child.origin
        if origin is None:
            continue
        chosen = choose(block, instance, child)
        if chosen is None:
            continue
        dedup_key = (chosen.field, *_key(origin.generator, origin.parameters))
        if dedup_key in found:
            continue
        nested_cells = _drawn(child, pdk, chosen.choose, chosen.children)
        cell = chosen.layout(
            origin.parameters,
            pdk,
            nested_cells,
        )
        _verify_nested_child_interfaces(
            child,
            pdk,
            chosen.physical_interface,
            nested_cells,
            chosen.target_label or f"{chosen.layout.name}, drawn in this process",
        )
        library = cell.library(pdk.name)
        found[dedup_key] = ChildCell(
            origin.generator,
            origin.parameters,
            library,
            f"{chosen.layout.name}, drawn in this process",
            field=chosen.field,
            target_label=chosen.target_label,
            physical_interface=chosen.physical_interface,
            expected_identity=chosen.expected_identity,
        )
        for alt in chosen.alternatives:
            alt_children = _drawn(child, pdk, _declared(alt.children), alt.children)
            alt_cell = alt.layout(origin.parameters, pdk, alt_children)
            _verify_nested_child_interfaces(
                child,
                pdk,
                alt.physical_interface,
                alt_children,
                alt.target_label
                or f"{alt.layout.name}, drawn in this process ({alt.field})",
            )
            alternatives.append(
                ChildCell(
                    origin.generator,
                    origin.parameters,
                    alt_cell.library(pdk.name),
                    f"{alt.layout.name}, drawn in this process ({alt.field})",
                    field=None,
                    target_label=alt.target_label,
                    physical_interface=alt.physical_interface,
                    expected_identity=alt.expected_identity,
                )
            )
    collected = [*found.values(), *alternatives]
    return ChildCells([*collected, *_unplaced(block, pdk, declared, found, collected)])


def _unplaced(
    block: Block,
    pdk: Pdk,
    declared: tuple[ChildLayout, ...],
    found: Mapping[tuple[str | None, int, bytes], ChildCell],
    collected: Sequence[ChildCell],
) -> list[ChildCell]:
    """The cells of the children in `declared` that no instance of `block`
    was drawn from (`found`), but whose generator made one of the blocks
    that it places, drawn at the parameters of their fields of `block`'s,
    each given by its module alone, where it is one that `block` places.
    The build gives a parent's draw step every declared child's cells, and
    a row of cells refuses two different cells of one module (the crate
    `child_cells`' `Children::of_module`): a child declared at parameters that draw a
    module's other cells, beside the one that the schematic places, is
    refused in a tool's process too, as the build refuses it."""
    given = block.origin.parameters if block.origin is not None else None
    if given is None or not declared:
        return []
    placed = {
        id(child.origin.generator)
        for child in block.blocks.values()
        if child.origin is not None
    }
    modules = {child.name for child in block.blocks.values()}
    drawn_fields = {f for f, _, _ in found if f is not None}
    extra: list[ChildCell] = []
    for declared_child in declared:
        if declared_child.field in drawn_fields:
            continue
        generator = declared_child.layout.schematic
        if id(generator) not in placed:
            continue
        descriptor = given.DESCRIPTOR
        assert descriptor is not None
        field = descriptor.fields_by_name.get(declared_child.field)
        if (
            field is None
            or field.message_type is not generator.parameters_type.DESCRIPTOR
            or not given.HasField(declared_child.field)
        ):
            continue
        parameters = getattr(given, declared_child.field)
        key = _key(generator, parameters)
        if (declared_child.field, *key) in found or (None, *key) in found:
            continue
        child = generator(parameters, pdk)
        nested_cells = _drawn(
            child,
            pdk,
            _declared(declared_child.children),
            declared_child.children,
        )
        cell = declared_child.layout(
            parameters,
            pdk,
            nested_cells,
        )
        _verify_nested_child_interfaces(
            child,
            pdk,
            declared_child.physical_interface,
            nested_cells,
            declared_child.target_label
            or f"{declared_child.layout.name}, drawn in this process "
            f"({declared_child.field})",
        )
        library = cell.library(pdk.name)
        if library.top in modules:
            candidate = ChildCell.of_library(
                library,
                f"{declared_child.layout.name}, drawn in this process "
                f"({declared_child.field})",
                field=declared_child.field,
                target_label=declared_child.target_label,
                physical_interface=declared_child.physical_interface,
                expected_identity=declared_child.expected_identity,
            )
            if any(
                existing.library == library
                and _same_public_semantics(existing, candidate)
                and _expected_bytes(existing) == _expected_bytes(candidate)
                and effective_target_label(existing)
                == effective_target_label(candidate)
                for existing in collected
            ):
                continue
            extra.append(candidate)
    return extra


def draw(
    layout: Drawer,
    parameters: Message,
    pdk: Pdk,
    layouts: Iterable[Drawer] | Sequence[ChildLayout],
) -> Drawing:
    """`layout`'s layout drawn afresh from `parameters` on `pdk`
    (`Drawer.draw`), the blocks that it places drawn first in this
    process by `layouts`, as `drawn` draws them: for a tool or a test that
    draws a parent in its process."""
    return layout.draw(
        parameters, pdk, drawn(layout.schematic(parameters, pdk), pdk, layouts)
    )
