# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Turns circuits (circuit.proto) into hierarchical SPICE netlists for ngspice.

Every module except the top one becomes a `.subckt`. The top module must be a
testbench; its devices are written at the top level, and the net of its
GROUND port becomes SPICE node 0. Each module's lines are
ledare/sim/spice_writer.py's (`module_lines`), which writes a layout's
reference netlist too (`subcircuits`) and deals no sample's values: the
dealing is here (`_Mismatch`), so that what writes a layout carries none
of it.

For a Monte Carlo sample, each device of a cell that varies gets its random
values as instance parameters, which a `mismatch.Dealer` deals by the
device's identity (see ledare/sim/mismatch.py), and a module placed at
several paths is written once per path, as each has devices of its own. A
cell whose mismatch Ledare estimates (`mismatch.Estimated`) varies too, by
the estimate's coefficient, or the block's own in its place, which its
instances' values carry; where the block declines the estimate, the cell
doesn't vary, and the netlist is the one without the estimate.

An extracted module that has the scale of Ledare's estimate of each
finger's stress, which a spec check gives it from the block's choice, has
it written on each instance of a cell of the PDK's MOSFET classes, whose
subcircuits in Ledare's copies of the models take it (see
ledare/sim/stress.py).
"""

from __future__ import annotations

from collections import Counter, defaultdict
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import replace

from ledare.circuit import circuit_pb2, external_spice
from ledare.pdk import pdk_pb2
from ledare.sim import mismatch
from ledare.sim.gradient import Gradient, Place
from ledare.sim.mismatch import Dealer, Estimated, Unit
from ledare.sim.spice_writer import (
    Mosfets,
    NetlistError,
    Stressed,
    device_units,
    module_lines,
    parsed,
    subckt_names,
)


class _Mismatch:
    """What a netlist of a Monte Carlo sample deals: the random parameters of
    each cell that varies, by cell, those of Ledare's estimates with their
    coefficients, and the units of the extracted modules, by module; and
    the cells of the estimates that the block declines, which it deals
    nothing of."""

    def __init__(
        self,
        dealer: Dealer,
        pdk: pdk_pb2.Pdk,
        units: Mapping[str, Sequence[Unit]],
        estimated: Sequence[Estimated] = (),
    ) -> None:
        self.dealer = dealer
        # The form of each cell's mismatch that the copy of the models adds
        # (`MismatchCell.added`) or puts back (`MismatchCell.restored`).
        forms = {
            c.cell.lower(): getattr(c, form)
            for c in pdk.simulation.mismatch_cells
            if (form := c.WhichOneof("form")) is not None
        }
        self.parameters = {
            c.cell.lower(): list(c.parameters) for c in pdk.simulation.mismatch_cells
        }
        for cell, form in forms.items():
            self.parameters[cell].append(form.parameter)
        # The parameter that counts an instance's units, by the cell whose
        # mismatch the copy of the models adds or puts back, or whose
        # mismatch Ledare estimates.
        self.parallel = {cell: form.parallel for cell, form in forms.items()}
        # The cells whose mismatch the copy adds, as the descriptor names
        # them, by their names in lower case.
        self.added = {
            c.cell.lower(): c.cell
            for c in pdk.simulation.mismatch_cells
            if c.HasField("added")
        }
        # Ledare's estimates, by their cells, which the descriptor doesn't
        # list (ledare/pdk/estimates_test.py), and those that the block
        # declines, whose cells don't vary.
        self.estimated: dict[str, Estimated] = {}
        self.declined: dict[str, Estimated] = {}
        for estimate in estimated:
            cell = estimate.cell.lower()
            if (
                cell in self.parameters
                or cell in self.estimated
                or cell in self.declined
            ):
                raise NetlistError(
                    f"{estimate.name} estimates the mismatch of {estimate.cell}, "
                    "which another mismatch varies already"
                )
            if estimate.scale is None:
                self.declined[cell] = estimate
                continue
            self.estimated[cell] = estimate
            self.parameters[cell] = [estimate.parameter]
            self.parallel[cell] = estimate.parallel
        self.units = units
        # The cells that Magic extracts devices as, by the schematic's.
        self.extracted = {
            c.extracted_cell.lower(): c.cell.lower()
            for c in pdk.capacitor_classes
            if c.extracted_cell
        }

    def varies(self, cell: str) -> bool:
        return cell.lower() in self.parameters

    def varies_extracted(self, cell: str) -> bool:
        """Whether a device that an extracted netlist names `cell` varies."""
        return self.varies(self.extracted.get(cell.lower(), cell.lower()))

    def params(self, cell: str, device: str, indices: Iterable[int]) -> str:
        """The instance parameters of `cell`'s random values for the units
        `indices` of `device`, a path of instances: " mm_vth0={...} ...", or
        "" for a cell that doesn't vary, each by its estimate's coefficient
        where Ledare estimates it; and of a cell whose mismatch the copy of
        the models adds or puts back, or Ledare estimates, how many units
        the instance is."""
        indices = list(indices)
        cell = cell.lower()
        estimate = self.estimated.get(cell)
        scale = estimate.scale if estimate is not None else None
        dealt = "".join(
            f" mm_{parameter}="
            + self.dealer.deal(
                [mismatch.unit(device, i, parameter) for i in indices], scale
            )
            for parameter in self.parameters.get(cell, ())
        )
        if estimate is not None:
            self.dealer.estimates.add(estimate.name)
        if cell in self.added:
            self.dealer.added.add(self.added[cell])
        parallel = self.parallel.get(cell)
        return dealt + (f" {parallel}={len(indices)}" if parallel else "")

    def note_declined(self, package: circuit_pb2.Package) -> None:
        """Keeps in the dealer each estimate that the block declines whose
        cell a schematic's module that the top places has a device of,
        though it deals nothing of it, so that a report can say which tests
        would rest on it but for the decline; of an extracted module, its
        units do (`declined_unit`), as a dummy is none."""
        if not self.declined:
            return
        modules = {m.name: m for m in package.modules}
        placed: list[str] = [package.top]
        seen: set[str] = set()
        while placed:
            name = placed.pop()
            if name in seen:
                continue
            seen.add(name)
            module = modules[name]
            if module.WhichOneof("body") != "netlist":
                continue
            placed += [instance.module for instance in module.netlist.instances]
            for device in module.netlist.devices:
                units = device_units(device)
                if units is not None:
                    self.declined_unit(units[0])

    def declined_unit(self, cell: str) -> bool:
        """Whether `cell` is of an estimate that the block declines, which
        the dealer then keeps that the circuit has a unit of."""
        estimate = self.declined.get(cell.lower())
        if estimate is not None:
            self.dealer.estimates.add(estimate.name)
        return estimate is not None

    def deal(
        self,
        module: str,
        spice: external_spice.Spice,
        cards: list[list[str]],
        prefix: str,
    ) -> None:
        """Writes on each of `cards`, the words of `spice`'s element cards,
        that is a unit (`Block.units`) its random values; `prefix` is the
        path of the module's instance. A device of a cell that varies that
        is no unit, a dummy, has none: 0, the models' nominal values
        (`spice_writer.Sample.deal`)."""
        units = self.units.get(module)
        if units is None:
            varying = [
                card.name
                for card in spice.cards
                if card.name[0] == "X" and self.varies_extracted(card.cell)
            ]
            if varying:
                raise NetlistError(
                    f"{module} is simulated with mismatch, but without the units "
                    f"of its devices ({', '.join(varying[:3])}, ...), which a "
                    "Monte Carlo sample deals its random values by: they come "
                    "from the block's layout generator (ledare/layout/places.py)"
                )
            return
        by_instance = {u.instance: u for u in units}
        for index, card in enumerate(spice.cards):
            unit = by_instance.pop(card.name, None)
            if unit is None:
                continue
            cell = card.cell.lower()
            if (
                card.name[0] != "X"
                or self.extracted.get(cell, cell) != unit.cell.lower()
            ):
                raise NetlistError(
                    f"{module}: {card.name} is {card.cell}, but its unit is of "
                    f"{unit.device}, {unit.cell}"
                )
            params = self.params(unit.cell, prefix + unit.device, [unit.index])
            if not params and not self.declined_unit(unit.cell):
                raise NetlistError(
                    f"{module}: {card.name}, a unit of {unit.device}, is of "
                    f"{unit.cell}, which the PDK doesn't list as varying"
                )
            cards[index] = [*cards[index], *params.split()]
        if by_instance:
            raise NetlistError(
                f"{module} has no device {', '.join(sorted(by_instance))}, which "
                "have units"
            )


def _varies(
    module: circuit_pb2.Module,
    modules: Mapping[str, circuit_pb2.Module],
    mismatch: _Mismatch,
) -> bool:
    """Whether `module`, or a module it places, has devices of a cell that
    varies; a module of SPICE text may."""
    if module.WhichOneof("body") != "netlist":
        return True
    for device in module.netlist.devices:
        units = device_units(device)
        if units is not None and mismatch.varies(units[0]):
            return True
    return any(
        _varies(modules[i.module], modules, mismatch) for i in module.netlist.instances
    )


def _per_instance(
    package: circuit_pb2.Package, mismatch: _Mismatch
) -> tuple[circuit_pb2.Package, dict[str, str], dict[str, str]]:
    """`package` with each module that has devices of a cell that varies
    written once per path of instances that places it, as each instance
    deals its own random values: `<module>__DUT_X1` for the module of
    instance X1 of DUT, but a module placed once keeps its name. And the
    path of each module's instance ("DUT/X1"; "" for the top), and the
    module that it is a copy of, by the name it is written as."""
    modules = {m.name: m for m in package.modules}
    count: dict[str, int] = defaultdict(int)

    def counted(module: circuit_pb2.Module) -> None:
        if module.WhichOneof("body") != "netlist":
            return
        for instance in module.netlist.instances:
            count[instance.module] += 1
            counted(modules[instance.module])

    counted(modules[package.top])
    written: dict[str, circuit_pb2.Module] = {}
    paths: dict[str, str] = {}
    origins: dict[str, str] = {}

    def own(module: circuit_pb2.Module, path: str) -> str:
        if path and not _varies(module, modules, mismatch):
            return module.name
        name = module.name
        if count[module.name] > 1:
            if module.WhichOneof("body") != "netlist":
                raise NetlistError(
                    f"{module.name}, a module of SPICE text, is placed "
                    f"{count[module.name]} times, but a Monte Carlo sample deals "
                    "each instance's random values on its devices' lines"
                )
            name = f"{module.name}__{path.replace('/', '_')}"
            if name in modules:
                raise NetlistError(
                    f"{module.name} at {path} would be {name}, a module of the circuit"
                )
        copy = circuit_pb2.Module()
        copy.CopyFrom(module)
        copy.name = name
        if copy.WhichOneof("body") == "netlist":
            for instance in copy.netlist.instances:
                inner = f"{path}/{instance.name}" if path else instance.name
                instance.module = own(modules[instance.module], inner)
        if name in written:
            raise NetlistError(f"{name} is written twice under mismatch")
        written[name] = copy
        paths[name] = path
        origins[name] = module.name
        return name

    own(modules[package.top], "")
    result = circuit_pb2.Package(top=package.top)
    for module in package.modules:
        if module.name in written:
            result.modules.append(written.pop(module.name))
        elif count[module.name] <= 1 or not _varies(module, modules, mismatch):
            # A module without devices that vary, or that nothing places.
            result.modules.append(module)
    result.modules.extend(written.values())
    return result, paths, origins


def _has_mosfets(
    module: circuit_pb2.Module, modules: Mapping[str, circuit_pb2.Module]
) -> bool:
    """Whether `module`, or a module it places, has MOSFETs, as far as its
    netlist says (a module of SPICE text says nothing)."""
    if module.WhichOneof("body") != "netlist":
        return False
    return any(d.HasField("mosfet") for d in module.netlist.devices) or any(
        _has_mosfets(modules[i.module], modules) for i in module.netlist.instances
    )


def _placed(
    package: circuit_pb2.Package, places: Mapping[str, Sequence[Place]]
) -> tuple[circuit_pb2.Package, dict[str, list[Place]]]:
    """`package` with the modules of the blocks that a placed module places
    written once per instance, as their fingers are at different places
    (`<module>__X1`, `<module>__X1_X3`), and the places of each placed
    module's own fingers, by module, with the devices' paths taken off
    (`Place.device` "X1/M1" is M1 of `<module>__X1`). Two copies of one
    name, as of two placed modules that place a module at the same path,
    are an error."""
    modules = {m.name: m for m in package.modules}
    fingers: dict[str, list[Place]] = {}
    written: dict[str, circuit_pb2.Module] = {}
    # The placed module and the path of each copy, by its name.
    copied: dict[str, tuple[str, str]] = {}
    for name, placed in places.items():
        module = modules.get(name)
        if module is None:
            raise NetlistError(f"the circuit has no module {name}, which has places")
        if module.WhichOneof("body") != "netlist":
            fingers[name] = list(placed)
            continue
        by_path: dict[str, list[Place]] = defaultdict(list)
        for place in placed:
            path, _, device = place.device.rpartition("/")
            by_path[path].append(replace(place, device=device))

        def unshared(module: circuit_pb2.Module, path: str) -> circuit_pb2.Module:
            copy = circuit_pb2.Module()
            copy.CopyFrom(module)
            for instance in copy.netlist.instances:
                inner = f"{path}/{instance.name}" if path else instance.name
                block = modules[instance.module]
                if not _has_mosfets(block, modules):
                    continue
                own = unshared(block, inner)
                own.name = f"{block.name}__{inner.replace('/', '_')}"
                if own.name in copied:
                    other, other_path = copied[own.name]
                    raise NetlistError(
                        f"{name} places {block.name} as {inner}, and {other} as "
                        f"{other_path}: under a gradient both would be {own.name}"
                    )
                if own.name in modules:
                    raise NetlistError(
                        f"{name} places {block.name} as {inner}, which under a "
                        f"gradient would be {own.name}, a module of the circuit"
                    )
                copied[own.name] = (name, inner)
                written[own.name] = own
                fingers[own.name] = by_path.pop(inner, [])
                instance.module = own.name
            return copy

        written[name] = unshared(module, "")
        fingers[name] = by_path.pop("", [])
        if by_path:
            raise NetlistError(
                f"{name} places no block {', '.join(sorted(by_path))} with MOSFETs, "
                "whose fingers have places"
            )
    result = circuit_pb2.Package(top=package.top)
    for module in package.modules:
        result.modules.append(written.pop(module.name, module))
    result.modules.extend(written.values())
    return result, fingers


def circuit(
    package: circuit_pb2.Package,
    pdk: pdk_pb2.Pdk | None,
    gradient: Gradient | None = None,
    places: Mapping[str, Sequence[Place]] | None = None,
    dealer: Dealer | None = None,
    units: Mapping[str, Sequence[Unit]] | None = None,
    # A sample's, which the simulator gives from its condition; only a
    # `dealer` deals them.
    estimated: Sequence[Estimated] = (),
    stress_scales: Mapping[str, float] | None = None,
    stressed: list[Stressed] | None = None,
    counted: list[Mosfets] | None = None,
    devices: list[str] | None = None,
    cell_devices: Mapping[str, Sequence[str]] | None = None,
) -> str:
    """The SPICE text of a package's circuit: subcircuits, then the top module.

    The result has no title line, analyses or model includes; see
    `ledare/sim/simulator.py`.

    With a `gradient`, the fingers of the modules that `places` names (the
    places of the fingers of each module's MOSFETs and of the blocks it
    places, from its cell's centre) are shifted by it (see
    ledare/sim/gradient.py). A schematic module's MOSFETs are written a
    finger at a time, `XM1_f0` to `XM1_f<n-1>`, each shifted, and so are
    those of the blocks it places, in a subcircuit for each instance, as
    their fingers are at different places. A module of extracted SPICE has
    a device per finger, which `Place.instance` names, and each is shifted
    on its line.

    With a `dealer`, for a Monte Carlo sample, each device of a cell that
    varies gets its random values as instance parameters of the deck's,
    which `dealer` allocates by the device's identity (see
    ledare/sim/mismatch.py): a schematic module's devices by their paths
    of instances, each module that has them written once per path; an
    extracted module's by `units`, by module. The devices of the cells of
    `estimated`, Ledare's estimates of a mismatch that their models don't
    draw, vary too, by each estimate's coefficient, or the block's own in
    its place, but where the block declines it; `dealer` keeps which of
    them the circuit has units of, as it keeps those of a cell whose
    mismatch the copy of the models adds.

    Each module of extracted SPICE that `stress_scales` gives a scale of
    Ledare's estimate of each finger's stress, by module, has it on each
    of its MOSFETs' instances (`stress.PARAMETER`), which the PDK's
    subcircuits in Ledare's copies of the models take
    (`Simulation.stress_subcircuits`), and what each such module's text
    has of it is appended to `stressed` (spice_writer.py's `_stress`). On such a PDK an
    instance of SPICE text without a scale is an error. A schematic
    module's MOSFETs get none: their subcircuits take 0, which moves
    nothing, as their instances have no sa or sb either.

    A module of SPICE text is parsed by a strict grammar of what its
    producers write, with the cells of `pdk`'s classes and their
    parameters (ledare/circuit/external_spice.py), which refuses
    anything else, and the netlister writes the cards that it parsed, with
    its rewrites, never the text as it is.

    The MOSFET instances that the circuit has, each module's times the times
    that it places the module, are appended to `counted` (`Mosfets`).

    The devices of the flattened circuit that aren't an extraction's
    parasitics are appended to `devices`, by the names that ngspice gives
    them, in lower case: of each instance of a PDK's subcircuit, the devices
    that ngspice builds of its cell, which `cell_devices` gives by the
    cell's name in lower case (the PDK's `<pdk>_cell_devices.txtpb`), as
    "m.xdut.xm1.m0", and every other device line, as "r.xdut.r1" or, in the
    top module, "rload"; never a module of SPICE text's R or C card.
    """
    fingers: dict[str, list[Place]] = {}
    scales = dict(stress_scales or {})
    if gradient is not None:
        package, fingers = _placed(package, places or {})
    mismatch: _Mismatch | None = None
    paths: dict[str, str] = {}
    if dealer is not None:
        if pdk is None:
            raise NetlistError("a Monte Carlo sample needs a PDK")
        mismatch = _Mismatch(dealer, pdk, units or {}, estimated)
        mismatch.note_declined(package)
        package, paths, origins = _per_instance(package, mismatch)
        # A module placed at several paths is written once per path: each
        # copy has the places of the module's fingers (`_places` in the
        # simulator gives every block of one module the same).
        for name, original in origins.items():
            if name not in fingers and original in fingers:
                fingers[name] = fingers[original]
            if name not in scales and original in scales:
                scales[name] = scales[original]
    ports = {m.name: [p.name for p in m.ports] for m in package.modules}
    subckts = subckt_names(package)
    top = next((m for m in package.modules if m.name == package.top), None)
    if top is None:
        raise NetlistError(f"package has no top module {package.top!r}")
    if top.kind != circuit_pb2.Module.TESTBENCH:
        raise NetlistError(f"top module {top.name} is not a testbench")
    lines: list[str] = []
    each: dict[str, Mosfets] = {}
    written: dict[str, list[tuple[str, str]]] = {}
    for module in package.modules:
        if module.name != package.top:
            own = module_lines(
                module,
                pdk,
                ports,
                subckts,
                top=False,
                fingers=fingers.get(module.name),
                gradient=gradient,
                mismatch=mismatch if module.name in paths else None,
                path=paths.get(module.name, ""),
                stress_scale=scales.pop(module.name, None),
                stressed=stressed,
                counted=each,
            )
            lines.extend(own)
            lines.append("")
            if devices is not None:
                written[module.name] = _lines_devices(module, own, pdk)
    if scales:
        raise NetlistError(
            f"the circuit has no module of SPICE text {', '.join(sorted(scales))}, "
            "which has a scale of the estimate of the stress"
        )
    own = module_lines(
        top,
        pdk,
        ports,
        subckts,
        top=True,
        fingers=fingers.get(top.name),
        gradient=gradient,
        mismatch=mismatch,
        counted=each,
    )
    lines.extend(own)
    if devices is not None:
        written[top.name] = _lines_devices(top, own, pdk)
        devices.extend(_flattened(package, written, cell_devices or {}))
    if counted is not None:
        placed = _placements(package)
        counted.append(
            Mosfets(
                sum(found.instances * placed[name] for name, found in each.items()),
                sum(found.fingers * placed[name] for name, found in each.items()),
            )
        )
    return "\n".join(lines) + "\n"


def _lines_devices(
    module: circuit_pb2.Module, lines: Sequence[str], pdk: pdk_pb2.Pdk | None
) -> list[tuple[str, str]]:
    """The SPICE name and the cell of each element or instance that
    `module`'s `lines` write (`module_lines`), "" for an element of SPICE's
    own: an X line's cell is its last word before its parameters, a PDK's
    cell or a module's subcircuit; of a module of SPICE text, its X and D
    cards alone, as it parsed them, never its R and C cards, its
    extraction's parasitics."""
    if module.WhichOneof("body") == "external_spice":
        spice = parsed(module.name, module.external_spice.spice, pdk)
        return [
            (card.name, card.cell if card.kind.upper() == "X" else "")
            for card in spice.cards
            if card.kind.upper() in "XD"
        ]
    found: list[tuple[str, str]] = []
    for line in lines:
        words = line.split()
        if not words or words[0][0] in ".*":
            continue
        if words[0][0] in "Xx":
            positional = [word for word in words if "=" not in word]
            found.append((words[0], positional[-1]))
        else:
            found.append((words[0], ""))
    return found


def _flattened(
    package: circuit_pb2.Package,
    written: Mapping[str, Sequence[tuple[str, str]]],
    cell_devices: Mapping[str, Sequence[str]],
) -> list[str]:
    """The devices of the flattened circuit of `package`, of what its
    modules' lines wrote, `written` (`_lines_devices`), as `circuit` gives
    them: an X line is an instance of a module's subcircuit, whose devices
    are its own, or of a PDK's cell, of which ngspice builds the devices
    that `cell_devices` lists, none of a cell that it doesn't."""
    placed = {
        subckt.lower(): module for module, subckt in subckt_names(package).items()
    }
    found: list[str] = []

    def walk(name: str, path: list[str]) -> None:
        for spice, cell in written[name]:
            if spice[0] in "Xx" and cell.lower() in placed:
                walk(placed[cell.lower()], [*path, spice.lower()])
            elif spice[0] in "Xx":
                # A cell whose devices the PDK's file doesn't list, as a
                # test's own, has none here; each PDK's lists all of its
                # classes' (ledare/pdk/cell_devices_test.py).
                within = ".".join([*path, spice])
                found.extend(
                    f"{d[0]}.{within}.{d}".lower()
                    for d in cell_devices.get(cell.lower(), ())
                )
            elif path:
                found.append(f"{spice[0]}.{'.'.join(path)}.{spice}".lower())
            else:
                found.append(spice.lower())

    walk(package.top, [])
    return found


def _placements(package: circuit_pb2.Package) -> Counter[str]:
    """How many times the circuit of `package` places each of its modules,
    its top once: the number of its instances in the flattened circuit."""
    modules = {module.name: module for module in package.modules}
    placed: Counter[str] = Counter()

    def place(name: str, times: int) -> None:
        placed[name] += times
        module = modules[name]
        if module.WhichOneof("body") == "netlist":
            for instance in module.netlist.instances:
                place(instance.module, times)

    place(package.top, 1)
    return placed
