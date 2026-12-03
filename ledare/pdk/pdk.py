# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""PDK descriptors (ledare/pdk/pdk.proto) and access to PDK files.

Block code uses `Pdk` to get devices by class. Only the framework's simulation
and physical verification code uses `root`, which locates the PDK's files. A PDK's
answers to what sign-off checks beyond its descriptor's, which only checks
and tests read, are signoff.py's.
"""

from __future__ import annotations

import functools
import os
from dataclasses import dataclass, field
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters_pb2, units, units_pb2
from ledare import runfiles as ledare_runfiles
from ledare.circuit import circuit_pb2
from ledare.literals import spelled
from ledare.pdk import manifest_pb2, pdk_pb2
from ledare.quantity import quantity
from ledare.schematic import parts

# A length: a Length message, or an integer number of nanometers.
LengthLike = units_pb2.Length | int


def _nm(value: LengthLike) -> int:
    return value if isinstance(value, int) else units.length_nm(value)


class PdkError(ValueError):
    """A request the PDK cannot satisfy, e.g. a device below minimum size."""


@dataclass(frozen=True)
class Pdk:
    """A PDK variant, as seen by block code."""

    descriptor: pdk_pb2.Pdk
    _manifest: manifest_pb2.PdkManifest | None = field(
        default=None, repr=False, compare=False, hash=False
    )
    _execroot: Path | None = field(
        default=None, repr=False, compare=False, hash=False
    )

    @property
    def name(self) -> str:
        return self.descriptor.name

    @property
    def grid_nm(self) -> int:
        return self.descriptor.grid_nm

    def device_class(self, name: str) -> DeviceClass:
        """MOSFETs of a class, e.g. "core"."""
        for descriptor in self.descriptor.device_classes:
            if descriptor.name == name:
                return DeviceClass(self, descriptor)
        available = ", ".join(c.name for c in self.descriptor.device_classes)
        raise PdkError(
            f"{self.name} has no device class {spelled(name)} (it has: {available})"
        )

    def resistor_class(self, name: str) -> ResistorClass:
        for descriptor in self.descriptor.resistor_classes:
            if descriptor.name == name:
                return ResistorClass(self, descriptor)
        available = ", ".join(c.name for c in self.descriptor.resistor_classes)
        raise PdkError(
            f"{self.name} has no resistor class {spelled(name)} ({available})"
        )

    def capacitor_class(self, name: str) -> CapacitorClass:
        for descriptor in self.descriptor.capacitor_classes:
            if descriptor.name == name:
                return CapacitorClass(self, descriptor)
        available = ", ".join(c.name for c in self.descriptor.capacitor_classes)
        raise PdkError(
            f"{self.name} has no capacitor class {spelled(name)} ({available})"
        )

    def diode_class(self, name: str) -> DiodeClass:
        for descriptor in self.descriptor.diode_classes:
            if descriptor.name == name:
                return DiodeClass(self, descriptor)
        available = ", ".join(c.name for c in self.descriptor.diode_classes)
        raise PdkError(f"{self.name} has no diode class {spelled(name)} ({available})")

    def check_on_grid(self, what: str, value_nm: int) -> None:
        if value_nm % self.grid_nm != 0:
            raise PdkError(
                f"{what} of {value_nm} nm is not on the {self.grid_nm} nm grid "
                f"of {self.name}"
            )


@dataclass(frozen=True)
class DeviceClass:
    """MOSFETs that share an oxide and voltage rating."""

    pdk: Pdk
    descriptor: pdk_pb2.DeviceClass

    @property
    def name(self) -> str:
        return self.descriptor.name

    @property
    def nominal_supply(self) -> float:
        """The supply voltage the devices are rated for, in volts."""
        return quantity.value_in(self.descriptor.nominal_supply, "V")

    @property
    def min_length_nm(self) -> int:
        return max(
            self.descriptor.nmos.min_length_nm, self.descriptor.pmos.min_length_nm
        )

    @property
    def min_width_nm(self) -> int:
        return max(
            self.descriptor.nmos.min_finger_width_nm,
            self.descriptor.pmos.min_finger_width_nm,
        )

    def nmos(
        self, *, w: LengthLike, l: LengthLike, fingers: int = 1, multiplier: int = 1
    ) -> parts.Mosfet:
        """An NMOS transistor of total width `w`, split into `fingers`."""
        return self._mosfet(
            self.descriptor.nmos, circuit_pb2.NMOS, w, l, fingers, multiplier
        )

    def pmos(
        self, *, w: LengthLike, l: LengthLike, fingers: int = 1, multiplier: int = 1
    ) -> parts.Mosfet:
        """A PMOS transistor of total width `w`, split into `fingers`."""
        return self._mosfet(
            self.descriptor.pmos, circuit_pb2.PMOS, w, l, fingers, multiplier
        )

    def nmos_of(self, size: parameters_pb2.MosfetSize) -> parts.Mosfet:
        """An NMOS transistor of the size given in a block's parameters."""
        return self.nmos(
            w=size.w,
            l=size.l,
            fingers=size.fingers,
            multiplier=size.multiplier,
        )

    def pmos_of(self, size: parameters_pb2.MosfetSize) -> parts.Mosfet:
        """A PMOS transistor of the size given in a block's parameters."""
        return self.pmos(
            w=size.w,
            l=size.l,
            fingers=size.fingers,
            multiplier=size.multiplier,
        )

    def _mosfet(
        self,
        cell: pdk_pb2.MosfetCell,
        polarity: circuit_pb2.Polarity,
        w: LengthLike,
        l: LengthLike,
        fingers: int,
        multiplier: int,
    ) -> parts.Mosfet:
        width_nm, length_nm = _nm(w), _nm(l)
        if fingers < 1 or multiplier < 1:
            raise PdkError("fingers and multiplier must be at least 1")
        if width_nm % fingers != 0:
            raise PdkError(
                f"width {width_nm} nm cannot be split into {fingers} fingers"
            )
        finger_nm = width_nm // fingers
        self.pdk.check_on_grid(f"{cell.cell} finger width", finger_nm)
        self.pdk.check_on_grid(f"{cell.cell} length", length_nm)
        if length_nm < cell.min_length_nm:
            raise PdkError(
                f"{cell.cell} length {length_nm} nm is below the minimum "
                f"{cell.min_length_nm} nm"
            )
        if finger_nm < cell.min_finger_width_nm:
            raise PdkError(
                f"{cell.cell} finger width {finger_nm} nm is below the minimum "
                f"{cell.min_finger_width_nm} nm"
            )
        if cell.max_finger_width_nm and finger_nm > cell.max_finger_width_nm:
            raise PdkError(
                f"{cell.cell} finger width {finger_nm} nm is above the maximum "
                f"{cell.max_finger_width_nm} nm; use more fingers"
            )
        return parts.Mosfet(
            cell=cell.cell,
            device_class=self.name,
            polarity=polarity,
            finger_width_nm=finger_nm,
            length_nm=length_nm,
            fingers=fingers,
            multiplier=multiplier,
        )


@dataclass(frozen=True)
class ResistorClass:
    pdk: Pdk
    descriptor: pdk_pb2.ResistorClass

    def resistor(
        self, *, l: LengthLike, w: LengthLike | None = None, multiplier: int = 1
    ) -> parts.PdkResistor:
        """A resistor with pins a, b and body. `w` defaults to the minimum."""
        d = self.descriptor
        width_nm = (d.fixed_width_nm or d.min_width_nm) if w is None else _nm(w)
        length_nm = _nm(l)
        if d.fixed_width_nm and width_nm != d.fixed_width_nm:
            raise PdkError(f"{d.cell} must be {d.fixed_width_nm} nm wide")
        if width_nm < d.min_width_nm or length_nm < d.min_length_nm:
            raise PdkError(
                f"{d.cell} must be at least {d.min_width_nm} nm wide and "
                f"{d.min_length_nm} nm long"
            )
        self.pdk.check_on_grid(f"{d.cell} width", width_nm)
        self.pdk.check_on_grid(f"{d.cell} length", length_nm)
        return parts.PdkResistor(d.cell, d.name, width_nm, length_nm, multiplier)


@dataclass(frozen=True)
class CapacitorClass:
    pdk: Pdk
    descriptor: pdk_pb2.CapacitorClass

    def capacitor(
        self, *, w: LengthLike, l: LengthLike, multiplier: int = 1
    ) -> parts.PdkCapacitor:
        """A capacitor with pins a and b."""
        d = self.descriptor
        width_nm, length_nm = _nm(w), _nm(l)
        if width_nm < d.min_width_nm or length_nm < d.min_length_nm:
            raise PdkError(
                f"{d.cell} must be at least {d.min_width_nm} by {d.min_length_nm} nm"
            )
        if d.max_aspect_ratio and max(width_nm, length_nm) > (
            d.max_aspect_ratio * min(width_nm, length_nm)
        ):
            raise PdkError(
                f"{d.cell} must have aspect ratio at most {d.max_aspect_ratio:g}"
            )
        self.pdk.check_on_grid(f"{d.cell} width", width_nm)
        self.pdk.check_on_grid(f"{d.cell} length", length_nm)
        return parts.PdkCapacitor(d.cell, d.name, width_nm, length_nm, multiplier)


@dataclass(frozen=True)
class DiodeClass:
    pdk: Pdk
    descriptor: pdk_pb2.DiodeClass

    def diode(self, *, w: LengthLike, l: LengthLike) -> parts.PdkDiode:
        """A diode with pins a (its anode) and c (its cathode), its
        diffusion `w` by `l`."""
        d = self.descriptor
        width_nm, length_nm = _nm(w), _nm(l)
        if width_nm < d.min_width_nm or length_nm < d.min_length_nm:
            raise PdkError(
                f"{d.cell} must be at least {d.min_width_nm} by {d.min_length_nm} nm"
            )
        self.pdk.check_on_grid(f"{d.cell} width", width_nm)
        self.pdk.check_on_grid(f"{d.cell} length", length_nm)
        return parts.PdkDiode(d.cell, d.name, width_nm, length_nm)


def _execroot_for_run(manifest_path: Path) -> Path | None:
    """Under `bazel run` (where `BUILD_WORKING_DIRECTORY` is set), derives the
    Bazel execution root from a resolved `bazel-bin/...` manifest path so that
    `EXEC_PATH` manifests passed by a user still locate sibling outputs."""
    if not os.environ.get("BUILD_WORKING_DIRECTORY"):
        return None
    resolved = manifest_path.resolve()
    parts = resolved.parts
    if "bazel-out" in parts:
        idx = parts.index("bazel-out")
        if idx > 0:
            return Path(*parts[:idx])
    return None


def _resolve_manifest_path(
    manifest: manifest_pb2.PdkManifest,
    raw: str,
    what: str,
    *,
    is_models_dir: bool = False,
    execroot: Path | None = None,
) -> Path:
    if not raw:
        raise FileNotFoundError(f"PDK manifest for {manifest.name!r} has no {what}")
    if manifest.path_kind == manifest_pb2.PdkManifest.EXEC_PATH:
        path = Path(raw)
        if path.exists():
            return path
        if execroot is not None:
            candidate = execroot / raw
            if candidate.exists():
                return candidate
        raise FileNotFoundError(
            f"{raw} ({what} of {manifest.name!r}) does not exist"
        )
    if manifest.path_kind == manifest_pb2.PdkManifest.RLOCATION_PATH:
        files = runfiles.Create()
        if is_models_dir:
            # In runfiles-manifest mode (`--nobuild_runfile_links`), directory
            # tree artifacts are indexed by files inside them (`<dir>/PDK_ROOT`)
            # rather than the directory path alone.
            marker = files.Rlocation(f"{raw}/PDK_ROOT") if files is not None else None
            if marker is not None and Path(marker).exists():
                return Path(marker).parent
        located = files.Rlocation(raw) if files is not None else None
        if located is None or not Path(located).exists():
            raise FileNotFoundError(
                f"{raw} ({what} of {manifest.name!r}) is not in the runfiles; "
                "is the PDK file a dependency?"
            )
        return Path(located)
    raise ValueError(
        f"PDK manifest for {manifest.name!r} has unknown path_kind {manifest.path_kind}"
    )


def from_manifest(path: Path) -> Pdk:
    """Loads a PDK from a compiled `ledare.PdkManifest` `.binpb`."""
    manifest = manifest_pb2.PdkManifest.FromString(path.read_bytes())
    execroot = _execroot_for_run(path)
    descriptor_path = _resolve_manifest_path(
        manifest, manifest.descriptor, "descriptor", execroot=execroot
    )
    descriptor = pdk_pb2.Pdk.FromString(descriptor_path.read_bytes())
    return Pdk(descriptor, _manifest=manifest, _execroot=execroot)


def manifest_of(pdk: Pdk) -> manifest_pb2.PdkManifest:
    """The manifest attached to `pdk`, or raises FileNotFoundError if `pdk` was
    constructed without one."""
    if pdk._manifest is None:
        raise FileNotFoundError(
            f"{pdk.name!r} has no PDK manifest; load it with pdk.from_manifest "
            "(or ledare.pdk.testing.load in tests)"
        )
    return pdk._manifest


def resolve(
    pdk: Pdk, raw: str, what: str, *, is_models_dir: bool = False
) -> Path:
    """Resolves `raw`, a path recorded in `pdk`'s manifest, according to the
    manifest's `path_kind`."""
    return _resolve_manifest_path(
        manifest_of(pdk),
        raw,
        what,
        is_models_dir=is_models_dir,
        execroot=pdk._execroot,
    )


def cell_devices_path(pdk: Pdk) -> Path:
    """The compiled `ledare.CellDevices` `.binpb` file for `pdk`.

    For framework code only: block code must not read files.
    """
    manifest = manifest_of(pdk)
    return _resolve_manifest_path(
        manifest, manifest.cell_devices, "cell_devices", execroot=pdk._execroot
    )


def _runfile(path: str, *, own: bool = False) -> Path:
    files = runfiles.Create()
    if own:
        path = ledare_runfiles.own_path(path)
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{path} is not in the runfiles; is the PDK a dependency?"
        )
    return Path(located)


@functools.cache
def load(name: str) -> Pdk:
    """Loads the descriptor of PDK variant `name`, e.g. "sky130A":
    ledare/pdk/<name>.txtpb, compiled to the binary proto
    `<name>.binpb` (`<name>_descriptor_binpb` in BUILD.bazel), so that an
    edit of the textproto that changes no answer, as a comment's, reruns no
    program that loads it."""
    path = _runfile(f"ledare/pdk/{name}.binpb", own=True)
    return Pdk(pdk_pb2.Pdk.FromString(path.read_bytes()))


def _in_descriptor() -> tuple[str, ...]:
    message = pdk_pb2.DescriptorSignoff.DESCRIPTOR
    assert message is not None
    return tuple(field.name for field in message.fields)


# The hazards of the catalogue (`Signoff` in signoff.proto) that a PDK
# answers in its descriptor, the fields of `DescriptorSignoff` (pdk.proto),
# as programs that draw or simulate read them: the tap distance and the
# metal around a matched device's cuts, by which the rows draw
# (`Tech.tap_distance`, `Tech.matched_enclosure`); the voltage figures,
# which cap every supply that a test states (`supply_cap` in
# ledare/spec/conditions.py), in every program that resolves a condition;
# and the electromigration limits, which the pool's planner reads
# (`conditions_of` in ledare/signoff/measure/hooks.rs), as
# every check of the pool plans by it. It answers every other hazard, which
# only checks and tests read, in its sign-off file,
# `<name>_signoff.txtpb`, which only they load (signoff.py), with the
# messages of signoff.proto, which this module doesn't import, so that an
# edit of one of those answers, or a new hazard, reruns them alone, no
# layout and no planning (decisions/pdks_and_tools.md, "A sign-off answer is
# in a file that only its readers load").
IN_DESCRIPTOR = _in_descriptor()


def root(pdk: Pdk) -> Path:
    """The directory holding the PDK's files (the PDK_ROOT of open_pdks).

    For framework code only: block code must not read files.
    """
    if pdk._manifest is not None:
        return _resolve_manifest_path(
            pdk._manifest, pdk._manifest.root, "root", execroot=pdk._execroot
        ).parent
    return _runfile(f"{pdk.descriptor.family}/PDK_ROOT").parent


def models_root(pdk: Pdk) -> Path:
    """The directory holding the copy of the PDK's models that simulations
    include, laid out as `root`: the PDK's model files, with each section
    of their libraries in a file of its own (ledare/pdk/sections.py).

    For framework code only: block code must not read files.
    """
    if pdk._manifest is not None:
        return _resolve_manifest_path(
            pdk._manifest,
            pdk._manifest.models_root,
            "models_root",
            is_models_dir=True,
            execroot=pdk._execroot,
        )
    return _runfile(f"ledare/pdk/{pdk.name}_models/PDK_ROOT", own=True).parent


def mismatch_root(pdk: Pdk) -> Path:
    """The directory holding the copy of the PDK's models that Monte Carlo
    samples simulate with, laid out as `models_root`: the cells that vary
    also take their mismatch from each instance
    (ledare/pdk/mismatch_models.py).

    For framework code only: block code must not read files.
    """
    if pdk._manifest is not None:
        return _resolve_manifest_path(
            pdk._manifest,
            pdk._manifest.mismatch_models_root,
            "mismatch_models_root",
            is_models_dir=True,
            execroot=pdk._execroot,
        )
    return _runfile(f"ledare/pdk/{pdk.name}_mismatch_models/PDK_ROOT", own=True).parent
