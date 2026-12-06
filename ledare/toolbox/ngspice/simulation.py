# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The ngspice simulator's own configuration of a PDK
(ledare/toolbox/ngspice/simulation.proto), which the simulator's compile
program is given (`--simulation`, `PdkManifest.compile_files`), for the tests
that read it in their own process: the deck compiler's, the netlister's and
the model copies' tests, which make a PDK of a configuration of their own
(`with_simulation`) or read a loaded PDK's (`simulation_of`).

The simulator's format, which no framework code reads, so that this module
is the toolbox's and its tests' alone (decisions/pdks_and_tools.md,
"`Simulation` is the ngspice simulator's own format").
"""

from __future__ import annotations

import atexit
import hashlib
import shutil
import tempfile
from dataclasses import dataclass, field, fields
from pathlib import Path

from google.protobuf.message import Message

from ledare.pdk import cell_devices_pb2, manifest_pb2, pdk_pb2, simulator_facts_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.spice import card_format_pb2

# The compile program's flags of the configuration, of the cards' facts and
# of the cells' devices among its files.
_FLAG = "--simulation"
_CARDS = "--spice-card-format"
_CELLS = "--cell-devices"
_FACTS = "--facts"


@dataclass(frozen=True)
class _Given(pdk_lib.Pdk):
    """A PDK of the simulator's configuration that it was made with, and of
    the cards' facts, where it was made with them (`with_simulation`)."""

    simulation: simulation_pb2.Simulation = field(
        default_factory=simulation_pb2.Simulation, repr=False, compare=False
    )
    cards: card_format_pb2.CardFormat | None = field(
        default=None, repr=False, compare=False
    )
    cells: cell_devices_pb2.CellDevices | None = field(
        default=None, repr=False, compare=False
    )


# Each configuration that a manifest names, by the manifest's kind of path
# and its path, loaded on first use, so that a program reads each file once;
# and each file of cards' facts alike.
_LOADED: dict[tuple[int, str], simulation_pb2.Simulation] = {}
_LOADED_CARDS: dict[tuple[int, str], card_format_pb2.CardFormat] = {}


def with_simulation(
    of: pdk_pb2.Pdk | pdk_lib.Pdk,
    simulation: simulation_pb2.Simulation,
    cards: card_format_pb2.CardFormat | None = None,
    cells: cell_devices_pb2.CellDevices | None = None,
) -> pdk_lib.Pdk:
    """A PDK of `simulation`, its simulator's configuration, of `cards`, its
    cards' facts, and of `cells`, its subcircuit cells' devices, where
    given: of `of`, a descriptor, without a manifest, of what a program was
    given, as the runner's files give them, or of a test's own; or of `of`,
    a PDK, with its descriptor, its manifest and its simulator's facts, as a
    test changes a loaded PDK's configuration, whose cards' facts and cells'
    devices are its manifest's where they aren't given, as a test adds a
    cell of its own models (`cells_of`), and whose simulator's facts are
    the ones that it holds, where it holds them, as a test states its own
    (`pdk.simulator_facts_of`)."""
    if isinstance(of, pdk_pb2.Pdk):
        return _Given(of, simulation=simulation, cards=cards, cells=cells)
    kept = {found.name: getattr(of, found.name) for found in fields(pdk_lib.Pdk)}
    manifest = kept.get("_manifest")
    if manifest is not None:
        kept["_manifest"] = _given_files(
            manifest, of.descriptor, simulation, cards, cells, kept.get("_facts")
        )
    return _Given(**kept, simulation=simulation, cards=cards, cells=cells)


# The directory of the files that `with_simulation` gives a PDK's compile
# program in place of its manifest's, made at its first use and removed as
# the process exits.
_GIVEN: list[Path] = []


def _given(name: str, message: Message) -> str:
    """The absolute path of a file of `message`'s bytes, named by `name` and
    their digest, in the process's own directory of given files: a path that
    a manifest's resolver takes as it is, whatever its kind of paths."""
    if not _GIVEN:
        made = Path(tempfile.mkdtemp(prefix="ledare-given-"))
        atexit.register(shutil.rmtree, made, ignore_errors=True)
        _GIVEN.append(made)
    data = message.SerializeToString(deterministic=True)
    path = _GIVEN[0] / f"{name}-{hashlib.sha256(data).hexdigest()}.binpb"
    if not path.exists():
        path.write_bytes(data)
    return str(path)


def _given_files(
    manifest: manifest_pb2.PdkManifest,
    descriptor: pdk_pb2.Pdk,
    simulation: simulation_pb2.Simulation,
    cards: card_format_pb2.CardFormat | None,
    cells: cell_devices_pb2.CellDevices | None,
    facts: simulator_facts_pb2.SimulatorFacts | None,
) -> manifest_pb2.PdkManifest:
    """`manifest`, its descriptor `descriptor`, and its compile program given
    `simulation` (`--simulation`), and `cards` (`--spice-card-format`),
    `cells` (`--cell-devices`) and `facts` (`--facts`, its planning's facts
    too) where given, each as a file of its own, so that the in-process
    adapter (ledare/sim/kernel.py) compiles with what a test changed of a
    loaded PDK, as a pool's compile action does with the files that its PDK
    names."""
    found = manifest_pb2.PdkManifest()
    found.CopyFrom(manifest)
    found.descriptor = _given("descriptor", descriptor)
    for given in found.compile_files:
        if given.flag == _FLAG:
            given.path = _given("simulation", simulation)
        elif given.flag == _CARDS and cards is not None:
            given.path = _given("spice_card_format", cards)
        elif given.flag == _CELLS and cells is not None:
            given.path = _given("cell_devices", cells)
        elif given.flag == _FACTS and facts is not None:
            given.path = _given("simulator_facts", facts)
    if facts is not None:
        found.simulator_facts = _given("simulator_facts", facts)
    return found


def cells_of(pdk: pdk_lib.Pdk) -> cell_devices_pb2.CellDevices:
    """The devices of `pdk`'s subcircuit cells, which its compile program is
    given (`--cell-devices`): the ones that it was made with
    (`with_simulation`), else its manifest's. Raises ValueError where the
    manifest gives it none, or more than one."""
    if isinstance(pdk, _Given) and pdk.cells is not None:
        return pdk.cells
    manifest = pdk_lib.manifest_of(pdk)
    named = [found.path for found in manifest.compile_files if found.flag == _CELLS]
    if len(named) != 1:
        raise ValueError(
            f"{manifest.name}'s compile program is given {len(named)} files of "
            f"{_CELLS}, not one"
        )
    path = pdk_lib.resolve(pdk, named[0], f"compile_files[{_CELLS}]")
    return cell_devices_pb2.CellDevices.FromString(path.read_bytes())


def cards_of(pdk: pdk_lib.Pdk) -> card_format_pb2.CardFormat:
    """The cards' facts of `pdk`, how its devices are written as SPICE cards
    (ledare/toolbox/spice/card_format.proto): the ones that it was made with
    (`with_simulation`), else its manifest's (`spice_card_format`), loaded on
    first use, which its compile program is given (`--spice-card-format`)."""
    if isinstance(pdk, _Given) and pdk.cards is not None:
        return pdk.cards
    manifest = pdk_lib.manifest_of(pdk)
    key = (manifest.path_kind, manifest.spice_card_format)
    found = _LOADED_CARDS.get(key)
    if found is None:
        found = card_format_pb2.CardFormat.FromString(
            pdk_lib.spice_card_format_path(pdk).read_bytes()
        )
        _LOADED_CARDS[key] = found
    return found


def simulation_of(pdk: pdk_lib.Pdk) -> simulation_pb2.Simulation:
    """The simulator's configuration of `pdk`: the one that `pdk` was made
    with (`with_simulation`), else the one that its manifest gives its
    compile program (`--simulation`), loaded on first use. Raises ValueError
    where the manifest gives it none, or more than one."""
    if isinstance(pdk, _Given):
        return pdk.simulation
    manifest = pdk_lib.manifest_of(pdk)
    named = [found.path for found in manifest.compile_files if found.flag == _FLAG]
    if len(named) != 1:
        raise ValueError(
            f"{manifest.name}'s compile program is given {len(named)} files of "
            f"{_FLAG}, not one"
        )
    key = (manifest.path_kind, named[0])
    found = _LOADED.get(key)
    if found is None:
        path = pdk_lib.resolve(pdk, named[0], f"compile_files[{_FLAG}]")
        found = simulation_pb2.Simulation.FromString(path.read_bytes())
        _LOADED[key] = found
    return found
