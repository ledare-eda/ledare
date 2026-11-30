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
import re
import struct
import subprocess
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import TypeVar
from unittest import mock

from python.runfiles import runfiles

from ledare import arguments
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim import gradient as gradient_lib
from ledare.sim import mismatch as mismatch_lib
from ledare.sim import netlister, session_pb2, simulator, spice_writer, stress
from ledare.sim import readback as readback_lib
from ledare.sim.compile import compare_pb2, compile_pb2
from ledare.spec import preparation_pb2
from ledare.spec.conditions import Condition
from ledare.spec.measurements import measurement_type as mt_lib
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import compile as compile_lib
from ledare.spec.measurements.framework import protocol as protocol_lib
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
    """Aggregated `spice_writer.subcircuits` comparison counts across one pool.

    Byte-compared packages and expected-refusal packages are tracked separately
    so a refusal never stands in for compared SPICE bytes."""

    fixture_packages: int = 0
    unique_packages: int = 0
    total_bytes: int = 0
    refusal_packages: int = 0
    unique_refusals: int = 0


@dataclass
class _ModuleLinesStats:
    """Aggregated `spice_writer.module_lines` comparison counts across one pool."""

    nominal_modules: int = 0
    gradient_modules: int = 0
    probe_modules: int = 0
    unique_calls: int = 0
    total_bytes: int = 0


@dataclass(frozen=True)
class _GradientRequirement:
    """Independently derived required module inventory and per-module expected
    finger placement counts for a gradient (real or synthetic probe) check."""

    modules: frozenset[str]
    finger_counts: Mapping[str, int]


@dataclass
class _CircuitStats:
    """Aggregated `netlister.circuit` comparison counts across one pool."""

    planned_simulations: int = 0
    unique_calls: int = 0
    mc_calls: int = 0
    gradient_calls: int = 0
    noise_calls: int = 0
    driven_calls: int = 0
    shared_calls: int = 0
    probe_calls: int = 0
    total_bytes: int = 0
    total_devices: int = 0


@dataclass(frozen=True)
class _CircuitOutcome:
    """Verified Python/Rust `netlister.circuit` outcome cached by exact input digest."""

    with_dealer: bool
    mosfets: spice_writer.Mosfets
    stressed: tuple[spice_writer.Stressed, ...]
    dealer_estimates: tuple[str, ...]
    dealer_added: tuple[str, ...]
    byte_len: int
    device_count: int
    text: str
    draws: tuple[tuple[str, tuple[str, ...]], ...]
    devices: tuple[str, ...] | None


@dataclass(frozen=True)
class _DeckRecord:
    """Per-planned-simulation Rust-verified full deck compilation record."""

    digest: str
    rust_digest: str
    seed: int
    commands: tuple[str, ...]
    plot_prefixes: tuple[str, ...]
    mismatch_models: bool
    shared: int
    seams: tuple[int, ...]
    estimates: tuple[str, ...]
    added: tuple[str, ...]
    read_back: str
    mosfets: int
    fingers: int
    probes: tuple[str, ...]
    stressed: preparation_pb2.StressedSession | None
    differing_mc: bool
    request_bytes: int


@dataclass(frozen=True)
class _PlannedCircuitRecord:
    """Per-planned-simulation verified record keyed by `(call_id, stage, plan_index)`."""

    digest: str
    mismatch_models: bool
    read_back: str
    mosfets: spice_writer.Mosfets
    dealer_estimates: tuple[str, ...]
    dealer_added: tuple[str, ...]
    stressed: preparation_pb2.StressedSession | None
    has_gradient: bool = False
    with_devices: bool = False
    is_driven: bool = False
    is_shared: bool = False
    deck_record: _DeckRecord | None = None


@dataclass
class _AdaptStats:
    """Aggregated 4f-1a input-adaptation comparison counts across one pool."""

    conditions: int = 0
    unique_conditions: int = 0
    fixtures: int = 0
    unique_fixtures: int = 0
    simulations: int = 0
    unique_simulations: int = 0
    driven: int = 0
    unique_driven: int = 0


@dataclass
class _DeckStats:
    """Aggregated 4f-1b full deck compilation comparison counts across one pool."""

    planned_simulations: int = 0
    unique_calls: int = 0
    byte_identical: int = 0
    mc_mismatch: int = 0
    differing_mc_sims: int = 0
    total_request_bytes: int = 0


@dataclass
class _MismatchStats:
    """Aggregated comparison statistics across real calls in one pool."""

    total_draws: int = 0
    differing_draws: int = 0
    max_abs_delta: float = 0.0
    max_rel_delta: float = 0.0
    subcircuits: _SubcircuitsStats = field(default_factory=_SubcircuitsStats)
    module_lines: _ModuleLinesStats = field(default_factory=_ModuleLinesStats)
    circuit: _CircuitStats = field(default_factory=_CircuitStats)
    adapt: _AdaptStats = field(default_factory=_AdaptStats)
    deck: _DeckStats = field(default_factory=_DeckStats)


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


def _expected_subcircuit_refusal(
    package: circuit_pb2.Package,
    pdk: pdk_pb2.Pdk,
) -> str | None:
    """Returns the exact expected `spice_writer.subcircuits` refusal message
    when `package` is a single-module extracted DUT whose MOSFETs require a
    stress scale on `pdk` (`Simulation.stress_subcircuits`), or `None` when
    `subcircuits` must produce byte-identical SPICE output.

    Multi-module closures always return `None` so an early refusal from one
    module can never mask or mark another module in the closure covered.
    """
    if (
        len(package.modules) != 1
        or package.modules[0].WhichOneof("body") != "external_spice"
        or not pdk.simulation.HasField("stress_subcircuits")
    ):
        return None
    module = package.modules[0]
    try:
        spice = spice_writer.parsed(module.name, module.external_spice.spice, pdk)
    except spice_writer.NetlistError:
        return None
    if spice.subckt != module.external_spice.subckt:
        return None
    class_cells = {
        mosfet.cell.lower()
        for dc in pdk.device_classes
        for mosfet in (dc.nmos, dc.pmos)
    }
    if spice.subckt.lower() in class_cells:
        return None
    for card in spice.cards:
        if card.name[0] == "X" and card.cell.lower() in class_cells:
            return (
                f"{module.name}: line {card.line}: {card.name} is an instance of a "
                "MOSFET of the PDK's classes without a scale of Ledare's estimate "
                "of the stress, which the PDK's subcircuits would take as 0, its "
                "models without the estimate, whatever the block chose: give the "
                "extracted block the block's choice (Block.stress_scale; "
                "ledare/spec/dut/block.py, `with_stress`)"
            )
    return None


def _required_subcircuits(
    fixture: compile_pb2.Fixture,
    pdk: pdk_pb2.Pdk | None = None,
) -> tuple[set[str], set[str]]:
    """Derives required subcircuit labels purely from `fixture.testbench`'s own
    manufacturable DUT modules and `pdk`, independent of `fixture.annotated` or
    package selection, returning `(required_bytes, required_refusals)`.

    - An `external_spice` DUT module requires `annotated:<name>` as bytes, and
      `external:<name>` as either an expected refusal (only when `pdk` has
      `stress_subcircuits` and the module instantiates a MOSFET class cell) or
      as bytes otherwise.
    - A schematic DUT module ALWAYS requires `schematic:<name>` as bytes (never
      satisfied by an early refusal from an extracted child).
    """
    required_bytes: set[str] = set()
    required_refusals: set[str] = set()
    for module in fixture.testbench.modules:
        if module.kind != circuit_pb2.Module.MANUFACTURABLE:
            continue
        if module.WhichOneof("body") == "external_spice":
            required_bytes.add(f"annotated:{module.name}")
            ext_pkg = circuit_pb2.Package(top=module.name, modules=[module])
            if (
                pdk is not None
                and _expected_subcircuit_refusal(ext_pkg, pdk) is not None
            ):
                required_refusals.add(f"external:{module.name}")
            else:
                required_bytes.add(f"external:{module.name}")
        else:
            required_bytes.add(f"schematic:{module.name}")
    return required_bytes, required_refusals


def _module_closure(
    root: circuit_pb2.Module,
    modules_by_name: Mapping[str, circuit_pb2.Module],
) -> tuple[circuit_pb2.Package, bool]:
    """Builds a closed manufacturable `Package` rooted at schematic module
    `root`, keeping the exact module names each parent references (including
    any extracted `external_spice` child module as the fixture holds it).

    Returns `(package, has_external_spice)`.
    """
    ordered: list[circuit_pb2.Module] = []
    seen: set[str] = set()
    has_external = False

    def visit(mod: circuit_pb2.Module) -> None:
        nonlocal has_external
        if mod.name in seen:
            return
        seen.add(mod.name)
        if mod.WhichOneof("body") == "external_spice":
            has_external = True
            ordered.append(mod)
            return
        if mod.WhichOneof("body") == "netlist":
            for inst in mod.netlist.instances:
                child = modules_by_name.get(inst.module)
                if child is not None:
                    visit(child)
        ordered.append(mod)

    visit(root)
    return circuit_pb2.Package(top=root.name, modules=ordered), has_external


def _select_subcircuit_packages(
    context: str,
    fixture: compile_pb2.Fixture,
) -> list[tuple[str, circuit_pb2.Package, bool]]:
    """Selects manufacturable subcircuit packages per DUT module in
    `fixture.testbench`, returning `(label, package, is_external)`:

    - Every `external_spice` DUT module requires a non-empty
      `annotated.schematic` (a missing annotation raises `AssertionError`
      naming the fixture, module, and testbench instance(s)), and yields both
      `annotated:<name>` (`is_external=False`) and `external:<name>`
      (`is_external=True`).
    - Every schematic DUT module is selected on its own under the exact module
      names it references (closed over its transitive dependencies, including
      any extracted `external_spice` child module as the fixture holds it),
      regardless of whether sibling or child modules are `external_spice`.
    """
    annotated_schematics: dict[str, circuit_pb2.Package] = {
        ann.module: ann.schematic
        for ann in fixture.annotated
        if ann.HasField("schematic") and ann.schematic.modules
    }
    instances_by_module = _module_instances(fixture.testbench)
    modules_by_name = {m.name: m for m in fixture.testbench.modules}

    packages: list[tuple[str, circuit_pb2.Package, bool]] = []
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
            packages.append((f"annotated:{module.name}", ann_pkg, False))
            packages.append(
                (
                    f"external:{module.name}",
                    circuit_pb2.Package(top=module.name, modules=[module]),
                    True,
                )
            )
        else:
            pkg, has_ext = _module_closure(module, modules_by_name)
            packages.append((f"schematic:{module.name}", pkg, has_ext))
    return packages


def _compare_subcircuits(
    worker: _Worker,
    context: str,
    package: circuit_pb2.Package,
    pdk: pdk_pb2.Pdk,
    *,
    expected_refusal: str | None = None,
) -> tuple[str, int]:
    """Compares Python and Rust `spice_writer.subcircuits(package, pdk)`.

    When `expected_refusal` is `None`, requires non-empty byte-identical SPICE
    output and returns `("bytes", byte_len)`. When `expected_refusal` is given,
    requires BOTH Python and Rust to refuse with that exact message and returns
    `("refusal", 0)` so refusals are reported separately from byte parity and
    can never stand in for compared bytes.
    """
    req = compare_pb2.SubcircuitsRequest(package=package, pdk=pdk)
    resp = worker.call(compare_pb2.Request(subcircuits=req)).subcircuits

    try:
        py_text = spice_writer.subcircuits(package, pdk)
    except spice_writer.NetlistError as error:
        if expected_refusal is None:
            raise AssertionError(
                f"{context}: unexpected Python subcircuits error: {error}"
            ) from None
        if str(error) != expected_refusal:
            raise AssertionError(
                f"{context}: Python subcircuits refusal mismatch: "
                f"expected={expected_refusal!r}, got={str(error)!r}"
            ) from None
        if resp.error != expected_refusal:
            raise AssertionError(
                f"{context}: Rust subcircuits refusal mismatch: "
                f"expected={expected_refusal!r}, got={resp.error!r}"
            ) from None
        return "refusal", 0
    if expected_refusal is not None:
        raise AssertionError(
            f"{context}: expected subcircuits refusal {expected_refusal!r}, "
            "but Python succeeded"
        )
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
    return "bytes", len(py_bytes)


def _verify_subcircuits_coverage(
    required_bytes: Mapping[tuple[str, str], set[str]],
    compared_bytes: Mapping[tuple[str, str], set[str]],
    required_refusals: Mapping[tuple[str, str], set[str]] | None = None,
    compared_refusals: Mapping[tuple[str, str], set[str]] | None = None,
) -> None:
    """Ensures every fixture implied by the pool's manifest had every required
    byte-compared DUT subcircuit compared with bytes and every expected-refusal
    DUT subcircuit matched with its exact refusal, kept strictly separate."""
    for key, req_labels in sorted(required_bytes.items()):
        got_labels = compared_bytes.get(key, set())
        missing = sorted(req_labels - got_labels)
        if missing:
            raise AssertionError(
                f"subcircuits byte coverage mismatch for fixture {key[0]}/{key[1]}: "
                f"missing required DUT subcircuit(s) {missing!r} "
                f"(compared bytes: {sorted(got_labels)!r})"
            )
    for key, req_labels in sorted((required_refusals or {}).items()):
        got_labels = (compared_refusals or {}).get(key, set())
        missing = sorted(req_labels - got_labels)
        if missing:
            raise AssertionError(
                f"subcircuits refusal coverage mismatch for fixture "
                f"{key[0]}/{key[1]}: missing expected refusal(s) {missing!r} "
                f"(compared refusals: {sorted(got_labels)!r})"
            )


def _place_to_proto(place: gradient_lib.Place) -> compile_pb2.Place:
    return compile_pb2.Place(
        device=place.device,
        polarity=place.polarity,
        x=Quantity(value=place.x, unit="nm"),
        y=Quantity(value=place.y, unit="nm"),
        instance=place.instance,
    )


def _check_stressed_records(
    context: str,
    py_stressed: Sequence[spice_writer.Stressed],
    rs_stressed: Sequence[compare_pb2.StressedRecord],
) -> None:
    """Asserts exact parity between Python and Rust `Stressed` records,
    comparing scale values by IEEE-754 bit pattern so signed zeros and
    non-finite values can never silently match."""
    if len(rs_stressed) != len(py_stressed):
        raise AssertionError(
            f"{context}: Stressed count mismatch: "
            f"python={len(py_stressed)}, rust={len(rs_stressed)}"
        )
    for py_rec, rs_rec in zip(py_stressed, rs_stressed, strict=True):
        if (
            rs_rec.module != py_rec.module
            or rs_rec.instances != py_rec.instances
            or rs_rec.scaled != py_rec.scaled
        ):
            raise AssertionError(
                f"{context}: Stressed record mismatch: "
                f"python={py_rec!r}, rust=({rs_rec.module!r}, {rs_rec.instances}, "
                f"{rs_rec.scaled}, {list(rs_rec.scales)!r})"
            )
        py_scale_bits = sorted(_float_bits(s) for s in py_rec.scales)
        rs_scale_bits = sorted(_float_bits(s) for s in rs_rec.scales)
        if rs_scale_bits != py_scale_bits:
            raise AssertionError(
                f"{context}: Stressed scale bits mismatch: "
                f"python={sorted(py_rec.scales)!r}, rust={list(rs_rec.scales)!r}"
            )


def _compare_module_lines(
    worker: _Worker,
    context: str,
    module: circuit_pb2.Module,
    pdk: pdk_pb2.Pdk | None,
    ports: dict[str, list[str]],
    subckts: dict[str, str],
    top: bool,
    *,
    fingers: Sequence[gradient_lib.Place] | None = None,
    gradient_proto: compile_pb2.Gradient | None = None,
    path: str = "",
    stress_scale: float | None = None,
    allow_error: bool = False,
) -> int:
    """Compares Python and Rust `spice_writer.module_lines` on `module` with
    0 byte diffs in SPICE lines, exact `Stressed` parity (IEEE-754 scale bits),
    and exact `Mosfets` parity. Returns the byte length of the joined lines."""
    req = compare_pb2.ModuleLinesRequest(
        module=module,
        top=top,
        has_fingers=fingers is not None,
        path=path,
    )
    if pdk is not None:
        req.pdk.CopyFrom(pdk)
    for mod_name, mod_ports in sorted(ports.items()):
        req.ports.add(module=mod_name, ports=mod_ports)
    for mod_name, subckt in sorted(subckts.items()):
        req.subckts.add(module=mod_name, subckt=subckt)
    if fingers is not None:
        req.fingers.extend(_place_to_proto(p) for p in fingers)
    if gradient_proto is not None:
        req.gradient.CopyFrom(gradient_proto)
    if stress_scale is not None:
        req.stress_scale = stress_scale

    resp = worker.call(compare_pb2.Request(module_lines=req)).module_lines

    py_gradient = _py_gradient(gradient_proto) if gradient_proto is not None else None
    py_stressed: list[spice_writer.Stressed] = []
    py_counted: dict[str, spice_writer.Mosfets] = {}
    try:
        py_lines = spice_writer.module_lines(
            module,
            pdk,
            ports,
            subckts,
            top,
            fingers=fingers,
            gradient=py_gradient,
            path=path,
            stress_scale=stress_scale,
            stressed=py_stressed,
            counted=py_counted,
        )
    except spice_writer.NetlistError as error:
        if not allow_error:
            raise AssertionError(
                f"{context}: unexpected Python module_lines error: {error}"
            ) from None
        if resp.error != str(error):
            raise AssertionError(
                f"{context}: module_lines error mismatch: "
                f"python={str(error)!r}, rust={resp.error!r}"
            ) from None
        return 0
    if resp.error:
        raise AssertionError(
            f"{context}: unexpected Rust module_lines error: {resp.error}"
        )

    rs_lines = list(resp.lines)
    py_bytes = "\n".join(py_lines).encode()
    rs_bytes = "\n".join(rs_lines).encode()
    if rs_lines != py_lines or rs_bytes != py_bytes:
        raise AssertionError(
            f"{context}: module_lines SPICE bytes differ "
            f"(python {len(py_lines)} lines / {len(py_bytes)} bytes vs "
            f"rust {len(rs_lines)} lines / {len(rs_bytes)} bytes)"
        )
    _check_stressed_records(context, py_stressed, resp.stressed)

    py_mosfets = py_counted.get(module.name)
    if py_mosfets is None:
        if resp.has_counted:
            raise AssertionError(
                f"{context}: unexpected Rust Mosfets count "
                f"({resp.mosfet_instances}, {resp.mosfet_fingers})"
            )
    else:
        if not resp.has_counted:
            raise AssertionError(
                f"{context}: missing Rust Mosfets count (python={py_mosfets!r})"
            )
        if (resp.mosfet_instances, resp.mosfet_fingers) != (
            py_mosfets.instances,
            py_mosfets.fingers,
        ):
            raise AssertionError(
                f"{context}: Mosfets count mismatch: "
                f"python=({py_mosfets.instances}, {py_mosfets.fingers}), "
                f"rust=({resp.mosfet_instances}, {resp.mosfet_fingers})"
            )
    return len(py_bytes)


def _module_lines_digest(
    pdk_digest: bytes,
    module: circuit_pb2.Module,
    ports: Mapping[str, Sequence[str]],
    subckts: Mapping[str, str],
    top: bool,
    *,
    fingers: Sequence[gradient_lib.Place] | None,
    grad_bytes: bytes,
    stress_scale: float | None,
) -> bytes:
    """Content hash for deduplicating identical `module_lines` calls while
    preserving signed-zero stress scale bits and `fingers=None` vs `[]`."""
    h = hashlib.sha256()
    h.update(pdk_digest)
    h.update(b"\x01" if top else b"\x00")
    h.update(module.SerializeToString(deterministic=True))
    h.update(b"\0")
    for mod_name, mod_ports in sorted(ports.items()):
        h.update(mod_name.encode())
        h.update(b":")
        for p in mod_ports:
            h.update(p.encode())
            h.update(b",")
        h.update(b";")
    h.update(b"\0")
    for mod_name, subckt in sorted(subckts.items()):
        h.update(mod_name.encode())
        h.update(b"=")
        h.update(subckt.encode())
        h.update(b";")
    h.update(b"\0")
    if stress_scale is not None:
        h.update(b"S")
        h.update(_float_bits(stress_scale))
    else:
        h.update(b"N")
    h.update(b"\0")
    h.update(grad_bytes)
    h.update(b"\0")
    if fingers is not None:
        h.update(b"F")
        for place in fingers:
            h.update(_place_to_proto(place).SerializeToString(deterministic=True))
            h.update(b"\0")
    else:
        h.update(b"N")
    return h.digest()


def _module_has_mosfets(
    module: circuit_pb2.Module,
    modules_by_name: Mapping[str, circuit_pb2.Module],
) -> bool:
    """Whether `module` or any schematic child it instantiates contains a
    MOSFET device (derived purely from `fixture.testbench`, apart from
    `netlister._placed`)."""
    if module.WhichOneof("body") != "netlist":
        return False
    if any(d.HasField("mosfet") for d in module.netlist.devices):
        return True
    return any(
        _module_has_mosfets(modules_by_name[inst.module], modules_by_name)
        for inst in module.netlist.instances
        if inst.module in modules_by_name
    )


def _required_gradient_inventory(
    fixture: compile_pb2.Fixture,
) -> _GradientRequirement:
    """Derives the required gradient `module_lines` module set and per-module
    expected finger placement counts purely from `fixture.testbench` and
    `fixture.annotated`, before and apart from `netlister._placed` and the
    comparison loop."""
    modules_by_name = {m.name: m for m in fixture.testbench.modules}
    annotated_places: dict[str, list[compile_pb2.Place]] = {
        ann.module: list(ann.places.places)
        for ann in fixture.annotated
        if ann.HasField("places")
    }
    active_places: dict[str, list[compile_pb2.Place]] = {}
    visited: set[str] = set()

    def walk_active(mod_name: str) -> None:
        if mod_name in visited or mod_name not in modules_by_name:
            return
        visited.add(mod_name)
        if mod_name in annotated_places:
            active_places[mod_name] = annotated_places[mod_name]
            return
        mod = modules_by_name[mod_name]
        if mod.WhichOneof("body") == "netlist":
            for inst in mod.netlist.instances:
                walk_active(inst.module)

    walk_active(fixture.testbench.top)

    required_modules: set[str] = {m.name for m in fixture.testbench.modules}
    expected_fingers: dict[str, int] = {}

    for mod_name, places_list in active_places.items():
        mod = modules_by_name[mod_name]
        if mod.WhichOneof("body") != "netlist":
            expected_fingers[mod_name] = len(places_list)
            continue
        counts_by_path: dict[str, int] = {}
        for p in places_list:
            path, _, _dev = p.device.rpartition("/")
            counts_by_path[path] = counts_by_path.get(path, 0) + 1
        expected_fingers[mod_name] = counts_by_path.get("", 0)

        def walk_clones(curr: circuit_pb2.Module, path: str) -> None:
            if curr.WhichOneof("body") != "netlist":
                return
            for inst in curr.netlist.instances:
                block = modules_by_name.get(inst.module)
                if block is None or not _module_has_mosfets(block, modules_by_name):
                    continue
                inner = f"{path}/{inst.name}" if path else inst.name
                clone_name = f"{block.name}__{inner.replace('/', '_')}"
                required_modules.add(clone_name)
                expected_fingers[clone_name] = counts_by_path.get(inner, 0)
                walk_clones(block, inner)

        walk_clones(mod, "")

    return _GradientRequirement(
        modules=frozenset(required_modules),
        finger_counts=expected_fingers,
    )


_GKey = TypeVar("_GKey", bound=tuple[str, str, object])


def _verify_gradient_coverage_map(
    kind: str,
    required: Mapping[_GKey, _GradientRequirement],
    compared: Mapping[_GKey, Mapping[str, int | None]],
) -> None:
    for gkey, req in sorted(
        required.items(), key=lambda kv: (kv[0][0], kv[0][1], str(kv[0][2]))
    ):
        if not req.modules:
            raise AssertionError(
                f"module_lines {kind} coverage mismatch for fixture "
                f"{gkey[0]}/{gkey[1]}: required module inventory is empty"
            )
        if not req.finger_counts:
            raise AssertionError(
                f"module_lines {kind} coverage mismatch for fixture "
                f"{gkey[0]}/{gkey[1]}: fixture has zero active finger placements"
            )
        got = compared.get(gkey)
        if got is None:
            raise AssertionError(
                f"module_lines {kind} coverage mismatch for fixture "
                f"{gkey[0]}/{gkey[1]}: gradient call was never compared"
            )
        missing = sorted(req.modules - set(got))
        if missing:
            raise AssertionError(
                f"module_lines {kind} coverage mismatch for fixture "
                f"{gkey[0]}/{gkey[1]}: missing module(s) {missing!r} "
                f"(compared {sorted(got)!r})"
            )
        for mod_name, expected_count in sorted(req.finger_counts.items()):
            actual_count = got.get(mod_name)
            if actual_count != expected_count:
                raise AssertionError(
                    f"module_lines {kind} finger-placement coverage mismatch for "
                    f"fixture {gkey[0]}/{gkey[1]} module {mod_name!r}: expected "
                    f"{expected_count} finger place(s), compared {actual_count!r}"
                )


def _verify_module_lines_coverage(
    required_nominal: Mapping[tuple[str, str], set[str]],
    compared_nominal: Mapping[tuple[str, str], set[str]],
    required_gradient: Mapping[tuple[str, str, bytes], _GradientRequirement],
    compared_gradient: Mapping[tuple[str, str, bytes], Mapping[str, int | None]],
    required_probes: Mapping[tuple[str, str, int], _GradientRequirement] | None = None,
    compared_probes: Mapping[tuple[str, str, int], Mapping[str, int | None]]
    | None = None,
) -> None:
    """Ensures every manifest-implied fixture had every required nominal module
    compared, every real gradient call had every independently-required module
    and finger placement count compared, and every synthetic probe gradient on
    a placed fixture without real gradient calls was compared with the same
    independent inventory."""
    for key, required_mods in sorted(required_nominal.items()):
        if not required_mods:
            raise AssertionError(
                f"module_lines nominal coverage mismatch for fixture "
                f"{key[0]}/{key[1]}: fixture has zero modules"
            )
        compared_mods = compared_nominal.get(key, set())
        missing = sorted(required_mods - compared_mods)
        if missing:
            raise AssertionError(
                f"module_lines nominal coverage mismatch for fixture "
                f"{key[0]}/{key[1]}: missing module(s) {missing!r} "
                f"(compared {sorted(compared_mods)!r})"
            )
    _verify_gradient_coverage_map("gradient", required_gradient, compared_gradient)
    if required_probes is not None or compared_probes is not None:
        _verify_gradient_coverage_map(
            "probe", required_probes or {}, compared_probes or {}
        )


def _unit_to_proto(unit: mismatch_lib.Unit) -> compile_pb2.Unit:
    return compile_pb2.Unit(
        instance=unit.instance,
        device=unit.device,
        index=unit.index,
        cell=unit.cell,
    )


def _gradient_to_proto(grad: gradient_lib.Gradient) -> compile_pb2.Gradient:
    msg = compile_pb2.Gradient(polarity=grad.polarity, dx=grad.dx, dy=grad.dy)
    if grad.parameter == "threshold":
        msg.threshold.CopyFrom(Quantity(value=grad.size, unit="V/m"))
    elif grad.parameter == "current_factor":
        msg.current_factor.CopyFrom(Quantity(value=grad.size, unit="1/m"))
    else:
        raise AssertionError(f"unknown gradient parameter {grad.parameter!r}")
    return msg


def _estimated_to_proto(est: mismatch_lib.Estimated) -> compile_pb2.Estimate:
    msg = compile_pb2.Estimate(
        name=est.name,
        cell=est.cell,
        parameter=est.parameter,
        parallel=est.parallel,
    )
    if est.scale is not None:
        msg.scale = est.scale
    return msg


def _cell_devices_digest(
    cell_devices: Mapping[str, Sequence[str]],
) -> bytes:
    h = hashlib.sha256()
    for cell, devs in sorted(cell_devices.items()):
        h.update(cell.lower().encode())
        h.update(b":")
        for d in devs:
            h.update(d.encode())
            h.update(b",")
        h.update(b";")
    return h.digest()


def _circuit_digest(
    pdk_digest: bytes,
    package: circuit_pb2.Package,
    *,
    grad_bytes: bytes,
    places: Mapping[str, Sequence[gradient_lib.Place]] | None,
    with_dealer: bool,
    units: Mapping[str, Sequence[mismatch_lib.Unit]] | None,
    estimated_protos: Sequence[compile_pb2.Estimate],
    stress_scales: Mapping[str, float] | None,
    with_devices: bool,
    cell_devices_digest: bytes,
) -> bytes:
    """Content hash for deduplicating identical `netlister.circuit` calls while
    preserving `places` insertion order, signed-zero scale bits, and `with_dealer`
    / `with_devices` flags."""
    h = hashlib.sha256()
    h.update(pdk_digest)
    h.update(package.SerializeToString(deterministic=True))
    h.update(b"\0")
    h.update(grad_bytes)
    h.update(b"\0")
    if places is not None:
        h.update(b"P")
        for mod_name, place_list in places.items():
            h.update(mod_name.encode())
            h.update(b":")
            for p in place_list:
                h.update(_place_to_proto(p).SerializeToString(deterministic=True))
                h.update(b",")
            h.update(b";")
    else:
        h.update(b"N")
    h.update(b"\x01" if with_dealer else b"\x00")
    if units is not None:
        h.update(b"U")
        for mod_name, unit_list in sorted(units.items()):
            h.update(mod_name.encode())
            h.update(b":")
            for u in unit_list:
                h.update(_unit_to_proto(u).SerializeToString(deterministic=True))
                h.update(b",")
            h.update(b";")
    else:
        h.update(b"N")
    h.update(b"\0")
    for est in estimated_protos:
        h.update(est.SerializeToString(deterministic=True))
        if est.HasField("scale"):
            h.update(b"S")
            h.update(_float_bits(est.scale))
        else:
            h.update(b"D")
        h.update(b";")
    h.update(b"\0")
    if stress_scales is not None:
        h.update(b"S")
        for mod_name, scale in sorted(stress_scales.items()):
            h.update(mod_name.encode())
            h.update(b"=")
            h.update(_float_bits(scale))
            h.update(b";")
    else:
        h.update(b"N")
    h.update(b"\x01" if with_devices else b"\x00")
    h.update(cell_devices_digest)
    return h.digest()


def _verify_circuit_against_rust(
    worker: _Worker,
    context: str,
    package: circuit_pb2.Package,
    pdk: pdk_pb2.Pdk | None,
    *,
    gradient_proto: compile_pb2.Gradient | None,
    places: Mapping[str, Sequence[gradient_lib.Place]] | None,
    with_dealer: bool,
    units: Mapping[str, Sequence[mismatch_lib.Unit]] | None,
    estimated_protos: Sequence[compile_pb2.Estimate],
    stress_scales: Mapping[str, float] | None,
    with_devices: bool,
    cell_devices: Mapping[str, Sequence[str]] | None,
    py_text: str,
    py_draws: Sequence[tuple[str, tuple[str, ...]]],
    py_est: Sequence[str],
    py_add: Sequence[str],
    py_stressed: Sequence[spice_writer.Stressed],
    py_counted: Sequence[spice_writer.Mosfets],
    py_devices: Sequence[str] | None,
) -> _CircuitOutcome:
    """Feeds the exact inputs given to Python `netlister.circuit` into Rust
    `netlister::circuit` and requires byte-identical SPICE text, exact `Dealer`
    parity, exact `Stressed` parity (IEEE-754 scale bits), exact `Mosfets`
    parity, and exact flattened noise `devices` parity."""
    req = compare_pb2.CircuitRequest(
        package=package,
        with_dealer=with_dealer,
        with_devices=with_devices,
    )
    if pdk is not None:
        req.pdk.CopyFrom(pdk)
    if gradient_proto is not None:
        req.gradient.CopyFrom(gradient_proto)
    if places is not None:
        # Preserve exact dict insertion order for `_placed`.
        for mod_name, place_list in places.items():
            entry = req.places.add(module=mod_name)
            entry.places.extend(_place_to_proto(p) for p in place_list)
    if units is not None:
        for mod_name, unit_list in sorted(units.items()):
            entry = req.units.add(module=mod_name)
            entry.units.extend(_unit_to_proto(u) for u in unit_list)
    req.estimated.extend(estimated_protos)
    if stress_scales is not None:
        for mod_name, scale in sorted(stress_scales.items()):
            req.stress_scales.add(module=mod_name, scale=scale)
    if cell_devices is not None:
        for cell_name, devs in sorted(cell_devices.items()):
            req.cell_devices.add(cell=cell_name, devices=devs)

    resp = worker.call(compare_pb2.Request(circuit=req)).circuit

    if resp.error:
        raise AssertionError(f"{context}: unexpected Rust circuit error: {resp.error}")

    py_bytes = py_text.encode()
    if not py_bytes:
        raise AssertionError(f"{context}: empty circuit SPICE output")
    rs_bytes = resp.text.encode()
    if rs_bytes != py_bytes:
        raise AssertionError(
            f"{context}: circuit SPICE bytes differ "
            f"(python {len(py_bytes)} bytes vs rust {len(rs_bytes)} bytes)"
        )

    if with_dealer:
        if len(resp.draws) != len(py_draws):
            raise AssertionError(
                f"{context}: circuit Dealer.draws count mismatch: "
                f"python={len(py_draws)}, rust={len(resp.draws)}"
            )
        for idx, ((py_param, py_units), rs_draw) in enumerate(
            zip(py_draws, resp.draws, strict=True)
        ):
            if rs_draw.parameter != py_param or tuple(rs_draw.units) != py_units:
                raise AssertionError(
                    f"{context}: circuit Dealer.draws[{idx}] mismatch: "
                    f"python=({py_param!r}, {py_units!r}), "
                    f"rust=({rs_draw.parameter!r}, {tuple(rs_draw.units)!r})"
                )
        py_est_list = list(py_est)
        if list(resp.dealer_estimates) != py_est_list:
            raise AssertionError(
                f"{context}: circuit Dealer.estimates mismatch: "
                f"python={py_est_list!r}, rust={list(resp.dealer_estimates)!r}"
            )
        py_add_list = list(py_add)
        if list(resp.dealer_added) != py_add_list:
            raise AssertionError(
                f"{context}: circuit Dealer.added mismatch: "
                f"python={py_add_list!r}, rust={list(resp.dealer_added)!r}"
            )
    else:
        if resp.draws or resp.dealer_estimates or resp.dealer_added:
            raise AssertionError(
                f"{context}: unexpected Rust Dealer outputs without dealer"
            )
        py_est_list = []
        py_add_list = []

    _check_stressed_records(context, py_stressed, resp.stressed)

    if len(py_counted) != 1 or not resp.has_counted:
        raise AssertionError(
            f"{context}: circuit Mosfets presence mismatch: "
            f"python={py_counted!r}, rust has_counted={resp.has_counted}"
        )
    py_mos = py_counted[0]
    if (resp.mosfet_instances, resp.mosfet_fingers) != (
        py_mos.instances,
        py_mos.fingers,
    ):
        raise AssertionError(
            f"{context}: circuit Mosfets mismatch: "
            f"python=({py_mos.instances}, {py_mos.fingers}), "
            f"rust=({resp.mosfet_instances}, {resp.mosfet_fingers})"
        )

    if py_devices is not None:
        rs_devices = list(resp.devices)
        py_devices_list = list(py_devices)
        if rs_devices != py_devices_list:
            raise AssertionError(
                f"{context}: circuit flattened devices mismatch: "
                f"python={py_devices_list[:10]!r} (len={len(py_devices_list)}), "
                f"rust={rs_devices[:10]!r} (len={len(rs_devices)})"
            )
        device_count = len(py_devices_list)
    else:
        if resp.devices:
            raise AssertionError(
                f"{context}: unexpected Rust flattened devices without with_devices"
            )
        device_count = 0

    return _CircuitOutcome(
        with_dealer=with_dealer,
        mosfets=py_mos,
        stressed=tuple(py_stressed),
        dealer_estimates=tuple(py_est_list),
        dealer_added=tuple(py_add_list),
        byte_len=len(py_bytes),
        device_count=device_count,
        text=py_text,
        draws=tuple(py_draws),
        devices=tuple(py_devices) if py_devices is not None else None,
    )


def _compare_circuit(
    worker: _Worker,
    context: str,
    package: circuit_pb2.Package,
    pdk: pdk_pb2.Pdk | None,
    *,
    gradient_proto: compile_pb2.Gradient | None = None,
    places: Mapping[str, Sequence[gradient_lib.Place]] | None = None,
    with_dealer: bool = False,
    units: Mapping[str, Sequence[mismatch_lib.Unit]] | None = None,
    estimated_protos: Sequence[compile_pb2.Estimate] = (),
    stress_scales: Mapping[str, float] | None = None,
    with_devices: bool = True,
    cell_devices: Mapping[str, Sequence[str]] | None = None,
) -> _CircuitOutcome:
    """Compares Python `netlister.circuit` and Rust `netlister::circuit` on
    `package` with 0 byte diffs in SPICE text, exact `Dealer` parity (draws,
    estimates, added), exact `Stressed` parity (IEEE-754 scale bits), exact
    `Mosfets` parity, and exact flattened noise `devices` parity."""
    py_gradient = _py_gradient(gradient_proto) if gradient_proto is not None else None
    py_estimated = tuple(
        mismatch_lib.Estimated(
            name=e.name,
            cell=e.cell,
            parameter=e.parameter,
            parallel=e.parallel,
            scale=e.scale if e.HasField("scale") else None,
        )
        for e in estimated_protos
    )
    py_dealer = mismatch_lib.Dealer() if with_dealer else None
    py_stressed: list[spice_writer.Stressed] = []
    py_counted: list[spice_writer.Mosfets] = []
    py_devices: list[str] | None = [] if with_devices else None

    try:
        py_text = netlister.circuit(
            package,
            pdk,
            gradient=py_gradient,
            places=places,
            dealer=py_dealer,
            units=units,
            estimated=py_estimated,
            stress_scales=stress_scales,
            stressed=py_stressed,
            counted=py_counted,
            devices=py_devices,
            cell_devices=cell_devices,
        )
    except spice_writer.NetlistError as error:
        raise AssertionError(
            f"{context}: unexpected Python circuit error: {error}"
        ) from None

    py_draws = (
        tuple((d.parameter, d.units) for d in py_dealer.draws)
        if py_dealer is not None
        else ()
    )
    py_est = sorted(py_dealer.estimates) if py_dealer is not None else []
    py_add = sorted(py_dealer.added) if py_dealer is not None else []
    return _verify_circuit_against_rust(
        worker,
        context,
        package,
        pdk,
        gradient_proto=gradient_proto,
        places=places,
        with_dealer=with_dealer,
        units=units,
        estimated_protos=estimated_protos,
        stress_scales=stress_scales,
        with_devices=with_devices,
        cell_devices=cell_devices,
        py_text=py_text,
        py_draws=py_draws,
        py_est=py_est,
        py_add=py_add,
        py_stressed=py_stressed,
        py_counted=py_counted,
        py_devices=py_devices,
    )


_DEALT_FLOAT_RE = re.compile(
    r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$"
)


def _parse_canonical_u32(text: str) -> int | None:
    """Canonical base-10 non-negative 32-bit integer with no leading zeros
    (except '0'), matching `pool_gate::parse_canonical_u32` (Step 4g)."""
    if not text or not text.isascii() or not text.isdigit():
        return None
    if len(text) > 1 and text.startswith("0"):
        return None
    val = int(text)
    return val if val <= 0xFFFFFFFF else None


def _parse_output_seeds(req: session_pb2.SessionRequest) -> set[int] | None:
    """Extracts the positive Monte Carlo seed set from `req.outputs`'s
    `<seed>_0.raw` analysis outputs (`pool_gate::parse_output_seeds`)."""
    seeds: set[int] = set()
    for out in req.outputs:
        if out.name.endswith("_0.raw"):
            seed = _parse_canonical_u32(out.name[: -len("_0.raw")])
            if seed is not None:
                if seed == 0:
                    return None
                seeds.add(seed)
    return seeds or None


def _strip_dealt_mc_request(
    req: session_pb2.SessionRequest, shared: int, seams: Sequence[int]
) -> tuple[bytes, str, int, tuple[int, ...], int] | None:
    """Structural Decided 4 normalization for a dealt Monte Carlo
    `SessionRequest` (matching `pool_gate::analyze_mismatch_member`, Step 4g).

    Replaces ONLY numeric values on compiler-emitted
    `alterparam ledare_mm_<k>=<val_k>` lines inside verified `setseed <seed>`
    blocks matching `<seed>_0.raw` outputs and contiguous
    `.param ledare_sign=1` + `.param ledare_mm_0..N-1=0` declarations before
    `.control`, adjusts `shared`/`seams` Unicode character offsets, and returns
    the complete deterministically encoded normalized `SessionRequest` bytes
    (preserving all top-level and unknown protobuf fields). Returns `None` if
    ineligible."""
    output_seeds = _parse_output_seeds(req)
    if output_seeds is None:
        return None

    deck = req.deck
    # Split strictly on `\n` (matching Rust `str::split_inclusive('\n')`).
    raw_lines: list[tuple[str, str, bool, int]] = []
    char_pos = 0
    pos = 0
    while pos < len(deck):
        nl = deck.find("\n", pos)
        if nl == -1:
            raw = deck[pos:]
            raw_lines.append((raw, raw, False, char_pos))
            char_pos += len(raw)
            break
        raw = deck[pos : nl + 1]
        raw_lines.append((raw, deck[pos:nl], True, char_pos))
        char_pos += len(raw)
        pos = nl + 1
    deck_chars = char_pos

    control_idx: int | None = None
    endc_idx: int | None = None
    for idx, (_raw, text, _nl, _pos) in enumerate(raw_lines):
        if text == ".control":
            if control_idx is not None:
                return None
            control_idx = idx
        elif text == ".endc":
            if endc_idx is not None:
                return None
            endc_idx = idx
    if control_idx is None or endc_idx is None or control_idx >= endc_idx:
        return None

    sign_idx: int | None = None
    for idx, (_raw, text, _nl, _pos) in enumerate(raw_lines):
        if text == ".param ledare_sign=1":
            if idx >= control_idx or sign_idx is not None:
                return None
            sign_idx = idx
        elif text.startswith(".param ledare_sign"):
            return None
    if sign_idx is None:
        return None

    declared_count = 0
    while sign_idx + 1 + declared_count < control_idx:
        if raw_lines[sign_idx + 1 + declared_count][1] == (
            f".param ledare_mm_{declared_count}=0"
        ):
            declared_count += 1
        else:
            break
    if declared_count == 0:
        return None
    decl_start = sign_idx + 1
    decl_end = decl_start + declared_count
    for idx, (_raw, text, _nl, _pos) in enumerate(raw_lines):
        if (idx < decl_start or idx >= decl_end) and text.startswith(
            ".param ledare_mm_"
        ):
            return None

    control = raw_lines[control_idx + 1 : endc_idx]
    if (
        len(control) < 2
        or control[0][1] != "set filetype=binary"
        or not control[1][1].startswith("setseed ")
    ):
        return None

    seen_draw_seeds: set[int] = set()
    strip_line_prefixes: dict[int, int] = {}
    i = 1
    while i < len(control):
        line_text = control[i][1]
        if not line_text.startswith("setseed "):
            i += 1
            continue
        seed = _parse_canonical_u32(line_text[len("setseed ") :])
        if (
            seed is None
            or seed == 0
            or seed not in output_seeds
            or seed in seen_draw_seeds
        ):
            return None
        seen_draw_seeds.add(seed)
        if (
            i + 3 + declared_count >= len(control)
            or control[i + 1][1] != "alterparam ledare_sign=1"
            or control[i + 2 + declared_count][1] != "mc_source"
            or not control[i + 3 + declared_count][1].startswith("save ")
        ):
            return None
        for k in range(declared_count):
            assign = control[i + 2 + k][1]
            prefix = f"alterparam ledare_mm_{k}="
            if not assign.startswith(prefix):
                return None
            val_str = assign[len(prefix) :]
            if _DEALT_FLOAT_RE.match(val_str) is None:
                return None
            try:
                parsed = float(val_str)
            except ValueError:
                return None
            if not math.isfinite(parsed):
                return None
            global_idx = control_idx + 1 + i + 2 + k
            strip_line_prefixes[global_idx] = len(prefix)
        i += 3 + declared_count

    if seen_draw_seeds != output_seeds or not strip_line_prefixes:
        return None

    stripped_spans: list[tuple[int, int]] = []
    out_parts: list[str] = []
    for global_idx, (raw, text, has_nl, char_start) in enumerate(raw_lines):
        prefix_len = strip_line_prefixes.get(global_idx)
        if prefix_len is not None:
            val_start = char_start + prefix_len
            val_end = val_start + len(text) - prefix_len
            stripped_spans.append((val_start, val_end))
            out_parts.append(text[:prefix_len] + ("\n" if has_nl else ""))
        else:
            out_parts.append(raw)

    if shared == 0 and seams:
        return None

    def _adjust_offset(off: int) -> int | None:
        if off == 0:
            return 0
        if off < 0 or off > deck_chars:
            return None
        removed = 0
        for val_start, val_end in stripped_spans:
            if val_start < off <= val_end:
                return None
            if val_end < off:
                removed += val_end - val_start
        return off - removed

    norm_shared = _adjust_offset(shared)
    if norm_shared is None:
        return None
    norm_seams_list: list[int] = []
    for seam in seams:
        norm_seam = _adjust_offset(seam)
        if norm_seam is None:
            return None
        norm_seams_list.append(norm_seam)

    stripped_deck = "".join(out_parts)
    norm_req = session_pb2.SessionRequest()
    norm_req.CopyFrom(req)
    norm_req.deck = stripped_deck
    return (
        norm_req.SerializeToString(deterministic=True),
        stripped_deck,
        norm_shared,
        tuple(norm_seams_list),
        len(strip_line_prefixes),
    )


def _register_context(
    worker: _Worker,
    *,
    pdk_key: bytes = b"",
    pdk: pdk_pb2.Pdk | None = None,
    fixture_key: bytes = b"",
    fixture: compile_pb2.Fixture | None = None,
    cell_devices_key: bytes = b"",
    cell_devices: Mapping[str, Sequence[str]] | None = None,
) -> None:
    """Registers immutable PDK/fixture/cell_devices artifacts once in
    `compare_main`'s session cache so per-simulation requests stay small."""
    req = compare_pb2.RegisterContextRequest()
    if pdk_key and pdk is not None:
        req.pdk_key = pdk_key
        req.pdk.CopyFrom(pdk)
    if fixture_key and fixture is not None:
        req.fixture_key = fixture_key
        req.fixture.CopyFrom(fixture)
    if cell_devices_key and cell_devices is not None:
        req.cell_devices_key = cell_devices_key
        for cell, devs in sorted(cell_devices.items()):
            req.cell_devices.add(cell=cell, devices=list(devs))
    resp = worker.call(compare_pb2.Request(register_context=req)).register_context
    if resp.error:
        raise AssertionError(f"register_context failed: {resp.error}")


def _assert_compiled_metadata_parity(
    context: str,
    resp: compare_pb2.CompileSimulationResponse,
    *,
    expected_seed: int,
    expected_commands: Sequence[str],
    expected_plot_prefixes: Sequence[str],
    expected_mismatch_models: bool,
    expected_estimates: Sequence[str],
    expected_added: Sequence[str],
    expected_read_back: str,
    expected_mosfets: int,
    expected_fingers: int,
    expected_probes: Sequence[str],
    expected_stressed: preparation_pb2.StressedSession | None,
) -> None:
    """Checks every non-request metadata field of `CompileSimulationResponse`
    against the expected Python `PlannedSimulation` fields."""
    if resp.seed != expected_seed:
        raise AssertionError(
            f"{context}: compile_simulation seed mismatch: "
            f"python={expected_seed}, rust={resp.seed}"
        )
    if list(resp.commands) != list(expected_commands):
        raise AssertionError(
            f"{context}: compile_simulation commands mismatch: "
            f"python={list(expected_commands)!r}, rust={list(resp.commands)!r}"
        )
    if list(resp.plot_prefixes) != list(expected_plot_prefixes):
        raise AssertionError(
            f"{context}: compile_simulation plot_prefixes mismatch: "
            f"python={list(expected_plot_prefixes)!r}, rust={list(resp.plot_prefixes)!r}"
        )
    if resp.mismatch_models != expected_mismatch_models:
        raise AssertionError(
            f"{context}: compile_simulation mismatch_models mismatch: "
            f"python={expected_mismatch_models}, rust={resp.mismatch_models}"
        )
    if list(resp.estimates) != list(expected_estimates):
        raise AssertionError(
            f"{context}: compile_simulation estimates mismatch: "
            f"python={list(expected_estimates)!r}, rust={list(resp.estimates)!r}"
        )
    if list(resp.added) != list(expected_added):
        raise AssertionError(
            f"{context}: compile_simulation added mismatch: "
            f"python={list(expected_added)!r}, rust={list(resp.added)!r}"
        )
    if resp.read_back != expected_read_back:
        raise AssertionError(
            f"{context}: compile_simulation read_back mismatch: "
            f"python={expected_read_back!r}, rust={resp.read_back!r}"
        )
    if (resp.mosfets, resp.fingers) != (expected_mosfets, expected_fingers):
        raise AssertionError(
            f"{context}: compile_simulation mosfets/fingers mismatch: "
            f"python=({expected_mosfets}, {expected_fingers}), "
            f"rust=({resp.mosfets}, {resp.fingers})"
        )
    if list(resp.probes) != list(expected_probes):
        raise AssertionError(
            f"{context}: compile_simulation probes mismatch: "
            f"python={list(expected_probes)!r}, rust={list(resp.probes)!r}"
        )
    py_has_stressed = expected_stressed is not None
    rs_has_stressed = bool(resp.stressed)
    if rs_has_stressed != py_has_stressed:
        raise AssertionError(
            f"{context}: compile_simulation StressedSession presence mismatch: "
            f"python={py_has_stressed}, rust={rs_has_stressed}"
        )
    if expected_stressed is not None:
        if len(resp.stressed) != len(expected_stressed.modules):
            raise AssertionError(
                f"{context}: compile_simulation StressedSession module count mismatch: "
                f"python={len(expected_stressed.modules)}, rust={len(resp.stressed)}"
            )
        for idx, (py_mod, rs_mod) in enumerate(
            zip(expected_stressed.modules, resp.stressed, strict=True)
        ):
            if (
                rs_mod.module != py_mod.module
                or rs_mod.instances != py_mod.instances
                or rs_mod.scaled != py_mod.scaled
                or [_float_bits(x) for x in rs_mod.scales]
                != [_float_bits(x) for x in py_mod.scales]
            ):
                raise AssertionError(
                    f"{context}: compile_simulation StressedSession[{idx}] mismatch: "
                    f"python={py_mod!r}, rust={rs_mod!r}"
                )


def _build_compile_simulation_request(
    condition_msg: compile_pb2.Condition,
    plan_msg: compile_pb2.Simulation,
    *,
    read_back_name: str,
    expected_request_sha256: str = "",
    fixture_msg: compile_pb2.Fixture | None = None,
    fixture_key: bytes = b"",
    pdk_msg: pdk_pb2.Pdk | None = None,
    pdk_key: bytes = b"",
    cell_devices: Mapping[str, Sequence[str]] | None = None,
    cell_devices_key: bytes = b"",
) -> compare_pb2.CompileSimulationRequest:
    req = compare_pb2.CompileSimulationRequest(
        condition=condition_msg,
        simulation=plan_msg,
        read_back=read_back_name,
        expected_request_sha256=expected_request_sha256,
    )
    if fixture_key:
        req.fixture_key = fixture_key
    elif fixture_msg is not None:
        req.fixture.CopyFrom(fixture_msg)
    if pdk_key:
        req.pdk_key = pdk_key
    elif pdk_msg is not None:
        req.pdk.CopyFrom(pdk_msg)
    if cell_devices_key:
        req.cell_devices_key = cell_devices_key
        req.has_cell_devices = True
    elif cell_devices is not None:
        req.has_cell_devices = True
        for cell, devs in sorted(cell_devices.items()):
            req.cell_devices.add(cell=cell, devices=list(devs))
    return req


def _compare_compiled_simulation_against_cached(
    worker: _Worker,
    context: str,
    condition_msg: compile_pb2.Condition,
    plan_msg: compile_pb2.Simulation,
    cached: _DeckRecord,
    *,
    expected_seed: int,
    read_back_name: str,
    fixture_key: bytes,
    pdk_key: bytes,
    cell_devices_key: bytes,
) -> _DeckRecord | None:
    """Invokes Rust `deck::compile_simulation` for a distinct `(fixture,
    condition, plan)` whose Python `PlannedSimulation` is identical to `cached`
    apart from `session.seed = expected_seed` (for example, another sample in
    the same Monte Carlo session chunk). Returns the verified `_DeckRecord`
    when Rust matches `cached.digest` byte-for-byte, or `None` so the caller
    falls back to full Python `protocol.planned` + Decided 4 / diff reporting."""
    req = _build_compile_simulation_request(
        condition_msg,
        plan_msg,
        read_back_name=read_back_name,
        expected_request_sha256=cached.digest,
        fixture_key=fixture_key,
        pdk_key=pdk_key,
        cell_devices_key=cell_devices_key,
    )
    resp = worker.call(compare_pb2.Request(compile_simulation=req)).compile_simulation
    if resp.error:
        raise AssertionError(
            f"{context}: unexpected Rust compile_simulation error: {resp.error}"
        )
    if not resp.request_matched:
        return None
    if resp.digest != cached.digest:
        raise AssertionError(
            f"{context}: Rust returned request_matched=True with mismatched digest "
            f"{resp.digest!r} != {cached.digest!r}"
        )
    _assert_compiled_metadata_parity(
        context,
        resp,
        expected_seed=expected_seed,
        expected_commands=cached.commands,
        expected_plot_prefixes=cached.plot_prefixes,
        expected_mismatch_models=cached.mismatch_models,
        expected_estimates=cached.estimates,
        expected_added=cached.added,
        expected_read_back=cached.read_back,
        expected_mosfets=cached.mosfets,
        expected_fingers=cached.fingers,
        expected_probes=cached.probes,
        expected_stressed=cached.stressed,
    )
    if resp.shared != cached.shared:
        raise AssertionError(
            f"{context}: compile_simulation shared length mismatch: "
            f"python={cached.shared}, rust={resp.shared}"
        )
    if tuple(resp.seams) != cached.seams:
        raise AssertionError(
            f"{context}: compile_simulation seams mismatch: "
            f"python={list(cached.seams)!r}, rust={list(resp.seams)!r}"
        )
    return replace(cached, seed=expected_seed, rust_digest=resp.digest)


def _compare_compiled_simulation(
    worker: _Worker,
    context: str,
    condition_msg: compile_pb2.Condition,
    plan_msg: compile_pb2.Simulation,
    py_planned: protocol_pb2.PlannedSimulation,
    *,
    read_back_name: str,
    fixture_msg: compile_pb2.Fixture | None = None,
    fixture_key: bytes = b"",
    pdk_msg: pdk_pb2.Pdk | None = None,
    pdk_key: bytes = b"",
    cell_devices: Mapping[str, Sequence[str]] | None = None,
    cell_devices_key: bytes = b"",
    omit_matching_request: bool = False,
) -> _DeckRecord:
    """Compares Rust `deck::compile_simulation` against Python's
    `framework.protocol.planned` output (`PlannedSimulation`).

    Requires byte-for-byte identical `SessionRequest`, `PreparedSession`, and
    `StressedSession` on every non-MC-mismatch simulation, and Decided 4 paired
    equality on any dealt Monte Carlo mismatch simulation."""
    py_req = py_planned.request
    py_sess = py_planned.session
    py_req_bytes = py_req.SerializeToString(deterministic=True)
    expected_py_digest = hashlib.sha256(py_req_bytes).hexdigest()
    if py_sess.digest != expected_py_digest:
        raise AssertionError(
            f"{context}: Python PlannedSimulation digest {py_sess.digest!r} != "
            f"sha256(request) {expected_py_digest!r}"
        )

    req = _build_compile_simulation_request(
        condition_msg,
        plan_msg,
        read_back_name=read_back_name,
        expected_request_sha256=expected_py_digest if omit_matching_request else "",
        fixture_msg=fixture_msg,
        fixture_key=fixture_key,
        pdk_msg=pdk_msg,
        pdk_key=pdk_key,
        cell_devices=cell_devices,
        cell_devices_key=cell_devices_key,
    )

    resp = worker.call(compare_pb2.Request(compile_simulation=req)).compile_simulation
    if resp.error:
        raise AssertionError(
            f"{context}: unexpected Rust compile_simulation error: {resp.error}"
        )

    if resp.request_matched:
        if not omit_matching_request:
            raise AssertionError(
                f"{context}: Rust returned request_matched=True when full request was required"
            )
        if resp.digest != expected_py_digest:
            raise AssertionError(
                f"{context}: Rust returned request_matched=True with mismatched digest "
                f"{resp.digest!r} != {expected_py_digest!r}"
            )
        rs_req = py_req
        rs_req_bytes = py_req_bytes
    else:
        rs_req = resp.request
        rs_req_bytes = rs_req.SerializeToString(deterministic=True)
        expected_rs_digest = hashlib.sha256(rs_req_bytes).hexdigest()
        if resp.digest != expected_rs_digest:
            raise AssertionError(
                f"{context}: Rust compile_simulation digest {resp.digest!r} != "
                f"sha256(request) {expected_rs_digest!r}"
            )

    py_stressed_opt: preparation_pb2.StressedSession | None = None
    if py_planned.HasField("stressed"):
        py_st = py_planned.stressed
        if (
            py_st.digest != py_sess.digest
            or py_st.mismatch_models != py_sess.mismatch_models
            or py_st.read_back != py_sess.read_back
            or py_st.mosfets != py_sess.mosfets
            or py_st.fingers != py_sess.fingers
        ):
            raise AssertionError(
                f"{context}: Python StressedSession metadata inconsistent with session"
            )
        py_stressed_opt = preparation_pb2.StressedSession()
        py_stressed_opt.CopyFrom(py_st)

    _assert_compiled_metadata_parity(
        context,
        resp,
        expected_seed=py_sess.seed,
        expected_commands=py_sess.commands,
        expected_plot_prefixes=py_sess.plot_prefixes,
        expected_mismatch_models=py_sess.mismatch_models,
        expected_estimates=py_sess.estimates,
        expected_added=py_sess.added,
        expected_read_back=py_sess.read_back,
        expected_mosfets=py_sess.mosfets,
        expected_fingers=py_sess.fingers,
        expected_probes=py_planned.probes,
        expected_stressed=py_stressed_opt,
    )
    stressed_copy = py_stressed_opt

    # Check SessionRequest bytes, digest, shared, and seams.
    differing_mc = False
    if rs_req_bytes == py_req_bytes:
        if resp.digest != py_sess.digest:
            raise AssertionError(
                f"{context}: compile_simulation digest mismatch on identical bytes: "
                f"python={py_sess.digest!r}, rust={resp.digest!r}"
            )
        if resp.shared != py_sess.shared:
            raise AssertionError(
                f"{context}: compile_simulation shared length mismatch: "
                f"python={py_sess.shared}, rust={resp.shared}"
            )
        if list(resp.seams) != list(py_sess.seams):
            raise AssertionError(
                f"{context}: compile_simulation seams mismatch: "
                f"python={list(py_sess.seams)!r}, rust={list(resp.seams)!r}"
            )
    else:
        if not py_sess.mismatch_models or py_sess.seed == 0:
            raise AssertionError(
                f"{context}: non-MC-mismatch SessionRequest bytes differ "
                f"(python {len(py_req_bytes)} bytes digest={py_sess.digest[:12]} vs "
                f"rust {len(rs_req_bytes)} bytes digest={resp.digest[:12]})"
            )
        # Decided 4 paired comparison for dealt Monte Carlo mismatch sessions:
        # strip only compiler-emitted dealt values inside verified `setseed`
        # blocks, then compare the COMPLETE deterministically encoded
        # `SessionRequest` bytes (preserving any extra/unknown top-level fields).
        if list(rs_req.spiceinit) != list(py_req.spiceinit):
            raise AssertionError(
                f"{context}: MC-mismatch SessionRequest spiceinit mismatch: "
                f"python={list(py_req.spiceinit)!r}, rust={list(rs_req.spiceinit)!r}"
            )
        py_outs = [o.SerializeToString(deterministic=True) for o in py_req.outputs]
        rs_outs = [o.SerializeToString(deterministic=True) for o in rs_req.outputs]
        if rs_outs != py_outs:
            raise AssertionError(
                f"{context}: MC-mismatch SessionRequest outputs mismatch: "
                f"python={[o.name for o in py_req.outputs]!r}, "
                f"rust={[o.name for o in rs_req.outputs]!r}"
            )
        py_norm = _strip_dealt_mc_request(py_req, py_sess.shared, py_sess.seams)
        rs_norm = _strip_dealt_mc_request(rs_req, resp.shared, resp.seams)
        if py_norm is None or rs_norm is None:
            raise AssertionError(
                f"{context}: MC-mismatch SessionRequest differs without positive "
                f"dealt-MC eligibility (python_eligible={py_norm is not None}, "
                f"rust_eligible={rs_norm is not None})"
            )
        py_norm_bytes, py_stripped, py_nshared, py_nseams, py_scount = py_norm
        rs_norm_bytes, rs_stripped, rs_nshared, rs_nseams, rs_scount = rs_norm
        if rs_stripped != py_stripped:
            raise AssertionError(
                f"{context}: MC-mismatch stripped deck differs outside dealt values"
            )
        if rs_scount != py_scount:
            raise AssertionError(
                f"{context}: MC-mismatch stripped value count differs: "
                f"python={py_scount}, rust={rs_scount}"
            )
        if rs_nshared != py_nshared or rs_nseams != py_nseams:
            raise AssertionError(
                f"{context}: MC-mismatch normalized shared/seams mismatch: "
                f"python=({py_nshared}, {py_nseams!r}), "
                f"rust=({rs_nshared}, {rs_nseams!r})"
            )
        if rs_norm_bytes != py_norm_bytes:
            raise AssertionError(
                f"{context}: MC-mismatch normalized SessionRequest bytes differ "
                f"(python {len(py_norm_bytes)} bytes vs rust {len(rs_norm_bytes)} bytes; "
                "extra or unknown top-level protobuf fields are forbidden)"
            )
        differing_mc = True

    return _DeckRecord(
        digest=py_sess.digest,
        rust_digest=resp.digest,
        seed=py_sess.seed,
        commands=tuple(py_sess.commands),
        plot_prefixes=tuple(py_sess.plot_prefixes),
        mismatch_models=py_sess.mismatch_models,
        shared=py_sess.shared,
        seams=tuple(py_sess.seams),
        estimates=tuple(py_sess.estimates),
        added=tuple(py_sess.added),
        read_back=py_sess.read_back,
        mosfets=py_sess.mosfets,
        fingers=py_sess.fingers,
        probes=tuple(py_planned.probes),
        stressed=stressed_copy,
        differing_mc=differing_mc,
        request_bytes=len(py_req_bytes),
    )


def _record_deck_stats(record: _DeckRecord, deck_stats: _DeckStats) -> None:
    deck_stats.planned_simulations += 1
    if record.mismatch_models:
        deck_stats.mc_mismatch += 1
    if record.differing_mc:
        deck_stats.differing_mc_sims += 1
    else:
        deck_stats.byte_identical += 1


def _verify_deck_coverage(
    invocations: Mapping[str, preparation_pb2.PreparedInvocation],
    required_plans: set[tuple[str, int, int]],
    compared_decks: Mapping[tuple[str, int, int], _DeckRecord],
) -> None:
    """Ensures every planned simulation across all rounds `0..=stages` was
    compiled and compared through Rust `sim_compile::deck::compile_simulation`,
    and matches every manifest `PreparedSession` field (`digest`, `seed`,
    `commands`, `plot_prefixes`, `mismatch_models`, `shared`, `seams`,
    `estimates`, `added`, `read_back`, `mosfets`, `fingers`) and every stage's
    `StressedSession` records."""
    got_keys = set(compared_decks)
    missing = sorted(required_plans - got_keys)
    extra = sorted(got_keys - required_plans)
    if missing:
        raise AssertionError(
            f"deck coverage mismatch: missing {len(missing)} planned "
            f"simulation(s) (e.g. {missing[:5]!r})"
        )
    if extra:
        raise AssertionError(
            f"deck coverage mismatch: unexpected {len(extra)} planned "
            f"simulation(s) (e.g. {extra[:5]!r})"
        )

    by_inv: dict[str, dict[int, dict[int, _DeckRecord]]] = {}
    for (inv_id, stage, plan_idx), rec in compared_decks.items():
        by_inv.setdefault(inv_id, {}).setdefault(stage, {})[plan_idx] = rec

    if set(by_inv) != set(invocations):
        missing_calls = sorted(set(invocations) - set(by_inv))
        extra_calls = sorted(set(by_inv) - set(invocations))
        raise AssertionError(
            f"deck invocation coverage mismatch: missing={missing_calls[:5]!r}, "
            f"extra={extra_calls[:5]!r}"
        )

    # Enforce Decided 4's one-to-one Python <-> Rust digest bijection across ALL
    # compared simulations in the pool (both unchanged and differing_mc pairs),
    # preventing a shared Monte Carlo session from splitting across digests or
    # distinct sessions from colliding onto one digest.
    py_to_rs: dict[str, tuple[str, tuple[str, int, int]]] = {}
    rs_to_py: dict[str, tuple[str, tuple[str, int, int]]] = {}
    for plan_key, rec in sorted(compared_decks.items()):
        if (not rec.mismatch_models or rec.seed == 0) and rec.rust_digest != rec.digest:
            raise AssertionError(
                f"non-MC-mismatch simulation {plan_key!r} has distinct Rust digest "
                f"{rec.rust_digest!r} != Python {rec.digest!r}"
            )
        prev_rs = py_to_rs.get(rec.digest)
        if prev_rs is not None and prev_rs[0] != rec.rust_digest:
            raise AssertionError(
                f"Decided 4 digest bijection split: Python digest {rec.digest!r} "
                f"mapped to both Rust {prev_rs[0]!r} (at {prev_rs[1]!r}) and "
                f"{rec.rust_digest!r} (at {plan_key!r})"
            )
        py_to_rs[rec.digest] = (rec.rust_digest, plan_key)
        prev_py = rs_to_py.get(rec.rust_digest)
        if prev_py is not None and prev_py[0] != rec.digest:
            raise AssertionError(
                f"Decided 4 digest bijection collision: Rust digest {rec.rust_digest!r} "
                f"mapped from both Python {prev_py[0]!r} (at {prev_py[1]!r}) and "
                f"{rec.digest!r} (at {plan_key!r})"
            )
        rs_to_py[rec.rust_digest] = (rec.digest, plan_key)

    for inv_id, inv in sorted(invocations.items()):
        stage_map = by_inv[inv_id]
        expected_stages = set(range(inv.stages))
        got_stages = set(stage_map)
        if got_stages != expected_stages:
            raise AssertionError(
                f"deck stage coverage mismatch for invocation {inv_id!r}: "
                f"expected stages {sorted(expected_stages)!r}, compared "
                f"{sorted(got_stages)!r}"
            )
        stage_records: dict[int, list[_DeckRecord]] = {}
        for stage in range(inv.stages):
            indexed = stage_map[stage]
            expected_indices = list(range(len(indexed)))
            if not indexed or sorted(indexed) != expected_indices:
                raise AssertionError(
                    f"deck plan index mismatch for invocation {inv_id!r} "
                    f"stage {stage}: indices={sorted(indexed)!r}"
                )
            stage_records[stage] = [indexed[i] for i in expected_indices]

        last_records = stage_records[inv.stages - 1]
        if len(last_records) != len(inv.sessions):
            raise AssertionError(
                f"deck session count mismatch for invocation {inv_id!r}: "
                f"compared {len(last_records)}, manifest has {len(inv.sessions)}"
            )
        for idx, (rec, session) in enumerate(
            zip(last_records, inv.sessions, strict=True)
        ):
            if (
                rec.digest != session.digest
                or (not rec.differing_mc and rec.rust_digest != session.digest)
                or rec.seed != session.seed
                or list(rec.commands) != list(session.commands)
                or list(rec.plot_prefixes) != list(session.plot_prefixes)
                or rec.mismatch_models != session.mismatch_models
                or rec.shared != session.shared
                or list(rec.seams) != list(session.seams)
                or list(rec.estimates) != list(session.estimates)
                or list(rec.added) != list(session.added)
                or rec.read_back != session.read_back
                or rec.mosfets != session.mosfets
                or rec.fingers != session.fingers
            ):
                raise AssertionError(
                    f"deck PreparedSession[{idx}] mismatch against manifest for "
                    f"invocation {inv_id!r}: compared={rec!r}, manifest={session!r}"
                )

        expected_stressed: list[preparation_pb2.StressedSession] = []
        for stage in range(inv.stages):
            for rec in stage_records[stage]:
                if rec.stressed is not None:
                    expected_stressed.append(rec.stressed)
        if len(inv.stressed) != len(expected_stressed):
            raise AssertionError(
                f"deck StressedSession count mismatch for invocation {inv_id!r}: "
                f"expected {len(expected_stressed)} record(s) across {inv.stages} "
                f"stage(s), manifest has {len(inv.stressed)}"
            )
        for idx, (exp_st, man_st) in enumerate(
            zip(expected_stressed, inv.stressed, strict=True)
        ):
            if (
                exp_st.digest != man_st.digest
                or exp_st.mismatch_models != man_st.mismatch_models
                or exp_st.read_back != man_st.read_back
                or (exp_st.mosfets, exp_st.fingers) != (man_st.mosfets, man_st.fingers)
                or len(exp_st.modules) != len(man_st.modules)
            ):
                raise AssertionError(
                    f"deck StressedSession[{idx}] mismatch for invocation {inv_id!r}: "
                    f"expected={exp_st!r}, manifest={man_st!r}"
                )
            for mod_idx, (exp_mod, man_mod) in enumerate(
                zip(exp_st.modules, man_st.modules, strict=True)
            ):
                if (
                    exp_mod.module != man_mod.module
                    or exp_mod.instances != man_mod.instances
                    or exp_mod.scaled != man_mod.scaled
                    or [_float_bits(x) for x in exp_mod.scales]
                    != [_float_bits(x) for x in man_mod.scales]
                ):
                    raise AssertionError(
                        f"deck StressedSession[{idx}] module[{mod_idx}] mismatch for "
                        f"invocation {inv_id!r}: expected={exp_mod!r}, manifest={man_mod!r}"
                    )


def _planned_session_key(
    fixture_name: str,
    condition: Condition,
    plan: compile_pb2.Simulation,
) -> bytes:
    """Content key identifying an identical `protocol_lib.planned` compilation:
    Monte Carlo samples in the same `monte_carlo_session` chunk share
    `sim._seeds`, deck, `SessionRequest.digest`, `StressedSession`, and exact
    `netlister.circuit` inputs."""
    sim = condition._simulator
    h = hashlib.sha256()
    h.update(fixture_name.encode())
    h.update(b"\0")
    h.update(sim.corner.encode())
    h.update(b"\0")
    h.update(sim.passive_corner.encode())
    h.update(b"\0")
    h.update(_float_bits(sim.temperature_c))
    for name, value in sim.params:
        h.update(name.encode())
        h.update(b"=")
        h.update(value.encode())
        h.update(b";")
    h.update(b"\0")
    for seed in sim._seeds:
        h.update(struct.pack("!I", seed))
    h.update(b"\x01" if sim.mismatch_models else b"\x00")
    if sim.gradient is not None:
        h.update(b"G")
        h.update(_gradient_to_proto(sim.gradient).SerializeToString(deterministic=True))
    else:
        h.update(b"N")
    for est in sim.estimated:
        proto = _estimated_to_proto(est)
        h.update(proto.SerializeToString(deterministic=True))
        if proto.HasField("scale"):
            h.update(b"S")
            h.update(_float_bits(proto.scale))
        else:
            h.update(b"D")
        h.update(b";")
    h.update(b"\0")
    h.update(plan.SerializeToString(deterministic=True))
    return h.digest()


def _record_planned_stats(
    record: _PlannedCircuitRecord, circuit_stats: _CircuitStats
) -> None:
    circuit_stats.planned_simulations += 1
    if record.mismatch_models:
        circuit_stats.mc_calls += 1
    if record.has_gradient:
        circuit_stats.gradient_calls += 1
    if record.with_devices:
        circuit_stats.noise_calls += 1
    if record.is_driven:
        circuit_stats.driven_calls += 1
    if record.is_shared:
        circuit_stats.shared_calls += 1


def _rust_deck_key(
    pdk_digest: bytes,
    fixture_key: bytes,
    condition_proto: compile_pb2.Condition,
    plan: compile_pb2.Simulation,
) -> bytes:
    """Content key over the exact Rust `compile_simulation` inputs (including
    `condition.sample` and every field of `condition_proto`)."""
    h = hashlib.sha256()
    h.update(pdk_digest)
    h.update(b"\0")
    h.update(fixture_key)
    h.update(b"\0")
    h.update(condition_proto.SerializeToString(deterministic=True))
    h.update(b"\0")
    h.update(plan.SerializeToString(deterministic=True))
    return h.digest()


def _compare_planned_circuit(
    worker: _Worker,
    context: str,
    fixture_name: str,
    built: protocol_lib.BuiltFixture,
    condition: Condition,
    condition_proto: compile_pb2.Condition,
    plan: compile_pb2.Simulation,
    *,
    fixture_key: bytes,
    read_back_source: readback_lib.Source,
    cell_devices: Mapping[str, tuple[str, ...]],
    loaded_cell_devices_digest: bytes,
    pdk_proto: pdk_pb2.Pdk | None,
    pdk_digest: bytes,
    seen_circuits: dict[bytes, _CircuitOutcome],
    seen_planned: dict[bytes, _PlannedCircuitRecord],
    seen_rust_decks: dict[bytes, _DeckRecord],
    circuit_stats: _CircuitStats,
    deck_stats: _DeckStats,
) -> _PlannedCircuitRecord:
    """Runs Python's own `protocol_lib.planned` on one planned simulation,
    captures the exact arguments of its `netlister.circuit` call (driven
    fixture, source-zeroed `_structure` package where `shares` applies, and
    `devices`/`cell_devices` set only for noise analyses), feeds those exact
    inputs to Rust `netlister::circuit`, and compares the full
    `PlannedSimulation` against Rust `deck::compile_simulation`.

    Deduplicates identical `netlister.circuit` inputs across codes (such as
    source-zeroed Op sweeps that share one `_structure` package) and skips
    redundant Python `protocol_lib.planned` recomputation across samples of the
    same Monte Carlo session chunk, while still invoking Rust
    `deck::compile_simulation` on every distinct `(pdk, fixture,
    condition_proto, plan)` tuple."""
    plan_key = _planned_session_key(fixture_name, condition, plan)
    rust_deck_key = _rust_deck_key(pdk_digest, fixture_key, condition_proto, plan)
    cached_plan = seen_planned.get(plan_key)
    if cached_plan is not None:
        if cached_plan.deck_record is None:
            raise AssertionError(f"{context}: cached plan missing deck_record")
        cached_rust_deck = seen_rust_decks.get(rust_deck_key)
        if cached_rust_deck is not None:
            _record_planned_stats(cached_plan, circuit_stats)
            _record_deck_stats(cached_rust_deck, deck_stats)
            return replace(cached_plan, deck_record=cached_rust_deck)
        if not cached_plan.deck_record.differing_mc:
            verified_deck = _compare_compiled_simulation_against_cached(
                worker,
                f"{context}/deck",
                condition_proto,
                plan,
                cached_plan.deck_record,
                expected_seed=condition.sample,
                read_back_name=read_back_source.name,
                fixture_key=fixture_key,
                pdk_key=pdk_digest,
                cell_devices_key=loaded_cell_devices_digest,
            )
            if verified_deck is not None:
                seen_rust_decks[rust_deck_key] = verified_deck
                deck_stats.unique_calls += 1
                deck_stats.total_request_bytes += verified_deck.request_bytes
                _record_planned_stats(cached_plan, circuit_stats)
                _record_deck_stats(verified_deck, deck_stats)
                return replace(cached_plan, deck_record=verified_deck)

    orig_circuit = netlister.circuit
    verified_calls: list[tuple[_CircuitOutcome, bool, bool]] = []

    def _capturing_circuit(
        package: circuit_pb2.Package,
        pdk: pdk_pb2.Pdk | None,
        gradient: gradient_lib.Gradient | None = None,
        places: Mapping[str, Sequence[gradient_lib.Place]] | None = None,
        dealer: mismatch_lib.Dealer | None = None,
        units: Mapping[str, Sequence[mismatch_lib.Unit]] | None = None,
        estimated: Sequence[mismatch_lib.Estimated] = (),
        stress_scales: Mapping[str, float] | None = None,
        stressed: list[spice_writer.Stressed] | None = None,
        counted: list[spice_writer.Mosfets] | None = None,
        devices: list[str] | None = None,
        cell_devices_arg: Mapping[str, Sequence[str]] | None = None,
    ) -> str:
        with_dealer = dealer is not None
        with_devices = devices is not None
        grad_proto = _gradient_to_proto(gradient) if gradient is not None else None
        grad_bytes = (
            grad_proto.SerializeToString(deterministic=True)
            if grad_proto is not None
            else b""
        )
        est_protos = tuple(_estimated_to_proto(e) for e in estimated)
        if pdk is None:
            cap_pdk_digest = b""
        elif pdk is pdk_proto:
            cap_pdk_digest = pdk_digest
        else:
            cap_pdk_digest = hashlib.sha256(
                pdk.SerializeToString(deterministic=True)
            ).digest()
        if cell_devices_arg is None:
            cd_digest = b"N"
        elif cell_devices_arg is cell_devices:
            cd_digest = b"S" + loaded_cell_devices_digest
        else:
            cd_digest = b"S" + _cell_devices_digest(cell_devices_arg)

        c_digest = _circuit_digest(
            cap_pdk_digest,
            package,
            grad_bytes=grad_bytes,
            places=places,
            with_dealer=with_dealer,
            units=units,
            estimated_protos=est_protos,
            stress_scales=stress_scales,
            with_devices=with_devices,
            cell_devices_digest=cd_digest,
        )
        outcome = seen_circuits.get(c_digest)
        if outcome is None:
            text = orig_circuit(
                package,
                pdk,
                gradient=gradient,
                places=places,
                dealer=dealer,
                units=units,
                estimated=estimated,
                stress_scales=stress_scales,
                stressed=stressed,
                counted=counted,
                devices=devices,
                cell_devices=cell_devices_arg,
            )
            py_draws = (
                tuple((d.parameter, d.units) for d in dealer.draws)
                if dealer is not None
                else ()
            )
            py_est = sorted(dealer.estimates) if dealer is not None else []
            py_add = sorted(dealer.added) if dealer is not None else []
            outcome = _verify_circuit_against_rust(
                worker,
                context,
                package,
                pdk,
                gradient_proto=grad_proto,
                places=places,
                with_dealer=with_dealer,
                units=units,
                estimated_protos=est_protos,
                stress_scales=stress_scales,
                with_devices=with_devices,
                cell_devices=cell_devices_arg,
                py_text=text,
                py_draws=py_draws,
                py_est=py_est,
                py_add=py_add,
                py_stressed=stressed if stressed is not None else (),
                py_counted=counted if counted is not None else (),
                py_devices=devices,
            )
            seen_circuits[c_digest] = outcome
            circuit_stats.unique_calls += 1
            circuit_stats.total_bytes += outcome.byte_len
            circuit_stats.total_devices += outcome.device_count
            verified_calls.append((outcome, gradient is not None, with_devices))
            return text

        if dealer is not None:
            dealer.draws.extend(
                mismatch_lib.Draw(param, unit_ids) for param, unit_ids in outcome.draws
            )
            dealer.estimates.update(outcome.dealer_estimates)
            dealer.added.update(outcome.dealer_added)
        if stressed is not None:
            stressed.extend(outcome.stressed)
        if counted is not None:
            counted.append(outcome.mosfets)
        if devices is not None and outcome.devices is not None:
            devices.extend(outcome.devices)
        verified_calls.append((outcome, gradient is not None, with_devices))
        return outcome.text

    with mock.patch.object(netlister, "circuit", _capturing_circuit):
        planned_sim = protocol_lib.planned(
            built,
            condition,
            protocol_lib.simulation_of(plan),
            read_back=read_back_source,
            cell_devices=cell_devices,
        )

    if len(verified_calls) != 1:
        raise AssertionError(
            f"{context}: expected protocol.planned to invoke netlister.circuit "
            f"once, observed {len(verified_calls)} call(s)"
        )
    outcome, has_gradient, with_devices = verified_calls[0]

    # Cross-check `planned_sim.stressed` against the verified `netlister.circuit`
    # stressed records so `_PlannedCircuitRecord.stressed` is grounded in the
    # Rust-verified output.
    expected_stressed_sorted = sorted(outcome.stressed, key=lambda s: s.module)
    if expected_stressed_sorted:
        if not planned_sim.HasField("stressed"):
            raise AssertionError(
                f"{context}: verified circuit emitted {len(expected_stressed_sorted)} "
                "stressed module(s), but protocol.planned produced no StressedSession"
            )
        stressed_session = preparation_pb2.StressedSession()
        stressed_session.CopyFrom(planned_sim.stressed)
        if len(stressed_session.modules) != len(expected_stressed_sorted):
            raise AssertionError(
                f"{context}: StressedSession module count mismatch: "
                f"verified={len(expected_stressed_sorted)}, "
                f"planned={len(stressed_session.modules)}"
            )
        for got_st, plan_st in zip(
            expected_stressed_sorted, stressed_session.modules, strict=True
        ):
            if (
                got_st.module != plan_st.module
                or got_st.instances != plan_st.instances
                or got_st.scaled != plan_st.scaled
                or sorted(_float_bits(x) for x in got_st.scales)
                != sorted(_float_bits(x) for x in plan_st.scales)
            ):
                raise AssertionError(
                    f"{context}: StressedSession module mismatch against verified "
                    f"circuit output: verified={got_st!r}, planned={plan_st!r}"
                )
    else:
        if planned_sim.HasField("stressed"):
            raise AssertionError(
                f"{context}: verified circuit emitted no stressed modules, but "
                "protocol.planned produced a StressedSession"
            )
        stressed_session = None

    deck_record = _compare_compiled_simulation(
        worker,
        f"{context}/deck",
        condition_proto,
        plan,
        planned_sim,
        read_back_name=read_back_source.name,
        fixture_key=fixture_key,
        pdk_key=pdk_digest,
        cell_devices_key=loaded_cell_devices_digest,
        omit_matching_request=True,
    )
    seen_rust_decks[rust_deck_key] = deck_record
    deck_stats.unique_calls += 1
    deck_stats.total_request_bytes += deck_record.request_bytes
    _record_deck_stats(deck_record, deck_stats)

    record = _PlannedCircuitRecord(
        digest=planned_sim.session.digest,
        mismatch_models=planned_sim.session.mismatch_models,
        read_back=planned_sim.session.read_back,
        mosfets=outcome.mosfets,
        dealer_estimates=outcome.dealer_estimates,
        dealer_added=outcome.dealer_added,
        stressed=stressed_session,
        deck_record=deck_record,
        has_gradient=has_gradient,
        with_devices=with_devices,
        is_driven=bool(plan.drives),
        is_shared=planned_sim.session.shared > 0,
    )
    seen_planned[plan_key] = record
    _record_planned_stats(record, circuit_stats)
    return record


def _verify_circuit_coverage(
    invocations: Mapping[str, preparation_pb2.PreparedInvocation],
    required_plans: set[tuple[str, int, int]],
    compared_plans: Mapping[tuple[str, int, int], _PlannedCircuitRecord],
    required_probes: set[tuple[str, str, int]],
    compared_probes: set[tuple[str, str, int]],
) -> None:
    """Ensures every planned simulation across all rounds `0..=stages` was
    compared through Rust `netlister::circuit`, agrees 1:1 with the manifest's
    last-stage `PreparedSession`s (by exact digest, `mismatch_models`,
    `read_back`, `mosfets`, `fingers`, `estimates`, `added`) and every stage's
    `StressedSession` records (by exact count, order, identity, and module
    scale bits), and every required probe gradient circuit was compared."""
    got_plan_keys = set(compared_plans)
    missing_plans = sorted(required_plans - got_plan_keys)
    extra_plans = sorted(got_plan_keys - required_plans)
    if missing_plans:
        raise AssertionError(
            f"circuit coverage mismatch: missing {len(missing_plans)} planned "
            f"simulation(s) (e.g. {missing_plans[:5]!r})"
        )
    if extra_plans:
        raise AssertionError(
            f"circuit coverage mismatch: unexpected {len(extra_plans)} planned "
            f"simulation(s) absent from plans (e.g. {extra_plans[:5]!r})"
        )

    by_inv: dict[str, dict[int, dict[int, _PlannedCircuitRecord]]] = {}
    for (inv_id, stage, plan_idx), rec in compared_plans.items():
        by_inv.setdefault(inv_id, {}).setdefault(stage, {})[plan_idx] = rec

    expected_ids = set(invocations)
    got_ids = set(by_inv)
    missing_calls = sorted(expected_ids - got_ids)
    extra_calls = sorted(got_ids - expected_ids)
    if missing_calls:
        raise AssertionError(
            f"circuit coverage mismatch: missing {len(missing_calls)} manifest "
            f"invocation(s) (e.g. {missing_calls[:5]!r})"
        )
    if extra_calls:
        raise AssertionError(
            f"circuit coverage mismatch: unexpected {len(extra_calls)} invocation(s) "
            f"absent from manifest (e.g. {extra_calls[:5]!r})"
        )

    for inv_id, inv in sorted(invocations.items()):
        stage_map = by_inv[inv_id]
        expected_stages = set(range(inv.stages))
        got_stages = set(stage_map)
        if got_stages != expected_stages:
            raise AssertionError(
                f"circuit stage coverage mismatch for invocation {inv_id!r}: "
                f"expected stages {sorted(expected_stages)!r}, compared "
                f"{sorted(got_stages)!r}"
            )
        stage_records: dict[int, list[_PlannedCircuitRecord]] = {}
        for stage in range(inv.stages):
            indexed = stage_map[stage]
            expected_indices = list(range(len(indexed)))
            if not indexed or sorted(indexed) != expected_indices:
                raise AssertionError(
                    f"circuit plan index mismatch for invocation {inv_id!r} "
                    f"stage {stage}: indices={sorted(indexed)!r}"
                )
            stage_records[stage] = [indexed[i] for i in expected_indices]

        last_records = stage_records[inv.stages - 1]
        if len(last_records) != len(inv.sessions):
            raise AssertionError(
                f"circuit session count mismatch for invocation {inv_id!r}: "
                f"compared {len(last_records)} planned simulation(s) in stage "
                f"{inv.stages - 1}, manifest has {len(inv.sessions)} session(s)"
            )
        for idx, (rec, session) in enumerate(
            zip(last_records, inv.sessions, strict=True)
        ):
            if (
                rec.digest != session.digest
                or rec.mismatch_models != session.mismatch_models
                or rec.read_back != session.read_back
            ):
                raise AssertionError(
                    f"circuit PreparedSession[{idx}] identity mismatch for "
                    f"invocation {inv_id!r}: compared=(digest={rec.digest!r}, "
                    f"mismatch_models={rec.mismatch_models}, "
                    f"read_back={rec.read_back!r}), "
                    f"manifest=(digest={session.digest!r}, "
                    f"mismatch_models={session.mismatch_models}, "
                    f"read_back={session.read_back!r})"
                )
            if (rec.mosfets.instances, rec.mosfets.fingers) != (
                session.mosfets,
                session.fingers,
            ):
                raise AssertionError(
                    f"circuit Mosfets mismatch against manifest for invocation "
                    f"{inv_id!r} session[{idx}]: compared=({rec.mosfets.instances}, "
                    f"{rec.mosfets.fingers}), manifest=({session.mosfets}, "
                    f"{session.fingers})"
                )
            # Every session, nominal ones too, whose compared lists are empty:
            # a nominal session the manifest records with estimates or added
            # cells is a mismatch as much as a Monte Carlo one.
            if list(rec.dealer_estimates) != list(session.estimates):
                raise AssertionError(
                    f"circuit Dealer.estimates mismatch against manifest for "
                    f"invocation {inv_id!r} session[{idx}]: "
                    f"compared={list(rec.dealer_estimates)!r}, "
                    f"manifest={list(session.estimates)!r}"
                )
            if list(rec.dealer_added) != list(session.added):
                raise AssertionError(
                    f"circuit Dealer.added mismatch against manifest for "
                    f"invocation {inv_id!r} session[{idx}]: "
                    f"compared={list(rec.dealer_added)!r}, "
                    f"manifest={list(session.added)!r}"
                )

        # Require exact `StressedSession` sequence across all stages `0..inv.stages`,
        # matching count, order, session identity (`digest`, `mismatch_models`,
        # `read_back`), counts, and per-module IEEE-754 scale bits.
        expected_stressed: list[preparation_pb2.StressedSession] = []
        for stage in range(inv.stages):
            for rec in stage_records[stage]:
                if rec.stressed is not None:
                    expected_stressed.append(rec.stressed)
        if len(inv.stressed) != len(expected_stressed):
            raise AssertionError(
                f"circuit StressedSession count mismatch for invocation {inv_id!r}: "
                f"expected {len(expected_stressed)} record(s) across {inv.stages} "
                f"stage(s), manifest has {len(inv.stressed)}"
            )
        for idx, (exp_st, man_st) in enumerate(
            zip(expected_stressed, inv.stressed, strict=True)
        ):
            if (
                exp_st.digest != man_st.digest
                or exp_st.mismatch_models != man_st.mismatch_models
                or exp_st.read_back != man_st.read_back
            ):
                raise AssertionError(
                    f"circuit StressedSession[{idx}] identity mismatch for "
                    f"invocation {inv_id!r}: expected=(digest={exp_st.digest!r}, "
                    f"mismatch_models={exp_st.mismatch_models}, "
                    f"read_back={exp_st.read_back!r}), "
                    f"manifest=(digest={man_st.digest!r}, "
                    f"mismatch_models={man_st.mismatch_models}, "
                    f"read_back={man_st.read_back!r})"
                )
            if (exp_st.mosfets, exp_st.fingers) != (
                man_st.mosfets,
                man_st.fingers,
            ):
                raise AssertionError(
                    f"circuit StressedSession[{idx}] Mosfets mismatch for "
                    f"invocation {inv_id!r}: expected=({exp_st.mosfets}, "
                    f"{exp_st.fingers}), manifest=({man_st.mosfets}, "
                    f"{man_st.fingers})"
                )
            if len(exp_st.modules) != len(man_st.modules):
                raise AssertionError(
                    f"circuit StressedSession[{idx}] module count mismatch for "
                    f"invocation {inv_id!r}: expected={len(exp_st.modules)}, "
                    f"manifest={len(man_st.modules)}"
                )
            for got_st, man_mod in zip(exp_st.modules, man_st.modules, strict=True):
                if (
                    got_st.module != man_mod.module
                    or got_st.instances != man_mod.instances
                    or got_st.scaled != man_mod.scaled
                    or [_float_bits(x) for x in got_st.scales]
                    != [_float_bits(x) for x in man_mod.scales]
                ):
                    raise AssertionError(
                        f"circuit StressedSession[{idx}] module mismatch for "
                        f"invocation {inv_id!r}: expected=({got_st.module!r}, "
                        f"{got_st.instances}, {got_st.scaled}, "
                        f"{list(got_st.scales)!r}), manifest=({man_mod.module!r}, "
                        f"{man_mod.instances}, {man_mod.scaled}, "
                        f"{list(man_mod.scales)!r})"
                    )

    missing_probes = sorted(required_probes - compared_probes)
    if missing_probes:
        raise AssertionError(
            f"circuit probe coverage mismatch: missing probe(s) {missing_probes[:5]!r}"
        )


def _py_block_places_optional(
    bench: simulator.Block,
) -> dict[str, tuple[gradient_lib.Place, ...]]:
    """Python's `places` walk (`simulator._places` without its empty-places
    gradient error), preserving DFS insertion order."""
    found: dict[str, tuple[gradient_lib.Place, ...]] = {}

    def walk(block: simulator.Block) -> None:
        if block.places is not None:
            own = block.places()
            found.setdefault(block.name, own)
            return
        for inner in block.blocks.values():
            walk(inner)

    walk(bench)
    if found:
        # Cross-check against `simulator._places` directly whenever non-empty.
        assert found == simulator._places(bench)
    return found


def _py_block_schematics(bench: simulator.Block) -> dict[str, circuit_pb2.Package]:
    """Python's `schematic` walk (`simulator._inner_nets`'s `extracted`)."""
    found: dict[str, circuit_pb2.Package] = {}

    def walk(block: simulator.Block) -> None:
        if block.schematic is not None:
            found[block.name] = block.schematic.package
            return
        for inner in block.blocks.values():
            walk(inner)

    walk(bench)
    return found


def _check_estimates_parity(
    context: str,
    label: str,
    py_estimates: Sequence[mismatch_lib.Estimated],
    rs_estimates: Sequence[compile_pb2.Estimate],
) -> None:
    if len(rs_estimates) != len(py_estimates):
        raise AssertionError(
            f"{context}: {label} count mismatch: "
            f"python={len(py_estimates)}, rust={len(rs_estimates)}"
        )
    for idx, (py_est, rs_est) in enumerate(
        zip(py_estimates, rs_estimates, strict=True)
    ):
        if (
            rs_est.name != py_est.name
            or rs_est.cell != py_est.cell
            or rs_est.parameter != py_est.parameter
            or rs_est.parallel != py_est.parallel
        ):
            raise AssertionError(
                f"{context}: {label}[{idx}] metadata mismatch: "
                f"python={py_est!r}, rust={rs_est!r}"
            )
        py_has = py_est.scale is not None
        rs_has = rs_est.HasField("scale")
        if py_has != rs_has:
            raise AssertionError(
                f"{context}: {label}[{idx}] scale presence mismatch: "
                f"python={py_est.scale!r}, rust HasField={rs_has}"
            )
        if py_est.scale is not None and _float_bits(py_est.scale) != _float_bits(
            rs_est.scale
        ):
            raise AssertionError(
                f"{context}: {label}[{idx}] scale bits mismatch: "
                f"python={py_est.scale!r}, rust={rs_est.scale!r}"
            )


def _check_extracted_fixture_parity(
    context: str,
    py_bench: simulator.Block,
    rs_testbench: circuit_pb2.Package,
    rs_places: Sequence[compare_pb2.ModulePlaces],
    rs_units: Sequence[compare_pb2.ModuleUnits],
    rs_stress_scales: Sequence[compare_pb2.ModuleStressScale],
    rs_schematics: Sequence[compare_pb2.ModuleSchematic],
) -> None:
    py_pkg_bytes = py_bench.package.SerializeToString(deterministic=True)
    rs_pkg_bytes = rs_testbench.SerializeToString(deterministic=True)
    if rs_pkg_bytes != py_pkg_bytes:
        raise AssertionError(
            f"{context}: testbench Package bytes differ "
            f"(python top={py_bench.package.top!r} {len(py_pkg_bytes)} bytes vs "
            f"rust top={rs_testbench.top!r} {len(rs_pkg_bytes)} bytes)"
        )

    # 1. `places` walk: exact DFS module insertion order + exact Place values & nm bits.
    py_places = _py_block_places_optional(py_bench)
    py_place_order = list(py_places.keys())
    rs_place_order = [entry.module for entry in rs_places]
    if rs_place_order != py_place_order:
        raise AssertionError(
            f"{context}: places module order mismatch: "
            f"python={py_place_order!r}, rust={rs_place_order!r}"
        )
    for mod_name, rs_entry in zip(py_place_order, rs_places, strict=True):
        py_list = py_places[mod_name]
        if len(rs_entry.places) != len(py_list):
            raise AssertionError(
                f"{context}: places[{mod_name!r}] count mismatch: "
                f"python={len(py_list)}, rust={len(rs_entry.places)}"
            )
        for idx, (py_p, rs_p) in enumerate(zip(py_list, rs_entry.places, strict=True)):
            if (
                rs_p.device != py_p.device
                or rs_p.polarity != py_p.polarity
                or rs_p.instance != py_p.instance
                or rs_p.x.unit != "nm"
                or rs_p.y.unit != "nm"
                or _float_bits(rs_p.x.value) != _float_bits(py_p.x)
                or _float_bits(rs_p.y.value) != _float_bits(py_p.y)
            ):
                raise AssertionError(
                    f"{context}: places[{mod_name!r}][{idx}] mismatch: "
                    f"python={py_p!r}, rust={rs_p!r}"
                )

    # 2. `units` walk: exact module set & Unit tuples.
    py_units = simulator._units(py_bench)
    rs_units_map = {
        entry.module: tuple(
            mismatch_lib.Unit(
                instance=u.instance, device=u.device, index=u.index, cell=u.cell
            )
            for u in entry.units
        )
        for entry in rs_units
    }
    if len(rs_units_map) != len(rs_units):
        raise AssertionError(f"{context}: duplicate module in Rust units")
    if rs_units_map != py_units:
        raise AssertionError(
            f"{context}: units mismatch: python keys={sorted(py_units)!r}, "
            f"rust keys={sorted(rs_units_map)!r}"
        )

    # 3. `stress_scale` walk: exact module set & IEEE-754 bits.
    py_scales = simulator._stress_scales(py_bench)
    rs_scales_map = {entry.module: entry.scale for entry in rs_stress_scales}
    if len(rs_scales_map) != len(rs_stress_scales):
        raise AssertionError(f"{context}: duplicate module in Rust stress_scales")
    if set(rs_scales_map) != set(py_scales):
        raise AssertionError(
            f"{context}: stress_scales keys mismatch: "
            f"python={sorted(py_scales)!r}, rust={sorted(rs_scales_map)!r}"
        )
    for mod_name, py_scale in sorted(py_scales.items()):
        if _float_bits(rs_scales_map[mod_name]) != _float_bits(py_scale):
            raise AssertionError(
                f"{context}: stress_scales[{mod_name!r}] bits mismatch: "
                f"python={py_scale!r}, rust={rs_scales_map[mod_name]!r}"
            )

    # 4. `schematic` walk: exact module set & deterministic Package bytes.
    py_schems = _py_block_schematics(py_bench)
    rs_schems_map = {
        entry.module: entry.package.SerializeToString(deterministic=True)
        for entry in rs_schematics
    }
    if len(rs_schems_map) != len(rs_schematics):
        raise AssertionError(f"{context}: duplicate module in Rust schematics")
    if set(rs_schems_map) != set(py_schems):
        raise AssertionError(
            f"{context}: schematics keys mismatch: "
            f"python={sorted(py_schems)!r}, rust={sorted(rs_schems_map)!r}"
        )
    for mod_name, py_pkg in sorted(py_schems.items()):
        if rs_schems_map[mod_name] != py_pkg.SerializeToString(deterministic=True):
            raise AssertionError(
                f"{context}: schematics[{mod_name!r}] Package bytes differ"
            )


def _compare_adapt_condition(
    worker: _Worker,
    context: str,
    cond_msg: compile_pb2.Condition,
    pdk_proto: pdk_pb2.Pdk | None,
    py_condition: Condition,
) -> None:
    """Compares Rust `adapt::condition_of` + `Condition::simulator_config`
    against Python `protocol.condition_of` + `Condition._simulator`."""
    req = compare_pb2.AdaptConditionRequest(condition=cond_msg)
    if pdk_proto is not None:
        req.pdk.CopyFrom(pdk_proto)
    resp = worker.call(
        compare_pb2.Request(adapt=compare_pb2.AdaptRequest(condition=req))
    ).adapt.condition
    if resp.error:
        raise AssertionError(
            f"{context}: unexpected Rust adapt condition error: {resp.error}"
        )

    if (
        resp.corner != py_condition.corner
        or resp.passive_corner != py_condition.passive_corner
        or _float_bits(resp.temperature_c) != _float_bits(py_condition.temperature_c)
        or _float_bits(resp.supply_scale) != _float_bits(py_condition.supply_scale)
        or resp.supply_class != py_condition.supply_class
        or resp.sample != py_condition.sample
        or resp.mismatch != py_condition.mismatch
        or resp.process != py_condition.process
    ):
        raise AssertionError(
            f"{context}: adapt condition scalar mismatch: "
            f"python=({py_condition.corner!r}, {py_condition.passive_corner!r}, "
            f"{py_condition.temperature_c!r}, {py_condition.supply_scale!r}, "
            f"{py_condition.supply_class!r}, {py_condition.sample}, "
            f"{py_condition.mismatch}, {py_condition.process}), "
            f"rust=({resp.corner!r}, {resp.passive_corner!r}, "
            f"{resp.temperature_c!r}, {resp.supply_scale!r}, "
            f"{resp.supply_class!r}, {resp.sample}, {resp.mismatch}, {resp.process})"
        )

    if len(resp.values) != len(py_condition.values):
        raise AssertionError(
            f"{context}: adapt condition swept count mismatch: "
            f"python={len(py_condition.values)}, rust={len(resp.values)}"
        )
    for idx, ((py_name, py_val, py_unit), rs_v) in enumerate(
        zip(py_condition.values, resp.values, strict=True)
    ):
        if (
            rs_v.name != py_name
            or _float_bits(rs_v.value) != _float_bits(py_val)
            or rs_v.unit != py_unit
        ):
            raise AssertionError(
                f"{context}: adapt condition swept[{idx}] mismatch: "
                f"python=({py_name!r}, {py_val!r}, {py_unit!r}), "
                f"rust=({rs_v.name!r}, {rs_v.value!r}, {rs_v.unit!r})"
            )

    py_grad = py_condition.gradient
    if (py_grad is not None) != resp.HasField("gradient"):
        raise AssertionError(
            f"{context}: adapt condition gradient presence mismatch: "
            f"python={py_grad!r}, rust HasField={resp.HasField('gradient')}"
        )
    if py_grad is not None:
        rs_g = resp.gradient
        if (
            rs_g.parameter != py_grad.parameter
            or rs_g.polarity != py_grad.polarity
            or _float_bits(rs_g.dx) != _float_bits(py_grad.dx)
            or _float_bits(rs_g.dy) != _float_bits(py_grad.dy)
            or _float_bits(rs_g.size) != _float_bits(py_grad.size)
        ):
            raise AssertionError(
                f"{context}: adapt condition gradient mismatch: "
                f"python={py_grad!r}, rust={rs_g!r}"
            )

    _check_estimates_parity(
        context, "adapt condition estimated", py_condition.estimated, resp.estimated
    )

    if pdk_proto is not None:
        if not resp.has_simulator:
            raise AssertionError(
                f"{context}: Rust adapt condition missing simulator_config"
            )
        py_sim = py_condition._simulator
        if (
            resp.sim_corner != py_sim.corner
            or resp.sim_passive_corner != py_sim.passive_corner
            or _float_bits(resp.sim_temperature_c) != _float_bits(py_sim.temperature_c)
        ):
            raise AssertionError(
                f"{context}: adapt simulator corner/temp mismatch: "
                f"python=({py_sim.corner!r}, {py_sim.passive_corner!r}, "
                f"{py_sim.temperature_c!r}), "
                f"rust=({resp.sim_corner!r}, {resp.sim_passive_corner!r}, "
                f"{resp.sim_temperature_c!r})"
            )
        if (py_sim.gradient is not None) != resp.HasField("sim_gradient"):
            raise AssertionError(
                f"{context}: adapt simulator gradient presence mismatch: "
                f"python={py_sim.gradient!r}, rust HasField={resp.HasField('sim_gradient')}"
            )
        if py_sim.gradient is not None:
            rs_sg = resp.sim_gradient
            if (
                rs_sg.parameter != py_sim.gradient.parameter
                or rs_sg.polarity != py_sim.gradient.polarity
                or _float_bits(rs_sg.dx) != _float_bits(py_sim.gradient.dx)
                or _float_bits(rs_sg.dy) != _float_bits(py_sim.gradient.dy)
                or _float_bits(rs_sg.size) != _float_bits(py_sim.gradient.size)
            ):
                raise AssertionError(
                    f"{context}: adapt simulator gradient mismatch: "
                    f"python={py_sim.gradient!r}, rust={rs_sg!r}"
                )
        rs_params = tuple((p.name, p.value) for p in resp.sim_params)
        if rs_params != py_sim.params:
            raise AssertionError(
                f"{context}: adapt simulator params mismatch: "
                f"python={py_sim.params!r}, rust={rs_params!r}"
            )
        if (
            resp.sim_seed != py_sim.seed
            or tuple(resp.sim_session_seeds) != py_sim.session_seeds
            or tuple(resp.sim_seeds) != py_sim._seeds
            or resp.sim_mismatch != py_sim.mismatch
            or resp.sim_mismatch_models != py_sim.mismatch_models
            or (resp.mc_session_index, resp.mc_session_position)
            != py_condition.monte_carlo_session
        ):
            raise AssertionError(
                f"{context}: adapt simulator config mismatch: "
                f"python=(seed={py_sim.seed}, session_seeds={py_sim.session_seeds!r}, "
                f"seeds={py_sim._seeds!r}, mismatch={py_sim.mismatch}, "
                f"mismatch_models={py_sim.mismatch_models}, "
                f"mc_session={py_condition.monte_carlo_session!r}), "
                f"rust=(seed={resp.sim_seed}, "
                f"session_seeds={tuple(resp.sim_session_seeds)!r}, "
                f"seeds={tuple(resp.sim_seeds)!r}, mismatch={resp.sim_mismatch}, "
                f"mismatch_models={resp.sim_mismatch_models}, "
                f"mc_session={(resp.mc_session_index, resp.mc_session_position)!r})"
            )
        _check_estimates_parity(
            context, "adapt simulator estimated", py_sim.estimated, resp.sim_estimated
        )


def _compare_adapt_fixture(
    worker: _Worker,
    context: str,
    fixture_msg: compile_pb2.Fixture,
    py_built: protocol_lib.BuiltFixture,
) -> None:
    """Compares Rust `adapt::extract_fixture` (eager validation + four
    independent per-field pruning walks) against Python `protocol.fixture_of`."""
    resp = worker.call(
        compare_pb2.Request(
            adapt=compare_pb2.AdaptRequest(
                fixture=compare_pb2.AdaptFixtureRequest(fixture=fixture_msg)
            )
        )
    ).adapt.fixture
    if resp.error:
        raise AssertionError(
            f"{context}: unexpected Rust adapt fixture error: {resp.error}"
        )
    _check_extracted_fixture_parity(
        context,
        py_built.testbench,
        resp.testbench,
        resp.places,
        resp.units,
        resp.stress_scales,
        resp.schematics,
    )


def _compare_adapt_simulation(
    worker: _Worker,
    context: str,
    plan_msg: compile_pb2.Simulation,
    py_sim: mt_lib.Simulation,
) -> None:
    """Compares Rust `adapt::simulation_of` against Python `protocol.simulation_of`."""
    resp = worker.call(
        compare_pb2.Request(
            adapt=compare_pb2.AdaptRequest(
                simulation=compare_pb2.AdaptSimulationRequest(simulation=plan_msg)
            )
        )
    ).adapt.simulation
    if resp.error:
        raise AssertionError(
            f"{context}: unexpected Rust adapt simulation error: {resp.error}"
        )
    if len(resp.analyses) != len(py_sim.analyses):
        raise AssertionError(
            f"{context}: adapt simulation analyses count mismatch: "
            f"python={len(py_sim.analyses)}, rust={len(resp.analyses)}"
        )
    for idx, (py_a, rs_a) in enumerate(
        zip(py_sim.analyses, resp.analyses, strict=True)
    ):
        kind = rs_a.WhichOneof("kind")
        if isinstance(py_a, mt_lib.Op):
            if kind != "op":
                raise AssertionError(
                    f"{context}: analysis[{idx}] kind mismatch: python=op, rust={kind!r}"
                )
        elif isinstance(py_a, mt_lib.Dc):
            if (
                kind != "dc"
                or rs_a.dc.source != py_a.source
                or _float_bits(rs_a.dc.start) != _float_bits(py_a.start)
                or _float_bits(rs_a.dc.stop) != _float_bits(py_a.stop)
                or _float_bits(rs_a.dc.step) != _float_bits(py_a.step)
            ):
                raise AssertionError(
                    f"{context}: analysis[{idx}] Dc mismatch: "
                    f"python={py_a!r}, rust={rs_a!r}"
                )
        elif isinstance(py_a, mt_lib.Ac):
            if (
                kind != "ac"
                or _float_bits(rs_a.ac.start_hz) != _float_bits(py_a.start_hz)
                or _float_bits(rs_a.ac.stop_hz) != _float_bits(py_a.stop_hz)
                or rs_a.ac.points_per_decade != py_a.points_per_decade
            ):
                raise AssertionError(
                    f"{context}: analysis[{idx}] Ac mismatch: "
                    f"python={py_a!r}, rust={rs_a!r}"
                )
        elif isinstance(py_a, mt_lib.Tran):
            py_has_max = py_a.max_step_s is not None
            rs_has_max = kind == "tran" and rs_a.tran.HasField("max_step_s")
            if (
                kind != "tran"
                or _float_bits(rs_a.tran.step_s) != _float_bits(py_a.step_s)
                or _float_bits(rs_a.tran.stop_s) != _float_bits(py_a.stop_s)
                or py_has_max != rs_has_max
                or (
                    py_a.max_step_s is not None
                    and _float_bits(rs_a.tran.max_step_s)
                    != _float_bits(py_a.max_step_s)
                )
                or rs_a.tran.method != py_a.method
            ):
                raise AssertionError(
                    f"{context}: analysis[{idx}] Tran mismatch: "
                    f"python={py_a!r}, rust={rs_a!r}"
                )
        elif isinstance(py_a, mt_lib.Noise):
            if (
                kind != "noise"
                or rs_a.noise.output != py_a.output
                or rs_a.noise.source != py_a.source
                or _float_bits(rs_a.noise.start_hz) != _float_bits(py_a.start_hz)
                or _float_bits(rs_a.noise.stop_hz) != _float_bits(py_a.stop_hz)
                or rs_a.noise.points_per_decade != py_a.points_per_decade
            ):
                raise AssertionError(
                    f"{context}: analysis[{idx}] Noise mismatch: "
                    f"python={py_a!r}, rust={rs_a!r}"
                )
        else:
            raise AssertionError(f"{context}: unknown analysis type {type(py_a)!r}")

    if tuple(resp.probes) != py_sim.probes:
        raise AssertionError(
            f"{context}: adapt simulation probes mismatch: "
            f"python={py_sim.probes!r}, rust={tuple(resp.probes)!r}"
        )
    if len(resp.drives) != len(py_sim.drives):
        raise AssertionError(
            f"{context}: adapt simulation drives count mismatch: "
            f"python={len(py_sim.drives)}, rust={len(resp.drives)}"
        )
    for idx, (py_d, rs_d) in enumerate(zip(py_sim.drives, resp.drives, strict=True)):
        if rs_d.source != py_d.source or rs_d.value.SerializeToString(
            deterministic=True
        ) != py_d.value.SerializeToString(deterministic=True):
            raise AssertionError(
                f"{context}: adapt simulation drives[{idx}] mismatch: "
                f"python=({py_d.source!r}, {py_d.value!r}), "
                f"rust=({rs_d.source!r}, {rs_d.value!r})"
            )


def _compare_adapt_driven(
    worker: _Worker,
    context: str,
    fixture_msg: compile_pb2.Fixture,
    drives_protos: Sequence[compile_pb2.Drive],
    py_driven: protocol_lib.BuiltFixture,
) -> None:
    """Compares Rust `adapt::driven` against Python `protocol.driven`."""
    resp = worker.call(
        compare_pb2.Request(
            adapt=compare_pb2.AdaptRequest(
                driven=compare_pb2.AdaptDrivenRequest(
                    fixture=fixture_msg, drives=list(drives_protos)
                )
            )
        )
    ).adapt.driven
    if resp.error:
        raise AssertionError(
            f"{context}: unexpected Rust adapt driven error: {resp.error}"
        )
    _check_extracted_fixture_parity(
        context,
        py_driven.testbench,
        resp.testbench,
        resp.places,
        resp.units,
        resp.stress_scales,
        resp.schematics,
    )


def _required_round_plans(
    plans_by_stage: Mapping[tuple[int, str], Path],
    final_plans_by_type: Mapping[str, Path],
    types: Sequence[str],
    stages: int,
) -> set[tuple[str, int, int]]:
    """Derives every required `(call_id, stage, plan_idx)` independently from
    the decoded round files (`0..=stages`) before and apart from the comparison
    loop, so an omitted early-round plan can never pass."""
    required: set[tuple[str, int, int]] = set()
    for type_name in types:
        round_files: list[tuple[int, Path]] = [
            *((stage, plans_by_stage[(stage, type_name)]) for stage in range(stages)),
            (stages, final_plans_by_type[type_name]),
        ]
        for stage, plan_path in round_files:
            plan_responses = protocol_pb2.Responses.FromString(plan_path.read_bytes())
            for resp in plan_responses.responses:
                if resp.WhichOneof("outcome") == "planned":
                    for plan_idx in range(len(resp.planned.plans)):
                        key = (resp.id, stage, plan_idx)
                        if key in required:
                            raise AssertionError(
                                f"duplicate planned simulation {key!r} across round files"
                            )
                        required.add(key)
    return required


def _required_adapt_fixtures(
    inputs_by_type: Mapping[str, Path],
    types: Sequence[str],
) -> set[tuple[str, str]]:
    """Derives every required `(type_name, fixture_name)` independently from
    every `CompileInputs.fixtures` entry (including any unreferenced fixture)
    before and apart from the comparison loop."""
    required: set[tuple[str, str]] = set()
    for type_name in types:
        compile_inputs = protocol_pb2.CompileInputs.FromString(
            inputs_by_type[type_name].read_bytes()
        )
        for fixture_name in compile_inputs.fixtures:
            required.add((type_name, fixture_name))
    return required


def _verify_adapt_coverage(
    invocations: Mapping[str, preparation_pb2.PreparedInvocation],
    compared_conditions: set[str],
    required_fixtures: set[tuple[str, str]],
    compared_fixtures: set[tuple[str, str]],
    required_plans: set[tuple[str, int, int]],
    compared_simulations: set[tuple[str, int, int]],
    compared_driven: set[tuple[str, int, int]],
) -> None:
    """Ensures every manifest invocation's condition, every `CompileInputs`
    fixture entry, and every planned simulation's `simulation_of` and `driven`
    across all rounds `0..=stages` was compared through Rust
    `sim_compile::adapt`."""
    expected_ids = set(invocations)
    missing_conds = sorted(expected_ids - compared_conditions)
    extra_conds = sorted(compared_conditions - expected_ids)
    if missing_conds:
        raise AssertionError(
            f"adapt condition coverage mismatch: missing {len(missing_conds)} "
            f"invocation(s) (e.g. {missing_conds[:5]!r})"
        )
    if extra_conds:
        raise AssertionError(
            f"adapt condition coverage mismatch: unexpected {len(extra_conds)} "
            f"invocation(s) (e.g. {extra_conds[:5]!r})"
        )

    missing_fix = sorted(required_fixtures - compared_fixtures)
    extra_fix = sorted(compared_fixtures - required_fixtures)
    if missing_fix:
        raise AssertionError(
            f"adapt fixture coverage mismatch: missing fixture(s) {missing_fix[:5]!r}"
        )
    if extra_fix:
        raise AssertionError(
            f"adapt fixture coverage mismatch: unexpected fixture(s) {extra_fix[:5]!r}"
        )

    for label, got_plans in (
        ("simulation", compared_simulations),
        ("driven", compared_driven),
    ):
        missing = sorted(required_plans - got_plans)
        extra = sorted(got_plans - required_plans)
        if missing:
            raise AssertionError(
                f"adapt {label} coverage mismatch: missing {len(missing)} planned "
                f"simulation(s) (e.g. {missing[:5]!r})"
            )
        if extra:
            raise AssertionError(
                f"adapt {label} coverage mismatch: unexpected {len(extra)} planned "
                f"simulation(s) (e.g. {extra[:5]!r})"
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
    """Runs Step 4b/4c/4d/4e leaf and netlister comparisons on one spec check's pool artifacts."""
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

    loaded_cell_devices = simulator.load_cell_devices(cell_devices_path)
    loaded_cell_devices_digest = _cell_devices_digest(loaded_cell_devices)
    empty_cell_devices_digest = _cell_devices_digest({})
    read_back_source = readback_lib.named("show")
    _register_context(
        worker,
        cell_devices_key=loaded_cell_devices_digest,
        cell_devices=loaded_cell_devices,
    )
    registered_pdks: set[bytes] = set()
    registered_fixtures: set[bytes] = set()

    # Always check readback baseline (`show` on nominal & negated MC, plus refusal).
    seen_readback: set[tuple[int, bool]] = {(0, False), (1, True)}
    _compare_readback(worker, "unknown", 0, False, _OUTPUT_DIR)

    # Key stress deduplication on (module, sha256(spice), scale IEEE-754 bits)
    # so large extracted SPICE texts aren't retained and 0.0 / -0.0 stay distinct.
    seen_stress: set[tuple[str, bytes, bytes | None]] = set()
    seen_subcircuits: dict[tuple[bytes, str | None], str] = {}
    seen_module_lines: set[bytes] = set()
    seen_circuits: dict[bytes, _CircuitOutcome] = {}
    seen_rust_decks: dict[bytes, _DeckRecord] = {}
    seen_adapt_conditions: set[bytes] = set()
    seen_adapt_fixtures: set[bytes] = set()
    seen_adapt_simulations: set[bytes] = set()
    seen_adapt_driven: set[bytes] = set()
    required_subcircuits_bytes: dict[tuple[str, str], set[str]] = {}
    compared_subcircuits_bytes: dict[tuple[str, str], set[str]] = {}
    required_subcircuits_refusals: dict[tuple[str, str], set[str]] = {}
    compared_subcircuits_refusals: dict[tuple[str, str], set[str]] = {}
    required_nominal_modules: dict[tuple[str, str], set[str]] = {}
    compared_nominal_modules: dict[tuple[str, str], set[str]] = {}
    required_gradient_modules: dict[tuple[str, str, bytes], _GradientRequirement] = {}
    compared_gradient_modules: dict[tuple[str, str, bytes], dict[str, int | None]] = {}
    required_probe_modules: dict[tuple[str, str, int], _GradientRequirement] = {}
    compared_probe_modules: dict[tuple[str, str, int], dict[str, int | None]] = {}
    required_circuit_plans = _required_round_plans(
        plans_by_stage, final_plans_by_type, ordered_types, stages
    )
    compared_circuit_plans: dict[tuple[str, int, int], _PlannedCircuitRecord] = {}
    compared_deck_plans: dict[tuple[str, int, int], _DeckRecord] = {}
    required_circuit_probes: set[tuple[str, str, int]] = set()
    compared_circuit_probes: set[tuple[str, str, int]] = set()
    compared_adapt_conditions: set[str] = set()
    required_adapt_fixtures = _required_adapt_fixtures(inputs_by_type, ordered_types)
    compared_adapt_fixtures: set[tuple[str, str]] = set()
    compared_adapt_simulations: set[tuple[str, int, int]] = set()
    compared_adapt_driven: set[tuple[str, int, int]] = set()
    compared_call_ids: set[str] = set()
    round_responses: dict[str, dict[int, tuple[str, int, bytes]]] = {}
    call_mc_seeds: dict[str, set[int]] = {}
    call_declined_estimates: dict[str, set[str]] = {}
    compared_mc_draws: dict[tuple[str, int], int] = {}
    compared_mc_estimates: dict[str, list[str]] = {}
    compared_mc_added: dict[str, list[str]] = {}
    mismatch_stats = _MismatchStats()
    subcircuits_stats = mismatch_stats.subcircuits
    module_lines_stats = mismatch_stats.module_lines
    circuit_stats = mismatch_stats.circuit
    adapt_stats = mismatch_stats.adapt
    deck_stats = mismatch_stats.deck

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
        if pdk_proto is not None and pdk_digest not in registered_pdks:
            _register_context(worker, pdk_key=pdk_digest, pdk=pdk_proto)
            registered_pdks.add(pdk_digest)
        inputs = compile_lib._CompileInputs(compile_inputs)

        conditions_by_id: dict[str, Condition] = {}
        for call in compile_inputs.calls:
            if call.id in compared_call_ids:
                raise AssertionError(
                    f"call id {call.id!r} appears in more than one type's CompileInputs"
                )
            compared_call_ids.add(call.id)
            if not call.HasField("condition"):
                raise ProtocolError(f"call {call.id!r} has no condition")
            cond_obj = inputs.condition(call.condition)
            conditions_by_id[call.id] = cond_obj
            cond_key = hashlib.sha256(
                pdk_digest + call.condition.SerializeToString(deterministic=True)
            ).digest()
            if cond_key not in seen_adapt_conditions:
                _compare_adapt_condition(
                    worker,
                    f"{type_name}/{call.fixture}/{call.id}/condition",
                    call.condition,
                    pdk_proto,
                    cond_obj,
                )
                seen_adapt_conditions.add(cond_key)
                adapt_stats.unique_conditions += 1
            adapt_stats.conditions += 1
            compared_adapt_conditions.add(call.id)

        # 1. Compare stress leaves across every external_spice module of every fixture.
        fixture_places_by_module: dict[str, dict[str, list[compile_pb2.Place]]] = {}
        fixture_units_protos: dict[str, list[compile_pb2.Unit]] = {}
        fixture_digests: dict[str, bytes] = {}
        for fixture_name, fixture in sorted(compile_inputs.fixtures.items()):
            fix_digest = hashlib.sha256(
                fixture.SerializeToString(deterministic=True)
            ).digest()
            fixture_digests[fixture_name] = fix_digest
            if fix_digest not in registered_fixtures:
                _register_context(worker, fixture_key=fix_digest, fixture=fixture)
                registered_fixtures.add(fix_digest)
            built_fix = inputs.fixture(fixture_name)
            if fix_digest not in seen_adapt_fixtures:
                _compare_adapt_fixture(
                    worker,
                    f"{type_name}/{fixture_name}/fixture",
                    fixture,
                    built_fix,
                )
                seen_adapt_fixtures.add(fix_digest)
                adapt_stats.unique_fixtures += 1
            adapt_stats.fixtures += 1
            compared_adapt_fixtures.add((type_name, fixture_name))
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

            # Compare nominal `module_lines` on every module of `fixture.testbench`.
            tb_ports = {
                m.name: [p.name for p in m.ports] for m in fixture.testbench.modules
            }
            tb_subckts = spice_writer.subckt_names(fixture.testbench)
            compared_nom_names: set[str] = set()
            for module in fixture.testbench.modules:
                is_top = module.name == fixture.testbench.top
                mod_scale = (
                    scales.get(module.name)
                    if module.WhichOneof("body") == "external_spice"
                    else None
                )
                module_lines_stats.nominal_modules += 1
                ml_digest = _module_lines_digest(
                    pdk_digest,
                    module,
                    tb_ports,
                    tb_subckts,
                    is_top,
                    fingers=None,
                    grad_bytes=b"",
                    stress_scale=mod_scale,
                )
                if ml_digest not in seen_module_lines:
                    seen_module_lines.add(ml_digest)
                    module_lines_stats.unique_calls += 1
                    module_lines_stats.total_bytes += _compare_module_lines(
                        worker,
                        f"{type_name}/{fixture_name}/nominal/{module.name}",
                        module,
                        pdk_proto,
                        tb_ports,
                        tb_subckts,
                        is_top,
                        stress_scale=mod_scale,
                    )
                compared_nom_names.add(module.name)
            compared_nominal_modules[(type_name, fixture_name)] = compared_nom_names

            if pdk_proto is not None:
                mfg_packages = _select_subcircuit_packages(
                    f"{type_name}/{fixture_name}", fixture
                )
                compared_byte_labels: set[str] = set()
                compared_refusal_labels: set[str] = set()
                for label, pkg, _has_ext in mfg_packages:
                    expected_refusal = _expected_subcircuit_refusal(pkg, pdk_proto)
                    pkg_digest = hashlib.sha256(
                        pdk_digest + pkg.SerializeToString(deterministic=True)
                    ).digest()
                    skey = (pkg_digest, expected_refusal)
                    outcome = seen_subcircuits.get(skey)
                    if outcome is None:
                        outcome, byte_len = _compare_subcircuits(
                            worker,
                            f"{type_name}/{fixture_name}/{label}",
                            pkg,
                            pdk_proto,
                            expected_refusal=expected_refusal,
                        )
                        seen_subcircuits[skey] = outcome
                        if outcome == "bytes":
                            subcircuits_stats.unique_packages += 1
                            subcircuits_stats.total_bytes += byte_len
                        else:
                            subcircuits_stats.unique_refusals += 1
                    if outcome == "bytes":
                        subcircuits_stats.fixture_packages += 1
                        compared_byte_labels.add(label)
                    else:
                        subcircuits_stats.refusal_packages += 1
                        compared_refusal_labels.add(label)
                compared_subcircuits_bytes[(type_name, fixture_name)] = (
                    compared_byte_labels
                )
                compared_subcircuits_refusals[(type_name, fixture_name)] = (
                    compared_refusal_labels
                )

        # 2. Compare gradient leaves, collect every read-back (seed, negated)
        #    pair the compiler emits, and group real Monte Carlo mismatch calls.
        seen_gradients: set[tuple[str, bytes]] = set()
        fixtures_with_real_gradient: set[str] = set()
        mc_groups: dict[tuple[str, bytes, tuple[bytes, ...]], _MismatchGroup] = {}
        for call in compile_inputs.calls:
            cond = call.condition
            condition = conditions_by_id[call.id]
            built = inputs.fixture(call.fixture)
            fixture_pb = compile_inputs.fixtures[call.fixture]
            req_sub_bytes, req_sub_refusals = _required_subcircuits(
                fixture_pb, pdk_proto
            )
            required_subcircuits_bytes[(type_name, call.fixture)] = req_sub_bytes
            required_subcircuits_refusals[(type_name, call.fixture)] = req_sub_refusals
            required_nominal_modules[(type_name, call.fixture)] = {
                m.name for m in fixture_pb.testbench.modules
            }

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
                # Derive required modules and expected finger placements purely
                # from the fixture's testbench and annotations BEFORE and APART
                # from `netlister._placed`.
                req_key = (type_name, call.fixture, grad_bytes)
                required_gradient_modules[req_key] = _required_gradient_inventory(
                    fixture_pb
                )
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
                    # Also compare full `module_lines` on every placed module
                    # under this real gradient and its stress scales.
                    grad_places = dict(resolved)
                    if built.testbench.name in grad_places:
                        grad_places[built.testbench.package.top] = grad_places.pop(
                            built.testbench.name
                        )
                    placed_pkg, mod_fingers = netlister._placed(
                        built.testbench.package, grad_places
                    )
                    grad_ports = {
                        m.name: [p.name for p in m.ports] for m in placed_pkg.modules
                    }
                    grad_subckts = spice_writer.subckt_names(placed_pkg)
                    grad_scales = simulator._stress_scales(built.testbench) or {}
                    compared_grad_fingers: dict[str, int | None] = {}
                    for module in placed_pkg.modules:
                        is_top = module.name == placed_pkg.top
                        mod_scale = (
                            grad_scales.get(module.name)
                            if module.WhichOneof("body") == "external_spice"
                            else None
                        )
                        fingers_for_mod = mod_fingers.get(module.name)
                        module_lines_stats.gradient_modules += 1
                        ml_digest = _module_lines_digest(
                            pdk_digest,
                            module,
                            grad_ports,
                            grad_subckts,
                            is_top,
                            fingers=fingers_for_mod,
                            grad_bytes=grad_bytes,
                            stress_scale=mod_scale,
                        )
                        if ml_digest not in seen_module_lines:
                            seen_module_lines.add(ml_digest)
                            module_lines_stats.unique_calls += 1
                            module_lines_stats.total_bytes += _compare_module_lines(
                                worker,
                                f"{type_name}/{call.fixture}/grad/{module.name}",
                                module,
                                pdk_proto,
                                grad_ports,
                                grad_subckts,
                                is_top,
                                fingers=fingers_for_mod,
                                gradient_proto=cond.gradient,
                                stress_scale=mod_scale,
                            )
                        compared_grad_fingers[module.name] = (
                            len(fingers_for_mod)
                            if fingers_for_mod is not None
                            else None
                        )
                    compared_gradient_modules[req_key] = compared_grad_fingers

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

        # 2b. Decode every round's plans (0..stages-1) and final_plans
        #     (stage == stages), pair against this type's CompileInputs, and
        #     compare `netlister.circuit` per planned simulation using the exact
        #     inputs prepared by Python's own `protocol.planned` (driven fixture,
        #     source-zeroed `_structure` package where `shares` applies, and
        #     `devices` only for noise analyses).
        seen_planned: dict[bytes, _PlannedCircuitRecord] = {}
        round_files: list[tuple[int, Path]] = [
            *((stage, plans_by_stage[(stage, type_name)]) for stage in range(stages)),
            (stages, final_plans_by_type[type_name]),
        ]
        for stage, plan_path in round_files:
            plan_responses = protocol_pb2.Responses.FromString(plan_path.read_bytes())
            pairs = compile_lib._paired(
                compile_inputs, plan_responses, subset=stage > 0
            )
            _record_round_responses(stage, plan_responses, round_responses)
            for resp, call in pairs:
                if resp.WhichOneof("outcome") != "planned":
                    continue
                condition = conditions_by_id[call.id]
                built = inputs.fixture(call.fixture)
                fixture_pb = compile_inputs.fixtures[call.fixture]
                fix_digest = fixture_digests[call.fixture]
                for plan_idx, plan in enumerate(resp.planned.plans):
                    plan_key = (call.id, stage, plan_idx)
                    plan_ctx = (
                        f"{type_name}/{call.fixture}/{call.id}/r{stage}/p{plan_idx}"
                    )
                    plan_bytes = plan.SerializeToString(deterministic=True)
                    py_sim = protocol_lib.simulation_of(plan)
                    sim_key = hashlib.sha256(plan_bytes).digest()
                    if sim_key not in seen_adapt_simulations:
                        _compare_adapt_simulation(
                            worker, f"{plan_ctx}/sim", plan, py_sim
                        )
                        seen_adapt_simulations.add(sim_key)
                        adapt_stats.unique_simulations += 1
                    adapt_stats.simulations += 1
                    compared_adapt_simulations.add(plan_key)

                    drives_hash = hashlib.sha256(fix_digest)
                    for d in plan.drives:
                        drives_hash.update(d.SerializeToString(deterministic=True))
                        drives_hash.update(b"\0")
                    driven_key = drives_hash.digest()
                    if driven_key not in seen_adapt_driven:
                        py_driven = protocol_lib.driven(built, py_sim.drives)
                        _compare_adapt_driven(
                            worker,
                            f"{plan_ctx}/driven",
                            fixture_pb,
                            plan.drives,
                            py_driven,
                        )
                        seen_adapt_driven.add(driven_key)
                        adapt_stats.unique_driven += 1
                    adapt_stats.driven += 1
                    compared_adapt_driven.add(plan_key)

                    planned_rec = _compare_planned_circuit(
                        worker,
                        plan_ctx,
                        call.fixture,
                        built,
                        condition,
                        call.condition,
                        plan,
                        fixture_key=fix_digest,
                        read_back_source=read_back_source,
                        cell_devices=loaded_cell_devices,
                        loaded_cell_devices_digest=loaded_cell_devices_digest,
                        pdk_proto=pdk_proto,
                        pdk_digest=pdk_digest,
                        seen_circuits=seen_circuits,
                        seen_planned=seen_planned,
                        seen_rust_decks=seen_rust_decks,
                        circuit_stats=circuit_stats,
                        deck_stats=deck_stats,
                    )
                    compared_circuit_plans[plan_key] = planned_rec
                    if planned_rec.deck_record is None:
                        raise AssertionError(
                            f"{plan_ctx}: planned record missing deck_record"
                        )
                    compared_deck_plans[plan_key] = planned_rec.deck_record
            del plan_responses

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
        # a check's fixtures have places without gradient calls of their own,
        # tracked against the same independent gradient inventory.
        for fixture_name, fixture_pb in sorted(compile_inputs.fixtures.items()):
            if fixture_name in fixtures_with_real_gradient:
                continue
            probe_req = _required_gradient_inventory(fixture_pb)
            if not any(count > 0 for count in probe_req.finger_counts.values()):
                continue
            probes = _probe_gradients()
            for idx in range(len(probes)):
                required_probe_modules[(type_name, fixture_name, idx)] = probe_req
                required_circuit_probes.add((type_name, fixture_name, idx))
            by_module = fixture_places_by_module[fixture_name]
            built_probe = inputs.fixture(fixture_name)
            probe_resolved = simulator._places(built_probe.testbench)
            places = [
                place
                for module_name in sorted(probe_resolved)
                for place in by_module[module_name]
            ]
            if built_probe.testbench.name in probe_resolved:
                probe_resolved[built_probe.testbench.package.top] = probe_resolved.pop(
                    built_probe.testbench.name
                )
            placed_probe_pkg, probe_mod_fingers = netlister._placed(
                built_probe.testbench.package, probe_resolved
            )
            probe_ports = {
                m.name: [p.name for p in m.ports] for m in placed_probe_pkg.modules
            }
            probe_subckts = spice_writer.subckt_names(placed_probe_pkg)
            probe_scales = simulator._stress_scales(built_probe.testbench) or {}
            probe_cd = loaded_cell_devices if pdk_proto is not None else {}
            probe_cd_digest = (
                b"S" + loaded_cell_devices_digest
                if pdk_proto is not None
                else b"S" + empty_cell_devices_digest
            )
            for idx, probe in enumerate(probes):
                _compare_gradient(
                    worker,
                    f"{type_name}/{fixture_name}/probe_{idx}",
                    probe,
                    places,
                )
                probe_grad_bytes = probe.SerializeToString(deterministic=True)
                p_digest = _circuit_digest(
                    pdk_digest,
                    built_probe.testbench.package,
                    grad_bytes=probe_grad_bytes,
                    places=probe_resolved,
                    with_dealer=False,
                    units=None,
                    estimated_protos=(),
                    stress_scales=probe_scales or None,
                    with_devices=True,
                    cell_devices_digest=probe_cd_digest,
                )
                if p_digest not in seen_circuits:
                    p_outcome = _compare_circuit(
                        worker,
                        f"{type_name}/{fixture_name}/probe_{idx}",
                        built_probe.testbench.package,
                        pdk_proto,
                        gradient_proto=probe,
                        places=probe_resolved,
                        with_dealer=False,
                        units=None,
                        estimated_protos=(),
                        stress_scales=probe_scales or None,
                        with_devices=True,
                        cell_devices=probe_cd,
                    )
                    seen_circuits[p_digest] = p_outcome
                    circuit_stats.unique_calls += 1
                    circuit_stats.total_bytes += p_outcome.byte_len
                    circuit_stats.total_devices += p_outcome.device_count
                circuit_stats.probe_calls += 1
                compared_circuit_probes.add((type_name, fixture_name, idx))
                compared_probe_fingers: dict[str, int | None] = {}
                for module in placed_probe_pkg.modules:
                    is_top = module.name == placed_probe_pkg.top
                    mod_scale = (
                        probe_scales.get(module.name)
                        if module.WhichOneof("body") == "external_spice"
                        else None
                    )
                    fingers_for_mod = probe_mod_fingers.get(module.name)
                    module_lines_stats.probe_modules += 1
                    ml_digest = _module_lines_digest(
                        pdk_digest,
                        module,
                        probe_ports,
                        probe_subckts,
                        is_top,
                        fingers=fingers_for_mod,
                        grad_bytes=probe_grad_bytes,
                        stress_scale=mod_scale,
                    )
                    if ml_digest not in seen_module_lines:
                        seen_module_lines.add(ml_digest)
                        module_lines_stats.unique_calls += 1
                        module_lines_stats.total_bytes += _compare_module_lines(
                            worker,
                            f"{type_name}/{fixture_name}/probe_{idx}/{module.name}",
                            module,
                            pdk_proto,
                            probe_ports,
                            probe_subckts,
                            is_top,
                            fingers=fingers_for_mod,
                            gradient_proto=probe,
                            stress_scale=mod_scale,
                        )
                    compared_probe_fingers[module.name] = (
                        len(fingers_for_mod) if fingers_for_mod is not None else None
                    )
                compared_probe_modules[(type_name, fixture_name, idx)] = (
                    compared_probe_fingers
                )

        del compile_inputs

    # Verify the compared CompileInputs and plans account for every invocation
    # and simulated stage recorded in the pool's merged Preparation manifest,
    # and that every Monte Carlo mismatch session/seed and every manifest-implied
    # fixture's subcircuits and module_lines were compared.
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
    _verify_subcircuits_coverage(
        required_subcircuits_bytes,
        compared_subcircuits_bytes,
        required_subcircuits_refusals,
        compared_subcircuits_refusals,
    )
    _verify_module_lines_coverage(
        required_nominal_modules,
        compared_nominal_modules,
        required_gradient_modules,
        compared_gradient_modules,
        required_probe_modules,
        compared_probe_modules,
    )
    _verify_circuit_coverage(
        invocations,
        required_circuit_plans,
        compared_circuit_plans,
        required_circuit_probes,
        compared_circuit_probes,
    )
    _verify_adapt_coverage(
        invocations,
        compared_adapt_conditions,
        required_adapt_fixtures,
        compared_adapt_fixtures,
        required_circuit_plans,
        compared_adapt_simulations,
        compared_adapt_driven,
    )
    _verify_deck_coverage(
        invocations,
        required_circuit_plans,
        compared_deck_plans,
    )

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
        f"total_bytes={stats.subcircuits.total_bytes} "
        f"refusal_packages={stats.subcircuits.refusal_packages} "
        f"unique_refusals={stats.subcircuits.unique_refusals}"
    )
    print(
        f"MODULE_LINES_SUMMARY: nominal_modules={stats.module_lines.nominal_modules} "
        f"gradient_modules={stats.module_lines.gradient_modules} "
        f"probe_modules={stats.module_lines.probe_modules} "
        f"unique_calls={stats.module_lines.unique_calls} "
        f"total_bytes={stats.module_lines.total_bytes}"
    )
    print(
        f"CIRCUIT_SUMMARY: planned_simulations={stats.circuit.planned_simulations} "
        f"unique_calls={stats.circuit.unique_calls} "
        f"mc_calls={stats.circuit.mc_calls} "
        f"gradient_calls={stats.circuit.gradient_calls} "
        f"noise_calls={stats.circuit.noise_calls} "
        f"driven_calls={stats.circuit.driven_calls} "
        f"shared_calls={stats.circuit.shared_calls} "
        f"probe_calls={stats.circuit.probe_calls} "
        f"total_bytes={stats.circuit.total_bytes} "
        f"total_devices={stats.circuit.total_devices}"
    )
    print(
        f"ADAPT_SUMMARY: conditions={stats.adapt.conditions} "
        f"unique_conditions={stats.adapt.unique_conditions} "
        f"fixtures={stats.adapt.fixtures} "
        f"unique_fixtures={stats.adapt.unique_fixtures} "
        f"simulations={stats.adapt.simulations} "
        f"unique_simulations={stats.adapt.unique_simulations} "
        f"driven={stats.adapt.driven} "
        f"unique_driven={stats.adapt.unique_driven}"
    )
    print(
        f"DECK_SUMMARY: planned_simulations={stats.deck.planned_simulations} "
        f"unique_calls={stats.deck.unique_calls} "
        f"byte_identical={stats.deck.byte_identical} "
        f"mc_mismatch={stats.deck.mc_mismatch} "
        f"differing_mc_sims={stats.deck.differing_mc_sims} "
        f"total_request_bytes={stats.deck.total_request_bytes}"
    )


if __name__ == "__main__":
    main()
