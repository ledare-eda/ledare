# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compares Rust `sim_compile` leaves against Python on a spec check's real
`RunnerPoolInfo.{first_inputs, plans, final_plans}` and `cell_devices`
(proposals/measurement_api.md, Step 4b).

Invoked by every `<name>_compile_comparison` manual test target (tagged
`["manual", "compile_comparison"]`). Iterates fixture-by-fixture and
round-by-round to keep peak memory bounded, communicating with the Rust
`compare_main` worker over length-prefixed binary protobuf frames.
"""

from __future__ import annotations

import argparse
import hashlib
import math
import struct
import subprocess
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path

from python.runfiles import runfiles

from ledare import arguments
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim import gradient as gradient_lib
from ledare.sim import mismatch as mismatch_lib
from ledare.sim import netlister, simulator, spice_writer, stress
from ledare.sim import readback as readback_lib
from ledare.sim.compile import compare_pb2, compile_pb2
from ledare.spec import preparation_pb2
from ledare.spec.conditions import Condition
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import compile as compile_lib
from ledare.spec.measurements.protocol import ProtocolError

_OUTPUT_DIR = "@LEDARE_OUTPUT@"
_DEFAULT_NODES = ("d", "g", "s", "b")
_MISMATCH_REL_TOL = 1e-11
_MISMATCH_ABS_TOL = 1e-12


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _float_bits(value: float) -> bytes:
    return struct.pack("!d", float(value))


class _Worker:
    """Persistent `compare_main` subprocess speaking framed binary protobufs."""

    def __init__(self, binary: Path) -> None:
        self._proc = subprocess.Popen(
            [str(binary)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )

    def __enter__(self) -> _Worker:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()

    def call(self, request: compare_pb2.Request) -> compare_pb2.Response:
        assert self._proc.stdin is not None
        assert self._proc.stdout is not None
        payload = request.SerializeToString()
        self._proc.stdin.write(struct.pack("<I", len(payload)))
        self._proc.stdin.write(payload)
        self._proc.stdin.flush()

        header = self._read_exact(4)
        (length,) = struct.unpack("<I", header)
        body = self._read_exact(length)
        return compare_pb2.Response.FromString(body)

    def _read_exact(self, count: int) -> bytes:
        assert self._proc.stdout is not None
        chunks: list[bytes] = []
        remaining = count
        while remaining > 0:
            chunk = self._proc.stdout.read(remaining)
            if not chunk:
                stderr = (
                    self._proc.stderr.read().decode(errors="replace")
                    if self._proc.stderr is not None
                    else ""
                )
                raise RuntimeError(
                    f"compare_main closed stdout unexpectedly (stderr: {stderr!r})"
                )
            chunks.append(chunk)
            remaining -= len(chunk)
        return b"".join(chunks)

    def close(self) -> None:
        if self._proc.stdin is not None and not self._proc.stdin.closed:
            self._proc.stdin.close()
        stderr = ""
        if self._proc.stderr is not None and not self._proc.stderr.closed:
            stderr = self._proc.stderr.read().decode(errors="replace")
            self._proc.stderr.close()
        if self._proc.stdout is not None and not self._proc.stdout.closed:
            self._proc.stdout.close()
        code = self._proc.wait()
        if code != 0:
            raise RuntimeError(f"compare_main exited with {code}: {stderr}")


def _py_gradient(message: compile_pb2.Gradient) -> gradient_lib.Gradient:
    polarity: gradient_lib.Polarity
    if message.polarity == "nmos":
        polarity = "nmos"
    elif message.polarity == "pmos":
        polarity = "pmos"
    else:
        raise ValueError(f"a polarity of {message.polarity!r}, neither nmos nor pmos")
    match message.WhichOneof("size"):
        case "threshold":
            return gradient_lib.Gradient(
                "threshold",
                polarity,
                message.dx,
                message.dy,
                value_in(message.threshold, "V/m"),
            )
        case "current_factor":
            return gradient_lib.Gradient(
                "current_factor",
                polarity,
                message.dx,
                message.dy,
                value_in(message.current_factor, "1/m"),
            )
        case _:
            raise ValueError("a gradient without its size")


def _py_place(message: compile_pb2.Place) -> gradient_lib.Place:
    polarity: gradient_lib.Polarity
    if message.polarity == "nmos":
        polarity = "nmos"
    elif message.polarity == "pmos":
        polarity = "pmos"
    else:
        raise ValueError(f"a polarity of {message.polarity!r}, neither nmos nor pmos")
    return gradient_lib.Place(
        device=message.device,
        polarity=polarity,
        x=value_in(message.x, "nm"),
        y=value_in(message.y, "nm"),
        instance=message.instance,
    )


def _compare_gradient(
    worker: _Worker,
    context: str,
    grad_msg: compile_pb2.Gradient,
    places: Sequence[compile_pb2.Place],
) -> int:
    """Compares Python and Rust `gradient::shifted` across `places`.

    Always invokes Rust even when `places` is empty so gradient parsing,
    direction validation, and `describe()` parity are never skipped.
    """
    py_grad = _py_gradient(grad_msg)
    req = compare_pb2.GradientShiftRequest(gradient=grad_msg)
    py_expected: list[tuple[float, gradient_lib.Shifted]] = []

    for idx, place_msg in enumerate(places):
        py_place = _py_place(place_msg)
        instance = py_place.instance or f"X{py_place.device}_f{idx}"

        # Default gate/source names.
        req.fingers.add(
            place=place_msg,
            instance=instance,
            nodes=_DEFAULT_NODES,
        )
        py_expected.append(
            (
                py_grad.shift(py_place),
                gradient_lib.shifted(py_grad, py_place, instance, _DEFAULT_NODES),
            )
        )

        # Explicit gate/source overrides (as spice_writer's `_Names` supplies).
        custom_gate = f"{instance}_gradient_gate_1"
        custom_source = f"V{instance}_gradient_1"
        req.fingers.add(
            place=place_msg,
            instance=instance,
            nodes=_DEFAULT_NODES,
            gate=custom_gate,
            source=custom_source,
        )
        py_expected.append(
            (
                py_grad.shift(py_place),
                gradient_lib.shifted(
                    py_grad,
                    py_place,
                    instance,
                    _DEFAULT_NODES,
                    gate=custom_gate,
                    source=custom_source,
                ),
            )
        )

    resp = worker.call(compare_pb2.Request(gradient_shift=req)).gradient_shift
    if resp.error:
        raise AssertionError(f"{context}: Rust gradient error: {resp.error}")
    if resp.describe != py_grad.describe():
        raise AssertionError(
            f"{context}: gradient.describe mismatch: "
            f"python={py_grad.describe()!r}, rust={resp.describe!r}"
        )
    if len(resp.results) != len(py_expected):
        raise AssertionError(
            f"{context}: gradient result count mismatch: "
            f"python={len(py_expected)}, rust={len(resp.results)}"
        )
    for idx, ((py_shift, py_shifted), rs_shifted) in enumerate(
        zip(py_expected, resp.results, strict=True)
    ):
        if _float_bits(py_shift) != _float_bits(rs_shifted.shift):
            raise AssertionError(
                f"{context}[{idx}]: shift bits differ: "
                f"python={py_shift!r}, rust={rs_shifted.shift!r}"
            )
        if tuple(rs_shifted.nodes) != py_shifted.nodes:
            raise AssertionError(
                f"{context}[{idx}]: nodes differ: "
                f"python={py_shifted.nodes!r}, rust={tuple(rs_shifted.nodes)!r}"
            )
        if _float_bits(py_shifted.scale) != _float_bits(rs_shifted.scale):
            raise AssertionError(
                f"{context}[{idx}]: scale bits differ: "
                f"python={py_shifted.scale!r}, rust={rs_shifted.scale!r}"
            )
        if tuple(rs_shifted.lines) != py_shifted.lines:
            raise AssertionError(
                f"{context}[{idx}]: lines differ: "
                f"python={py_shifted.lines!r}, rust={tuple(rs_shifted.lines)!r}"
            )
    return len(py_expected)


def _compare_stress_module(
    worker: _Worker,
    context: str,
    module_name: str,
    spice_text: str,
    pdk: pdk_pb2.Pdk | None,
    scale: float | None,
) -> None:
    """Compares Python and Rust `count_mosfets`, `apply_stress`, and `fingers`."""
    finger_cells = sorted(
        {
            mosfet.cell
            for device_class in (pdk.device_classes if pdk is not None else ())
            for mosfet in (device_class.nmos, device_class.pmos)
            if mosfet.cell
        }
    )
    req = compare_pb2.StressModuleRequest(
        module=module_name,
        spice=spice_text,
        finger_cells=finger_cells,
    )
    if pdk is not None:
        req.pdk.CopyFrom(pdk)
    if scale is not None:
        req.scale = scale

    resp = worker.call(compare_pb2.Request(stress_module=req)).stress_module

    try:
        py_spice = spice_writer.parsed(module_name, spice_text, pdk)
    except spice_writer.NetlistError as error:
        if resp.parse_error != str(error):
            raise AssertionError(
                f"{context}: parse error mismatch: "
                f"python={str(error)!r}, rust={resp.parse_error!r}"
            ) from None
        return
    if resp.parse_error:
        raise AssertionError(
            f"{context}: unexpected Rust parse error: {resp.parse_error}"
        )

    # 1. count_mosfets (`spice_writer._counted`)
    py_counted = spice_writer._counted(py_spice, pdk)
    if resp.count_error:
        raise AssertionError(
            f"{context}: unexpected Rust count_mosfets error: {resp.count_error}"
        )
    if (resp.mosfet_instances, resp.mosfet_fingers) != (
        py_counted.instances,
        py_counted.fingers,
    ):
        raise AssertionError(
            f"{context}: count_mosfets mismatch: "
            f"python={(py_counted.instances, py_counted.fingers)}, "
            f"rust={(resp.mosfet_instances, resp.mosfet_fingers)}"
        )

    # 2. apply_stress (`spice_writer._stress`)
    py_cards = [list(card.words) for card in py_spice.cards]
    py_written: list[spice_writer.Stressed] = []
    py_stress_err: str | None = None
    try:
        spice_writer._stress(module_name, py_spice, py_cards, pdk, scale, py_written)
    except spice_writer.NetlistError as error:
        py_stress_err = str(error)

    if py_stress_err is not None:
        if resp.stress_error != py_stress_err:
            raise AssertionError(
                f"{context}: apply_stress error mismatch: "
                f"python={py_stress_err!r}, rust={resp.stress_error!r}"
            )
    else:
        if resp.stress_error:
            raise AssertionError(
                f"{context}: unexpected Rust apply_stress error: {resp.stress_error}"
            )
        rs_cards = [list(card.words) for card in resp.cards]
        if rs_cards != py_cards:
            raise AssertionError(
                f"{context}: apply_stress card words differ "
                f"(python {len(py_cards)} cards vs rust {len(rs_cards)} cards)"
            )
        py_stressed_norm = [
            (s.module, s.instances, s.scaled, tuple(sorted(s.scales)))
            for s in py_written
        ]
        rs_stressed_norm = [
            (s.module, s.instances, s.scaled, tuple(sorted(s.scales)))
            for s in resp.stressed
        ]
        if rs_stressed_norm != py_stressed_norm:
            raise AssertionError(
                f"{context}: apply_stress Stressed mismatch: "
                f"python={py_stressed_norm!r}, rust={rs_stressed_norm!r}"
            )

    # 3. stress.fingers
    py_fingers_val: int | None = None
    py_fingers_err: str | None = None
    try:
        py_fingers_val = stress.fingers(py_spice, set(finger_cells))
    except ValueError as error:
        py_fingers_err = str(error)

    if py_fingers_err is not None:
        if resp.fingers_error != py_fingers_err:
            raise AssertionError(
                f"{context}: stress.fingers error mismatch: "
                f"python={py_fingers_err!r}, rust={resp.fingers_error!r}"
            )
    else:
        if resp.fingers_error:
            raise AssertionError(
                f"{context}: unexpected Rust stress.fingers error: {resp.fingers_error}"
            )
        if resp.checked_fingers != py_fingers_val:
            raise AssertionError(
                f"{context}: stress.fingers mismatch: "
                f"python={py_fingers_val}, rust={resp.checked_fingers}"
            )


def _compare_readback(
    worker: _Worker,
    source_name: str,
    seed: int,
    negated: bool,
    directory: str,
) -> None:
    """Compares Python and Rust `readback::{named, tags, Shown.written}`."""
    req = compare_pb2.ReadbackRequest(
        source=source_name,
        seed=seed,
        negated=negated,
        directory=directory,
    )
    resp = worker.call(compare_pb2.Request(readback=req)).readback

    try:
        py_source = readback_lib.named(source_name)
    except readback_lib.ReadbackError as error:
        if resp.error != str(error):
            raise AssertionError(
                f"readback.named({source_name!r}) error mismatch: "
                f"python={str(error)!r}, rust={resp.error!r}"
            ) from None
        return

    if resp.error:
        raise AssertionError(
            f"readback.named({source_name!r}) unexpected Rust error: {resp.error}"
        )

    py_tags = list(readback_lib.tags(seed, negated))
    if list(resp.tags) != py_tags:
        raise AssertionError(
            f"readback.tags({seed}, {negated}) mismatch: "
            f"python={py_tags!r}, rust={list(resp.tags)!r}"
        )
    if len(resp.written) != len(py_tags):
        raise AssertionError(f"readback written count mismatch for ({seed}, {negated})")
    empty_pkg = compile_pb2.Fixture().testbench
    empty_pdk = pdk_pb2.Pdk()
    for tag, rs_written in zip(py_tags, resp.written, strict=True):
        py_written = py_source.written(tag, Path(directory), empty_pkg, empty_pdk)
        if rs_written.tag != tag:
            raise AssertionError(
                f"readback tag mismatch: {tag!r} vs {rs_written.tag!r}"
            )
        if tuple(rs_written.commands) != py_written.commands:
            raise AssertionError(
                f"readback.written({tag!r}) commands differ: "
                f"python={py_written.commands!r}, rust={tuple(rs_written.commands)!r}"
            )
        py_outputs = [
            o.SerializeToString(deterministic=True) for o in py_written.outputs
        ]
        rs_outputs = [
            o.SerializeToString(deterministic=True) for o in rs_written.outputs
        ]
        if rs_outputs != py_outputs:
            raise AssertionError(
                f"readback.written({tag!r}) outputs differ: "
                f"python={list(py_written.outputs)!r}, rust={list(rs_written.outputs)!r}"
            )


def _py_uniform(seed: int, identity: str) -> float:
    """Python's 52-bit half-step uniform before `NormalDist.inv_cdf`."""
    digest = hashlib.blake2b(f"{seed}\0{identity}".encode(), digest_size=8).digest()
    bits = int.from_bytes(digest, "big") >> 12
    return (bits + 0.5) / 2**52


class _RecordingSet(set[str]):
    """A `set[str]` that records every `.add()` call in order (including
    duplicates) so the exact insertion sequence can be replayed into Rust's
    `Dealer::{estimates, added}` `BTreeSet`s."""

    def __init__(self) -> None:
        super().__init__()
        self.events: list[str] = []

    def add(self, element: str) -> None:
        self.events.append(element)
        super().add(element)


class _RecordingDealer(mismatch_lib.Dealer):
    """Records every `(units, scale, expression)` dealt by `netlister.circuit`
    and every `estimates`/`added` insertion in order so the exact call sequence
    can be replayed through Rust."""

    estimates: _RecordingSet
    added: _RecordingSet

    def __init__(self) -> None:
        super().__init__()
        self.estimates = _RecordingSet()
        self.added = _RecordingSet()
        self.calls: list[tuple[tuple[str, ...], float | None, str]] = []

    def deal(self, units: Sequence[str], scale: float | None = None) -> str:
        expr = super().deal(units, scale)
        self.calls.append((tuple(units), scale, expr))
        return expr


@dataclass
class _SubcircuitsStats:
    """Aggregated `spice_writer.subcircuits` comparison counts across one pool."""

    fixture_packages: int = 0
    unique_packages: int = 0
    total_bytes: int = 0


@dataclass
class _MismatchStats:
    """Aggregated comparison statistics across real calls in one pool."""

    total_draws: int = 0
    differing_draws: int = 0
    max_abs_delta: float = 0.0
    max_rel_delta: float = 0.0
    subcircuits: _SubcircuitsStats = field(default_factory=_SubcircuitsStats)


@dataclass
class _MismatchGroup:
    fixture_name: str
    condition: Condition
    estimate_protos: tuple[compile_pb2.Estimate, ...]
    seeds: set[int] = field(default_factory=set)
    call_ids: set[str] = field(default_factory=set)


def _compare_mismatch_dealer(
    worker: _Worker,
    context: str,
    dealer: _RecordingDealer,
    estimate_protos: Sequence[compile_pb2.Estimate],
    unit_protos: Sequence[compile_pb2.Unit],
) -> None:
    """Replays `dealer.calls`, `dealer.estimates`, `dealer.added`,
    `estimate_protos`, and `unit_protos` through Rust
    `sim_compile::mismatch::{Dealer, Estimated, Unit}` and asserts exact parity."""
    req = compare_pb2.MismatchDealerRequest()
    for units, scale, _expr in dealer.calls:
        call_msg = req.calls.add(units=units)
        if scale is not None:
            call_msg.scale = scale
    req.estimates.extend(estimate_protos)
    req.units.extend(unit_protos)
    req.dealer_estimates.extend(dealer.estimates.events)
    req.dealer_added.extend(dealer.added.events)

    resp = worker.call(compare_pb2.Request(mismatch_dealer=req)).mismatch_dealer
    if resp.error:
        raise AssertionError(f"{context}: Rust Dealer::deal error: {resp.error}")
    expected_empty_err = "a draw needs at least one unit"
    if resp.empty_units_error != expected_empty_err:
        raise AssertionError(
            f"{context}: empty-units error mismatch: "
            f"expected={expected_empty_err!r}, rust={resp.empty_units_error!r}"
        )
    if len(resp.dealt) != len(dealer.calls) or len(dealer.draws) != len(dealer.calls):
        raise AssertionError(
            f"{context}: Dealer::deal count mismatch: "
            f"python={len(dealer.calls)}, rust={len(resp.dealt)}"
        )
    for idx, ((py_units, _scale, py_expr), py_draw, rs_dealt) in enumerate(
        zip(dealer.calls, dealer.draws, resp.dealt, strict=True)
    ):
        if rs_dealt.parameter != py_draw.parameter:
            raise AssertionError(
                f"{context}[{idx}]: parameter mismatch: "
                f"python={py_draw.parameter!r}, rust={rs_dealt.parameter!r}"
            )
        if rs_dealt.expression != py_expr:
            raise AssertionError(
                f"{context}[{idx}]: expression mismatch: "
                f"python={py_expr!r}, rust={rs_dealt.expression!r}"
            )
        if tuple(rs_dealt.units) != py_units:
            raise AssertionError(
                f"{context}[{idx}]: units mismatch: "
                f"python={py_units!r}, rust={tuple(rs_dealt.units)!r}"
            )
    py_dealer_estimates = sorted(dealer.estimates)
    if list(resp.dealer_estimates) != py_dealer_estimates:
        raise AssertionError(
            f"{context}: Dealer.estimates mismatch: "
            f"python={py_dealer_estimates!r}, rust={list(resp.dealer_estimates)!r}"
        )
    py_dealer_added = sorted(dealer.added)
    if list(resp.dealer_added) != py_dealer_added:
        raise AssertionError(
            f"{context}: Dealer.added mismatch: "
            f"python={py_dealer_added!r}, rust={list(resp.dealer_added)!r}"
        )
    py_est_bytes = [e.SerializeToString(deterministic=True) for e in estimate_protos]
    rs_est_bytes = [e.SerializeToString(deterministic=True) for e in resp.estimates]
    if rs_est_bytes != py_est_bytes:
        raise AssertionError(
            f"{context}: Estimated::from_proto mismatch: "
            f"python={list(estimate_protos)!r}, rust={list(resp.estimates)!r}"
        )
    py_unit_bytes = [u.SerializeToString(deterministic=True) for u in unit_protos]
    rs_unit_bytes = [u.SerializeToString(deterministic=True) for u in resp.units]
    if rs_unit_bytes != py_unit_bytes:
        raise AssertionError(
            f"{context}: Unit::from_proto mismatch: "
            f"python={list(unit_protos)!r}, rust={list(resp.units)!r}"
        )


def _check_mismatch_value(
    context: str,
    seed: int,
    parameter: str,
    units: Sequence[str],
    py_val: float,
    rs_val: float,
    stats: _MismatchStats,
) -> None:
    """Compares one Python vs Rust `Draw::value(seed)` pair.

    Any non-finite value on either side fails unless both sides carry the exact
    same non-finite value (identical IEEE-754 bits). Finite deltas are checked
    with NaN-safe bounds so a non-finite value can never pass or report 0.0.
    """
    if not math.isfinite(py_val) or not math.isfinite(rs_val):
        if _float_bits(rs_val) != _float_bits(py_val):
            raise AssertionError(
                f"{context} seed={seed} draw={parameter!r} units={tuple(units)!r}: "
                f"non-finite Draw::value mismatch "
                f"(python={py_val!r}, rust={rs_val!r})"
            )
        stats.total_draws += 1
        return

    abs_delta = abs(rs_val - py_val)
    mag = max(abs(py_val), abs(rs_val))
    rel_delta = abs_delta / mag if mag > 0.0 else 0.0
    limit = max(_MISMATCH_REL_TOL * mag, _MISMATCH_ABS_TOL)
    if not (math.isfinite(abs_delta) and math.isfinite(limit) and abs_delta <= limit):
        raise AssertionError(
            f"{context} seed={seed} draw={parameter!r} units={tuple(units)!r}: "
            f"Draw::value delta {abs_delta!r} (rel {rel_delta!r}) exceeds "
            f"limit {limit!r} (python={py_val!r}, rust={rs_val!r})"
        )
    stats.total_draws += 1
    if _float_bits(rs_val) != _float_bits(py_val):
        stats.differing_draws += 1
        if (
            not math.isfinite(abs_delta)
            or math.isnan(stats.max_abs_delta)
            or abs_delta > stats.max_abs_delta
        ):
            stats.max_abs_delta = abs_delta
        if (
            not math.isfinite(rel_delta)
            or math.isnan(stats.max_rel_delta)
            or rel_delta > stats.max_rel_delta
        ):
            stats.max_rel_delta = rel_delta


def _compare_mismatch_eval(
    worker: _Worker,
    context: str,
    seed: int,
    unit_identities: Sequence[str],
    draws: Sequence[mismatch_lib.Draw],
    stats: _MismatchStats,
) -> int:
    """Compares Rust BLAKE2b uniforms (bit-identical) and `Draw::value(seed)`
    (within `<= 1e-11` rel / `1e-12` abs) against Python for one seed.
    Returns the exact number of draws compared for this seed."""
    req = compare_pb2.MismatchEvalRequest(
        seed=seed,
        unit_identities=unit_identities,
        draws=[compare_pb2.MismatchDrawSpec(units=draw.units) for draw in draws],
    )
    resp = worker.call(compare_pb2.Request(mismatch_eval=req)).mismatch_eval
    if resp.error:
        raise AssertionError(
            f"{context} seed={seed}: Rust mismatch error: {resp.error}"
        )
    if len(resp.uniforms) != len(unit_identities):
        raise AssertionError(
            f"{context} seed={seed}: uniform count mismatch: "
            f"python={len(unit_identities)}, rust={len(resp.uniforms)}"
        )
    if len(resp.values) != len(draws):
        raise AssertionError(
            f"{context} seed={seed}: draw value count mismatch: "
            f"python={len(draws)}, rust={len(resp.values)}"
        )
    for unit_id, rs_uniform in zip(unit_identities, resp.uniforms, strict=True):
        py_uniform = _py_uniform(seed, unit_id)
        if not math.isfinite(rs_uniform) or _float_bits(rs_uniform) != _float_bits(
            py_uniform
        ):
            raise AssertionError(
                f"{context} seed={seed} unit={unit_id!r}: BLAKE2b uniform bits differ: "
                f"python={py_uniform!r}, rust={rs_uniform!r}"
            )
    compared = 0
    for draw, rs_val in zip(draws, resp.values, strict=True):
        _check_mismatch_value(
            context,
            seed,
            draw.parameter,
            draw.units,
            draw.value(seed),
            rs_val,
            stats,
        )
        compared += 1
    return compared


def _module_instances(testbench: circuit_pb2.Package) -> dict[str, list[str]]:
    """Maps each module name to the sorted `<parent>.<instance>` names that
    instantiate it inside `testbench`."""
    by_module: dict[str, list[str]] = {}
    for parent in testbench.modules:
        if parent.WhichOneof("body") != "netlist":
            continue
        for inst in parent.netlist.instances:
            by_module.setdefault(inst.module, []).append(f"{parent.name}.{inst.name}")
    return {mod: sorted(insts) for mod, insts in by_module.items()}


def _required_subcircuits(fixture: compile_pb2.Fixture) -> set[str]:
    """Derives required subcircuit labels purely from `fixture.testbench`'s own
    manufacturable DUT modules, independent of `fixture.annotated` or package
    selection.

    - An `external_spice` DUT module requires `annotated:<name>`.
    - A schematic DUT module requires `schematic:<name>`.
    """
    required: set[str] = set()
    for module in fixture.testbench.modules:
        if module.kind != circuit_pb2.Module.MANUFACTURABLE:
            continue
        if module.WhichOneof("body") == "external_spice":
            required.add(f"annotated:{module.name}")
        else:
            required.add(f"schematic:{module.name}")
    return required


def _schematic_closure(
    context: str,
    root: circuit_pb2.Module,
    modules_by_name: Mapping[str, circuit_pb2.Module],
) -> circuit_pb2.Package:
    """Builds a closed manufacturable schematic `Package` rooted at schematic
    module `root`, keeping the exact module names each parent references.

    Step 4d-1 ports schematic SPICE writing only: if a schematic closure
    reaches any `external_spice` child module, refuse that package loudly
    (naming fixture, parent, and child) rather than substituting a differently
    named `annotated.schematic` or dropping it silently.
    """
    ordered: list[circuit_pb2.Module] = []
    seen: set[str] = set()

    def visit(mod: circuit_pb2.Module, via_parent: str | None) -> None:
        if mod.name in seen:
            return
        seen.add(mod.name)
        if mod.WhichOneof("body") == "external_spice":
            via = (
                f" (via {via_parent!r})"
                if via_parent is not None and via_parent != root.name
                else ""
            )
            raise AssertionError(
                f"{context}: schematic DUT module {root.name!r} reaches "
                f"extracted child module {mod.name!r}{via}; comparing a "
                "schematic parent with an extracted child needs step 4d-2's "
                "extracted SPICE writer path"
            )
        if mod.WhichOneof("body") == "netlist":
            for inst in mod.netlist.instances:
                child = modules_by_name.get(inst.module)
                if child is not None:
                    visit(child, mod.name)
        ordered.append(mod)

    visit(root, None)
    return circuit_pb2.Package(top=root.name, modules=ordered)


def _select_subcircuit_packages(
    context: str,
    fixture: compile_pb2.Fixture,
) -> list[tuple[str, circuit_pb2.Package]]:
    """Selects manufacturable schematic packages per DUT module in
    `fixture.testbench`:

    - Every `external_spice` DUT module requires a non-empty
      `annotated.schematic`; a missing annotation raises `AssertionError`
      naming the fixture, module, and testbench instance(s).
    - Every schematic DUT module is selected on its own under the exact module
      names it references (closed over its transitive dependencies), regardless
      of whether other sibling modules in the fixture are `external_spice`. If
      a schematic closure reaches an `external_spice` child, `_schematic_closure`
      refuses it until step 4d-2 adds the extracted path.
    """
    annotated_schematics: dict[str, circuit_pb2.Package] = {
        ann.module: ann.schematic
        for ann in fixture.annotated
        if ann.HasField("schematic") and ann.schematic.modules
    }
    instances_by_module = _module_instances(fixture.testbench)
    modules_by_name = {m.name: m for m in fixture.testbench.modules}

    packages: list[tuple[str, circuit_pb2.Package]] = []
    for module in fixture.testbench.modules:
        if module.kind != circuit_pb2.Module.MANUFACTURABLE:
            continue
        if module.WhichOneof("body") == "external_spice":
            ann_pkg = annotated_schematics.get(module.name)
            if ann_pkg is None:
                insts = (
                    ", ".join(instances_by_module.get(module.name, ()))
                    or "<uninstantiated>"
                )
                raise AssertionError(
                    f"{context}: extracted DUT module {module.name!r} "
                    f"(instance(s): {insts}) is missing annotated.schematic"
                )
            packages.append((f"annotated:{module.name}", ann_pkg))
        else:
            packages.append(
                (
                    f"schematic:{module.name}",
                    _schematic_closure(context, module, modules_by_name),
                )
            )
    return packages


def _compare_subcircuits(
    worker: _Worker,
    context: str,
    package: circuit_pb2.Package,
    pdk: pdk_pb2.Pdk,
    *,
    allow_error: bool = False,
) -> int:
    """Compares Python and Rust `spice_writer.subcircuits(package, pdk)` with
    0 byte diffs. Returns the byte length of the compared SPICE text."""
    req = compare_pb2.SubcircuitsRequest(package=package, pdk=pdk)
    resp = worker.call(compare_pb2.Request(subcircuits=req)).subcircuits

    try:
        py_text = spice_writer.subcircuits(package, pdk)
    except spice_writer.NetlistError as error:
        if not allow_error:
            raise AssertionError(
                f"{context}: unexpected Python subcircuits error: {error}"
            ) from None
        if resp.error != str(error):
            raise AssertionError(
                f"{context}: subcircuits error mismatch: "
                f"python={str(error)!r}, rust={resp.error!r}"
            ) from None
        return 0
    if resp.error:
        raise AssertionError(
            f"{context}: unexpected Rust subcircuits error: {resp.error}"
        )
    py_bytes = py_text.encode()
    if not py_bytes:
        raise AssertionError(f"{context}: empty subcircuits SPICE output")
    rs_bytes = resp.text.encode()
    if rs_bytes != py_bytes:
        raise AssertionError(
            f"{context}: subcircuits SPICE bytes differ "
            f"(python {len(py_bytes)} bytes vs rust {len(rs_bytes)} bytes)"
        )
    return len(py_bytes)


def _verify_subcircuits_coverage(
    required_by_fixture: Mapping[tuple[str, str], set[str]],
    compared_by_fixture: Mapping[tuple[str, str], set[str]],
) -> None:
    """Ensures every fixture implied by the pool's manifest had every required
    DUT module (derived independently from `fixture.testbench`) compared
    through Rust `subcircuits`."""
    for key, required_labels in sorted(required_by_fixture.items()):
        compared_labels = compared_by_fixture.get(key, set())
        missing = sorted(required_labels - compared_labels)
        if missing:
            raise AssertionError(
                f"subcircuits coverage mismatch for fixture {key[0]}/{key[1]}: "
                f"missing required DUT subcircuit(s) {missing!r} "
                f"(compared {sorted(compared_labels)!r})"
            )


def _probe_gradients() -> tuple[compile_pb2.Gradient, ...]:
    """Representative gradients exercised on real fixtures' `places` even when
    a check has no gradient calls of its own."""
    return (
        compile_pb2.Gradient(
            polarity="nmos",
            dx=1.0,
            dy=0.0,
            threshold=Quantity(value=10.0, unit="V/m"),
        ),
        compile_pb2.Gradient(
            polarity="pmos",
            dx=0.0,
            dy=1.0,
            current_factor=Quantity(value=10.0, unit="1/m"),
        ),
    )


def _parse_kv(spec: str, flag: str) -> tuple[str, str]:
    key, sep, value = spec.partition("=")
    if not sep or not key or not value:
        raise ValueError(f"{flag}: expected <name>=<path>, got {spec!r}")
    return key, value


def _parse_stage_kv(spec: str) -> tuple[int, str, str]:
    stage_str, sep1, rest = spec.partition("=")
    type_name, sep2, path = rest.partition("=")
    if not sep1 or not sep2 or not type_name or not path:
        raise ValueError(f"--plans: expected <stage>=<type>=<path>, got {spec!r}")
    return int(stage_str), type_name, path


def _parse_unique_types(raw_types: Sequence[str]) -> tuple[str, ...]:
    seen: set[str] = set()
    ordered: list[str] = []
    for type_name in raw_types:
        if not type_name:
            raise ValueError("--expected-type must not be empty")
        if type_name in seen:
            raise ValueError(f"duplicate --expected-type {type_name!r}")
        seen.add(type_name)
        ordered.append(type_name)
    return tuple(ordered)


def _parse_unique_kv(specs: Sequence[str], flag: str) -> dict[str, str]:
    parsed: dict[str, str] = {}
    for spec in specs:
        key, value = _parse_kv(spec, flag)
        if key in parsed:
            raise ValueError(f"duplicate {flag} for type {key!r}")
        parsed[key] = value
    return parsed


def _parse_unique_stage_kv(specs: Sequence[str]) -> dict[tuple[int, str], str]:
    parsed: dict[tuple[int, str], str] = {}
    for spec in specs:
        stage, type_name, path = _parse_stage_kv(spec)
        key = (stage, type_name)
        if key in parsed:
            raise ValueError(f"duplicate --plans for stage {stage}, type {type_name!r}")
        parsed[key] = path
    return parsed


def _validate_expected(
    *,
    stages: int,
    expected_types: Sequence[str],
    empty_pool: bool,
    inputs_by_type: Mapping[str, Path],
    plans_by_stage: Mapping[tuple[int, str], Path],
    final_plans_by_type: Mapping[str, Path],
) -> tuple[str, ...]:
    """Validates that the supplied first inputs, stage plans (0..stages-1),
    and final plans (stage == stages) exactly match the pool's declared types
    and stages, or its explicit `--empty-pool` declaration."""
    if stages < 1:
        raise ValueError(f"--stages must be >= 1, got {stages}")
    types = _parse_unique_types(expected_types)
    if empty_pool:
        if types:
            raise ValueError("--empty-pool cannot be combined with --expected-type")
        if inputs_by_type or plans_by_stage or final_plans_by_type:
            raise ValueError(
                "--empty-pool cannot be combined with --inputs, --plans, or --final-plans"
            )
        return ()
    if not types:
        raise ValueError(
            "expected at least one --expected-type, or --empty-pool for a pool "
            "declaring zero measurements"
        )

    expected_set = set(types)
    input_keys = set(inputs_by_type)
    missing_inputs = sorted(expected_set - input_keys)
    extra_inputs = sorted(input_keys - expected_set)
    if missing_inputs:
        raise ValueError(f"missing --inputs for type(s): {', '.join(missing_inputs)}")
    if extra_inputs:
        raise ValueError(f"unexpected --inputs for type(s): {', '.join(extra_inputs)}")

    expected_stage_keys = {
        (stage, type_name) for stage in range(stages) for type_name in types
    }
    plan_keys = set(plans_by_stage)
    missing_plans = sorted(expected_stage_keys - plan_keys)
    extra_plans = sorted(plan_keys - expected_stage_keys)
    if missing_plans:
        raise ValueError(f"missing --plans for (stage, type): {missing_plans!r}")
    if extra_plans:
        raise ValueError(f"unexpected --plans for (stage, type): {extra_plans!r}")

    final_keys = set(final_plans_by_type)
    missing_final = sorted(expected_set - final_keys)
    extra_final = sorted(final_keys - expected_set)
    if missing_final:
        raise ValueError(
            f"missing --final-plans for type(s): {', '.join(missing_final)}"
        )
    if extra_final:
        raise ValueError(
            f"unexpected --final-plans for type(s): {', '.join(extra_final)}"
        )
    return tuple(sorted(types))


def _load_manifest(
    manifest_path: Path,
    *,
    stages: int,
    empty_pool: bool,
) -> tuple[dict[str, preparation_pb2.PreparedInvocation], bool]:
    """Decodes the pool's merged `Preparation` manifest (`SimulationsInfo.manifest`)
    and checks its invariants so empty or truncated artifacts can never pass.
    Returns `(invocations_by_id, has_seen_mismatch_requests)`."""
    manifest = preparation_pb2.Preparation.FromString(manifest_path.read_bytes())
    if not manifest.identity:
        raise ValueError(
            f"pool manifest {manifest_path} has empty identity (empty or corrupt protobuf)"
        )
    invocations: dict[str, preparation_pb2.PreparedInvocation] = {}
    for inv in manifest.invocations:
        if not inv.id:
            raise ValueError(
                f"pool manifest {manifest_path} has an invocation without id"
            )
        if inv.id in invocations:
            raise ValueError(
                f"pool manifest {manifest_path} lists duplicate invocation {inv.id!r}"
            )
        if not inv.complete:
            raise ValueError(
                f"pool manifest {manifest_path} has incomplete invocation {inv.id!r}"
            )
        if inv.stages < 1 or inv.stages > stages:
            raise ValueError(
                f"pool manifest {manifest_path} invocation {inv.id!r} has "
                f"stages={inv.stages}, expected 1..={stages}"
            )
        invocations[inv.id] = inv
    if (manifest.seen_requests or manifest.seen_mismatch_requests) and not invocations:
        raise ValueError(
            f"pool manifest {manifest_path} records simulated requests but zero invocations"
        )
    # Zero invocations without --empty-pool is a pool's real state where it
    # declares measurements but simulates none of them, as
    # //ledare/tests/scheduling_test:nominal's checks leave out every kind they
    # would simulate. The manifest is the pool's own (`SimulationsInfo.manifest`),
    # not one built beside it, so an empty one is a pool that simulated nothing,
    # and there is nothing to compare; any compile-input call is then refused
    # as absent from it (`_verify_against_manifest`).
    if empty_pool and (
        invocations or manifest.seen_requests or manifest.seen_mismatch_requests
    ):
        raise ValueError(
            f"--empty-pool given for non-empty pool manifest {manifest_path} "
            f"({len(invocations)} invocations, {len(manifest.seen_requests)} requests, "
            f"{len(manifest.seen_mismatch_requests)} mismatch requests)"
        )
    return invocations, bool(manifest.seen_mismatch_requests)


def _record_round_responses(
    round_index: int,
    responses: protocol_pb2.Responses,
    round_responses: dict[str, dict[int, tuple[str, int, bytes]]],
) -> None:
    for resp in responses.responses:
        outcome = resp.WhichOneof("outcome") or ""
        plan_count = len(resp.planned.plans) if outcome == "planned" else 0
        done_bytes = (
            resp.done.SerializeToString(deterministic=True)
            if outcome == "done"
            else b""
        )
        per_call = round_responses.setdefault(resp.id, {})
        if round_index in per_call:
            raise AssertionError(
                f"call {resp.id!r} appeared more than once in round {round_index}"
            )
        per_call[round_index] = (outcome, plan_count, done_bytes)


def _verify_against_manifest(
    invocations: Mapping[str, preparation_pb2.PreparedInvocation],
    compared_call_ids: set[str],
    round_responses: Mapping[str, Mapping[int, tuple[str, int, bytes]]],
    stages: int,
) -> None:
    """Verifies that the decoded `CompileInputs`, stage plans (`0..stages-1`),
    and `final_plans` (`stage == stages`) account for every invocation and stage
    recorded in the pool's merged `Preparation` manifest."""
    expected_ids = set(invocations)
    missing_calls = sorted(expected_ids - compared_call_ids)
    extra_calls = sorted(compared_call_ids - expected_ids)
    if missing_calls:
        sample = ", ".join(repr(cid) for cid in missing_calls[:5])
        raise AssertionError(
            f"compared CompileInputs missing {len(missing_calls)} invocation(s) "
            f"from pool manifest (e.g. {sample})"
        )
    if extra_calls:
        sample = ", ".join(repr(cid) for cid in extra_calls[:5])
        raise AssertionError(
            f"compared CompileInputs have {len(extra_calls)} call(s) absent "
            f"from pool manifest (e.g. {sample})"
        )

    for inv_id, inv in sorted(invocations.items()):
        rounds = round_responses.get(inv_id, {})
        for stage in range(inv.stages):
            entry = rounds.get(stage)
            if entry is None:
                raise AssertionError(
                    f"invocation {inv_id!r} missing plan response in round {stage} "
                    f"(manifest recorded {inv.stages} stage(s))"
                )
            outcome, plan_count, _done_bytes = entry
            if outcome != "planned" or plan_count < 1:
                raise AssertionError(
                    f"invocation {inv_id!r} round {stage} has outcome={outcome!r} "
                    f"with {plan_count} plan(s), expected planned with >= 1 plan"
                )
        last_sim_stage = inv.stages - 1
        last_plan_count = rounds[last_sim_stage][1]
        if last_plan_count != len(inv.sessions):
            raise AssertionError(
                f"invocation {inv_id!r} round {last_sim_stage} planned "
                f"{last_plan_count} simulation(s), but manifest recorded "
                f"{len(inv.sessions)} session(s)"
            )
        is_search = inv.HasField("state")
        if is_search:
            done_entry = rounds.get(inv.stages)
            if done_entry is None or done_entry[0] != "done":
                raise AssertionError(
                    f"search invocation {inv_id!r} missing `done` response in "
                    f"round {inv.stages} (stages={stages}, got {done_entry!r})"
                )
            expected_state = inv.state.SerializeToString(deterministic=True)
            if done_entry[2] != expected_state:
                raise AssertionError(
                    f"search invocation {inv_id!r} round {inv.stages} `done` state "
                    "differs from pool manifest"
                )
            max_round = inv.stages
        else:
            if inv.stages != 1:
                raise AssertionError(
                    f"non-search invocation {inv_id!r} has stages={inv.stages}, expected 1"
                )
            max_round = 0
        unexpected_rounds = sorted(r for r in rounds if r > max_round)
        if unexpected_rounds:
            raise AssertionError(
                f"invocation {inv_id!r} has unexpected response(s) after round "
                f"{max_round}: {unexpected_rounds!r}"
            )


def _verify_mismatch_coverage(
    invocations: Mapping[str, preparation_pb2.PreparedInvocation],
    has_seen_mismatch_requests: bool,
    call_mc_seeds: Mapping[str, set[int]],
    call_declined_estimates: Mapping[str, set[str]],
    compared_mc_draws: Mapping[tuple[str, int], int],
    compared_mc_estimates: Mapping[str, list[str]],
    compared_mc_added: Mapping[str, list[str]],
    stats: _MismatchStats,
) -> None:
    """Verifies per invocation and per required seed that every Monte Carlo
    mismatch session implied by the pool's manifest
    (`PreparedSession.mismatch_models`, `seen_mismatch_requests`) and
    `CompileInputs` was evaluated and compared through Rust.

    Because `compare_pool` evaluates every required `(invocation, seed)` pair
    unconditionally on the invocation's complete fixture and compares Rust's
    and Python's draws (both count and values), zero draws for a pair passes
    exactly when Python also deals zero for it. On top of that pairwise parity,
    this enforces a one-way floor: any invocation whose manifest shows a
    definite draw source (an active estimate, an `added` cell, or `mosfets > 0`)
    must compare at least one draw for every required seed.
    """
    manifest_mc_seeds: dict[str, set[int]] = {}
    for inv_id, inv in sorted(invocations.items()):
        seeds = {s.seed for s in inv.sessions if s.mismatch_models}
        if seeds:
            manifest_mc_seeds[inv_id] = seeds

    # Every Monte Carlo invocation recorded in the manifest must match the
    # CompileInputs mismatch calls, and vice versa.
    manifest_ids = set(manifest_mc_seeds)
    call_ids = set(call_mc_seeds)
    if manifest_ids != call_ids:
        missing_in_calls = sorted(manifest_ids - call_ids)
        missing_in_manifest = sorted(call_ids - manifest_ids)
        raise AssertionError(
            "Monte Carlo mismatch invocations disagree between pool manifest "
            f"and CompileInputs (only in manifest: {missing_in_calls[:5]!r}; "
            f"only in CompileInputs: {missing_in_manifest[:5]!r})"
        )
    if has_seen_mismatch_requests and not manifest_ids:
        raise AssertionError(
            "pool manifest records seen_mismatch_requests but zero mismatch invocations"
        )

    any_requires_draws = False
    for inv_id in sorted(manifest_ids | call_ids):
        required_seeds = manifest_mc_seeds.get(inv_id, set()) | call_mc_seeds.get(
            inv_id, set()
        )
        mc_sessions = [s for s in invocations[inv_id].sessions if s.mismatch_models]
        got_estimates = compared_mc_estimates.get(inv_id)
        got_added = compared_mc_added.get(inv_id)
        if got_estimates is None or got_added is None:
            raise AssertionError(
                f"Monte Carlo invocation {inv_id!r} was never dealt or compared "
                f"(required seeds {sorted(required_seeds)!r})"
            )
        declined = call_declined_estimates.get(inv_id, set())
        for session in mc_sessions:
            if list(session.estimates) != got_estimates:
                raise AssertionError(
                    f"Monte Carlo invocation {inv_id!r}: Dealer.estimates "
                    f"{got_estimates!r} differs from manifest session "
                    f"{list(session.estimates)!r}"
                )
            if list(session.added) != got_added:
                raise AssertionError(
                    f"Monte Carlo invocation {inv_id!r}: Dealer.added "
                    f"{got_added!r} differs from manifest session "
                    f"{list(session.added)!r}"
                )

        # One-way check: if the manifest shows a definite draw source (an active
        # estimate, an `added` cell, or `mosfets > 0`), every required seed must
        # compare at least one draw. Other sources (such as `restored` cells)
        # are covered by evaluating every `(invocation, seed)` on its complete
        # fixture and comparing Python and Rust counts and values directly.
        has_definite_source = any(
            any(name not in declined for name in session.estimates)
            or bool(session.added)
            or session.mosfets > 0
            for session in mc_sessions
        )
        if has_definite_source:
            any_requires_draws = True

        for seed in sorted(required_seeds):
            draw_count = compared_mc_draws.get((inv_id, seed))
            if draw_count is None:
                raise AssertionError(
                    f"Monte Carlo invocation {inv_id!r} missed required seed {seed}"
                )
            if draw_count == 0 and has_definite_source:
                max_mosfets = max((s.mosfets for s in mc_sessions), default=0)
                raise AssertionError(
                    f"Monte Carlo invocation {inv_id!r} seed={seed} compared zero "
                    f"draws despite definite draw source in manifest "
                    f"(estimates={got_estimates!r}, declined={sorted(declined)!r}, "
                    f"added={got_added!r}, mosfets={max_mosfets})"
                )

    if any_requires_draws and stats.total_draws == 0:
        raise AssertionError(
            "Monte Carlo pool requires mismatch draws, but aggregated stats "
            "recorded zero draws"
        )


def compare_pool(
    worker: _Worker,
    cell_devices_path: Path,
    *,
    manifest_path: Path,
    stages: int,
    expected_types: Sequence[str],
    empty_pool: bool,
    inputs_by_type: Mapping[str, Path],
    plans_by_stage: Mapping[tuple[int, str], Path],
    final_plans_by_type: Mapping[str, Path],
) -> _MismatchStats:
    """Runs Step 4b/4c/4d-1 leaf comparisons on one spec check's pool artifacts."""
    ordered_types = _validate_expected(
        stages=stages,
        expected_types=expected_types,
        empty_pool=empty_pool,
        inputs_by_type=inputs_by_type,
        plans_by_stage=plans_by_stage,
        final_plans_by_type=final_plans_by_type,
    )
    invocations, has_seen_mismatch_requests = _load_manifest(
        manifest_path,
        stages=stages,
        empty_pool=empty_pool,
    )

    # Verify cell_devices is wired and readable (used by Noise checks in 4f-1+).
    simulator.load_cell_devices(cell_devices_path)

    # Always check readback baseline (`show` on nominal & negated MC, plus refusal).
    seen_readback: set[tuple[int, bool]] = {(0, False), (1, True)}
    _compare_readback(worker, "unknown", 0, False, _OUTPUT_DIR)

    # Key stress deduplication on (module, sha256(spice), scale IEEE-754 bits)
    # so large extracted SPICE texts aren't retained and 0.0 / -0.0 stay distinct.
    seen_stress: set[tuple[str, bytes, bytes | None]] = set()
    seen_subcircuits: set[bytes] = set()
    required_subcircuits: dict[tuple[str, str], set[str]] = {}
    compared_subcircuits: dict[tuple[str, str], set[str]] = {}
    compared_call_ids: set[str] = set()
    round_responses: dict[str, dict[int, tuple[str, int, bytes]]] = {}
    call_mc_seeds: dict[str, set[int]] = {}
    call_declined_estimates: dict[str, set[str]] = {}
    compared_mc_draws: dict[tuple[str, int], int] = {}
    compared_mc_estimates: dict[str, list[str]] = {}
    compared_mc_added: dict[str, list[str]] = {}
    mismatch_stats = _MismatchStats()
    subcircuits_stats = mismatch_stats.subcircuits

    for type_name in ordered_types:
        compile_inputs = protocol_pb2.CompileInputs.FromString(
            inputs_by_type[type_name].read_bytes()
        )
        pdk_proto: pdk_pb2.Pdk | None = (
            compile_inputs.pdk if compile_inputs.HasField("pdk") else None
        )
        pdk_digest = (
            hashlib.sha256(pdk_proto.SerializeToString(deterministic=True)).digest()
            if pdk_proto is not None
            else b""
        )
        inputs = compile_lib._CompileInputs(compile_inputs)

        for call in compile_inputs.calls:
            if call.id in compared_call_ids:
                raise AssertionError(
                    f"call id {call.id!r} appears in more than one type's CompileInputs"
                )
            compared_call_ids.add(call.id)

        # Verify every round's plans (0..stages-1) and final_plans (stage == stages)
        # decode cleanly and pair against this type's CompileInputs.
        for stage in range(stages):
            plan_responses = protocol_pb2.Responses.FromString(
                plans_by_stage[(stage, type_name)].read_bytes()
            )
            compile_lib._paired(compile_inputs, plan_responses, subset=stage > 0)
            _record_round_responses(stage, plan_responses, round_responses)
            del plan_responses
        final_responses = protocol_pb2.Responses.FromString(
            final_plans_by_type[type_name].read_bytes()
        )
        compile_lib._paired(compile_inputs, final_responses, subset=True)
        _record_round_responses(stages, final_responses, round_responses)
        del final_responses

        # 1. Compare stress leaves across every external_spice module of every fixture.
        fixture_places_by_module: dict[str, dict[str, list[compile_pb2.Place]]] = {}
        fixture_units_protos: dict[str, list[compile_pb2.Unit]] = {}
        for fixture_name, fixture in sorted(compile_inputs.fixtures.items()):
            scales = {
                a.module: a.stress_scale
                for a in fixture.annotated
                if a.HasField("stress_scale")
            }
            by_module: dict[str, list[compile_pb2.Place]] = {}
            unit_protos: list[compile_pb2.Unit] = []
            for a in fixture.annotated:
                if a.HasField("places"):
                    by_module[a.module] = list(a.places.places)
                if a.HasField("units"):
                    unit_protos.extend(a.units.units)
            fixture_places_by_module[fixture_name] = by_module
            fixture_units_protos[fixture_name] = unit_protos

            for module in fixture.testbench.modules:
                if module.WhichOneof("body") != "external_spice":
                    continue
                scale = scales.get(module.name)
                spice_digest = hashlib.sha256(
                    module.external_spice.spice.encode()
                ).digest()
                scale_bits = _float_bits(scale) if scale is not None else None
                key = (module.name, spice_digest, scale_bits)
                if key in seen_stress:
                    continue
                seen_stress.add(key)
                _compare_stress_module(
                    worker,
                    f"{type_name}/{fixture_name}/{module.name}",
                    module.name,
                    module.external_spice.spice,
                    pdk_proto,
                    scale,
                )

            if pdk_proto is not None:
                mfg_packages = _select_subcircuit_packages(
                    f"{type_name}/{fixture_name}", fixture
                )
                compared_labels: set[str] = set()
                for label, pkg in mfg_packages:
                    subcircuits_stats.fixture_packages += 1
                    pkg_digest = hashlib.sha256(
                        pdk_digest + pkg.SerializeToString(deterministic=True)
                    ).digest()
                    if pkg_digest not in seen_subcircuits:
                        seen_subcircuits.add(pkg_digest)
                        subcircuits_stats.unique_packages += 1
                        subcircuits_stats.total_bytes += _compare_subcircuits(
                            worker,
                            f"{type_name}/{fixture_name}/{label}",
                            pkg,
                            pdk_proto,
                        )
                    compared_labels.add(label)
                compared_subcircuits[(type_name, fixture_name)] = compared_labels

        # 2. Compare gradient leaves, collect every read-back (seed, negated)
        #    pair the compiler emits, and group real Monte Carlo mismatch calls.
        seen_gradients: set[tuple[str, bytes]] = set()
        fixtures_with_real_gradient: set[str] = set()
        mc_groups: dict[tuple[str, bytes, tuple[bytes, ...]], _MismatchGroup] = {}
        for call in compile_inputs.calls:
            if not call.HasField("condition"):
                raise ProtocolError(f"call {call.id!r} has no condition")
            cond = call.condition
            condition = inputs.condition(cond)
            built = inputs.fixture(call.fixture)
            required_subcircuits[(type_name, call.fixture)] = _required_subcircuits(
                compile_inputs.fixtures[call.fixture]
            )

            sim = condition._simulator
            for seed in sim._seeds:
                seen_readback.add((seed, sim.mismatch_models))

            grad_bytes = (
                cond.gradient.SerializeToString(deterministic=True)
                if cond.HasField("gradient")
                else b""
            )

            if cond.HasField("gradient"):
                fixtures_with_real_gradient.add(call.fixture)
                # Walk the reconstructed fixture exactly as the deck compiler
                # does (`simulator._places`), refusing any gradient call whose
                # fixture lacks finger places.
                resolved = simulator._places(built.testbench)
                gkey = (call.fixture, grad_bytes)
                if gkey not in seen_gradients:
                    seen_gradients.add(gkey)
                    by_module = fixture_places_by_module[call.fixture]
                    places: list[compile_pb2.Place] = []
                    for module_name in sorted(resolved):
                        places.extend(by_module[module_name])
                    _compare_gradient(
                        worker,
                        f"{type_name}/{call.fixture}/{call.id}",
                        cond.gradient,
                        places,
                    )

            if sim.mismatch_models:
                call_mc_seeds[call.id] = set(sim._seeds)
                call_declined_estimates[call.id] = {
                    e.name for e in cond.estimated if not e.HasField("scale")
                }
                est_key = tuple(
                    e.SerializeToString(deterministic=True) for e in cond.estimated
                )
                mkey = (call.fixture, grad_bytes, est_key)
                group = mc_groups.get(mkey)
                if group is None:
                    group = _MismatchGroup(
                        fixture_name=call.fixture,
                        condition=condition,
                        estimate_protos=tuple(cond.estimated),
                    )
                    mc_groups[mkey] = group
                group.seeds.update(sim._seeds)
                group.call_ids.add(call.id)

        # 3. Compare Monte Carlo mismatch dealing & draws across every real
        #    `(fixture, gradient, estimated)` group and every emitted session seed.
        for _mkey, group in sorted(mc_groups.items()):
            built = inputs.fixture(group.fixture_name)
            bench = built.testbench
            package = bench.package
            mc_places = (
                simulator._places(bench)
                if group.condition.gradient is not None
                else None
            )
            if mc_places is not None and bench.name in mc_places:
                mc_places[package.top] = mc_places.pop(bench.name)
            dealer = _RecordingDealer()
            netlister.circuit(
                package,
                pdk_proto,
                group.condition.gradient,
                mc_places,
                dealer,
                simulator._units(bench),
                group.condition.estimated,
                simulator._stress_scales(bench),
            )
            ctx_label = f"{type_name}/{group.fixture_name}"
            _compare_mismatch_dealer(
                worker,
                ctx_label,
                dealer,
                group.estimate_protos,
                fixture_units_protos[group.fixture_name],
            )
            sorted_estimates = sorted(dealer.estimates)
            sorted_added = sorted(dealer.added)
            for cid in group.call_ids:
                compared_mc_estimates[cid] = sorted_estimates
                compared_mc_added[cid] = sorted_added
            unit_identities = sorted({u for draw in dealer.draws for u in draw.units})
            for seed in sorted(group.seeds):
                seed_draws = _compare_mismatch_eval(
                    worker,
                    ctx_label,
                    seed,
                    unit_identities,
                    dealer.draws,
                    mismatch_stats,
                )
                for cid in group.call_ids:
                    compared_mc_draws[(cid, seed)] = seed_draws

        # Also exercise representative gradients on real fixtures' `places` when
        # a check's fixtures have places without gradient calls of their own.
        for fixture_name, by_module in sorted(fixture_places_by_module.items()):
            if fixture_name in fixtures_with_real_gradient:
                continue
            places = [
                place
                for module_name in sorted(by_module)
                for place in by_module[module_name]
            ]
            if not places:
                continue
            for idx, probe in enumerate(_probe_gradients()):
                _compare_gradient(
                    worker,
                    f"{type_name}/{fixture_name}/probe_{idx}",
                    probe,
                    places,
                )

        del compile_inputs

    # Verify the compared CompileInputs and plans account for every invocation
    # and simulated stage recorded in the pool's merged Preparation manifest,
    # and that every Monte Carlo mismatch session/seed and every manifest-implied
    # fixture's subcircuits were compared.
    _verify_against_manifest(invocations, compared_call_ids, round_responses, stages)
    _verify_mismatch_coverage(
        invocations,
        has_seen_mismatch_requests,
        call_mc_seeds,
        call_declined_estimates,
        compared_mc_draws,
        compared_mc_estimates,
        compared_mc_added,
        mismatch_stats,
    )
    _verify_subcircuits_coverage(required_subcircuits, compared_subcircuits)

    # 4. Compare readback leaves on every collected (seed, negated) pair.
    for seed, negated in sorted(seen_readback):
        _compare_readback(worker, "show", seed, negated, _OUTPUT_DIR)

    return mismatch_stats


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Compare Rust sim_compile leaves against Python on real pool inputs."
    )
    parser.add_argument("--compare-rust", required=True)
    parser.add_argument("--cell-devices", required=True)
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--stages", type=int, required=True)
    parser.add_argument("--empty-pool", action="store_true", default=False)
    parser.add_argument("--expected-type", action="append", default=[])
    parser.add_argument("--inputs", action="append", default=[])
    parser.add_argument("--plans", action="append", default=[])
    parser.add_argument("--final-plans", action="append", default=[])
    return parser


def main(argv: Sequence[str] | None = None) -> None:
    parsed = arguments.parse(_build_parser(), sys.argv[1:] if argv is None else argv)

    expected_types = _parse_unique_types(parsed.expected_type)
    raw_inputs = _parse_unique_kv(parsed.inputs, "--inputs")
    raw_plans = _parse_unique_stage_kv(parsed.plans)
    raw_final_plans = _parse_unique_kv(parsed.final_plans, "--final-plans")

    # Validate manifest completeness before resolving runfiles or spawning Rust.
    _validate_expected(
        stages=parsed.stages,
        expected_types=expected_types,
        empty_pool=parsed.empty_pool,
        inputs_by_type={k: Path(v) for k, v in raw_inputs.items()},
        plans_by_stage={k: Path(v) for k, v in raw_plans.items()},
        final_plans_by_type={k: Path(v) for k, v in raw_final_plans.items()},
    )

    compare_rust = _runfile(parsed.compare_rust)
    cell_devices_path = _runfile(parsed.cell_devices)
    manifest_path = _runfile(parsed.manifest)
    inputs_by_type = {k: _runfile(v) for k, v in raw_inputs.items()}
    plans_by_stage = {k: _runfile(v) for k, v in raw_plans.items()}
    final_plans_by_type = {k: _runfile(v) for k, v in raw_final_plans.items()}

    with _Worker(compare_rust) as worker:
        stats = compare_pool(
            worker,
            cell_devices_path,
            manifest_path=manifest_path,
            stages=parsed.stages,
            expected_types=expected_types,
            empty_pool=parsed.empty_pool,
            inputs_by_type=inputs_by_type,
            plans_by_stage=plans_by_stage,
            final_plans_by_type=final_plans_by_type,
        )
    print(
        f"MISMATCH_SUMMARY: total_draws={stats.total_draws} "
        f"differing_draws={stats.differing_draws} "
        f"max_abs_delta={stats.max_abs_delta!r} "
        f"max_rel_delta={stats.max_rel_delta!r}"
    )
    print(
        f"SUBCIRCUITS_SUMMARY: fixture_packages={stats.subcircuits.fixture_packages} "
        f"unique_packages={stats.subcircuits.unique_packages} "
        f"total_bytes={stats.subcircuits.total_bytes}"
    )


if __name__ == "__main__":
    main()
