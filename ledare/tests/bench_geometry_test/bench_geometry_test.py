# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end pinned-digest, invariance, CLI, scene, and golden render tests for bench geometry."""

from __future__ import annotations

import argparse
import hashlib
import os
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import Runfiles

from ledare.spec import data_spec_pb2

_PNG_MAGIC = b"\x89PNG\r\n\x1a\n"

# Pre-Step-9 SHA-256 baselines recorded before legacy ASCII fixture support was
# deleted in Step 9:
# - `_EXPECTED_MANIFEST_SHA256` and `_EXPECTED_OPERATING_POINT_REQUESTS_SHA256`
#   were verified byte-identical between the deleted legacy ASCII
#   `inv_ascii.bench` and `inv_geom.bench`.
# - `_EXPECTED_HOOKS_SPEC_SHA256` pins `inv_geom_verification_hooks_spec.binpb` across Step 9
#   (its pre-Step-9 ASCII counterpart `inv_ascii_hooks_spec.binpb` hashed to
#   `b581d371...` because the two hooks protos differed in both `bench_path`
#   and `bench` — the ASCII proto retained `drawing`, while the geometry proto
#   serializes canonical pin labels/geometry — even though both planned
#   byte-identical simulation requests).
# - `_EXPECTED_MANIFEST_SHA256` was recorded again when every deck gained the
#   capture of its operating point (docs/internal/decisions/netlists_and_simulation.md,
#   "Every simulation keeps an operating point ..."): the manifest names each
#   session by its request's digest, which covers the deck. The planned
#   operating_point requests and the hooks' spec kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when
#   ledare/spec/measurement.proto gained `Every.members` (`EveryMember`): the
#   hooks' spec keeps the spec's descriptors (`DataSpec.descriptors`), a set
#   that holds measurement.proto. The manifest and the planned operating_point
#   requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again for protobuf 35, whose
#   descriptor.proto changes the descriptor set embedded in the hooks' spec.
# - `_EXPECTED_MANIFEST_SHA256` and `_EXPECTED_OPERATING_POINT_REQUESTS_SHA256`
#   were recorded again when `Requests.views` (`FixtureView`) was added to
#   `protocol.proto` and populated by `spec_runner plan` (measurement_api step
#   3a): `First::identity` hashes the first round's `Requests` into the
#   manifest's identity while every simulation request in the manifest kept its
#   bytes, and the hooks' spec kept its bytes.
# - `_EXPECTED_MANIFEST_SHA256` and `_EXPECTED_OPERATING_POINT_REQUESTS_SHA256`
#   were recorded again when `CompileInputs` was split out of `Requests`
#   (measurement_api step 3c): `Requests` dropped `pdk`, `fixtures`, and
#   `Plan.condition` / `Advance.condition`, while `First::identity` hashes both
#   `Requests` and `CompileInputs` into the manifest's identity. Every
#   simulation request in the manifest kept its bytes, and the hooks' spec kept
#   its bytes.
# - `_EXPECTED_MANIFEST_SHA256` was recorded again when `LayoutRules.seam_spaces`,
#   `LayoutRules.latchup_mark_source`, and `CapacitorLayout.forbidden_bottom_cuts`
#   were added to `pdk.proto` and populated in the PDK descriptors (pdk_packages
#   step 1, part 4A): `First::identity` hashes `CompileInputs` (which includes
#   the PDK descriptor) into the manifest's identity, while every simulation
#   request, the planned operating_point requests, and the hooks' spec kept
#   their bytes.
# - `_EXPECTED_MANIFEST_SHA256` was recorded again when every compiled deck
#   gained `optran 1 1 1 0 0 0` in `.control` to disable ngspice's transient
#   operating-point fallback: the manifest names each session by its request's
#   digest and `shared` offset, both of which cover the deck. The planned
#   operating_point requests and the hooks' spec kept their bytes.
# - `_EXPECTED_MANIFEST_SHA256` was recorded again when every compiled deck's
#   `.options` line gained `klu_refine=apply klu_refine_kcl=on` for branch-wise
#   DC KLU residual refinement and KCL checking: the manifest names each
#   session by its request's digest and `shared` offset, both of which cover
#   the deck. The planned operating_point requests and the hooks' spec kept
#   their bytes.
# - `_EXPECTED_MANIFEST_SHA256` was recorded again when the descriptor's
#   `Simulation` became the simulator's configuration, a file of its own
#   (pdk_packages step 4.3b): `First::identity` hashes `CompileInputs`, whose
#   PDK descriptor lost the field, into the manifest's identity, while the plan
#   without its identity, every simulation request, the planned operating_point
#   requests and the hooks' spec kept their bytes.
# - `_EXPECTED_MANIFEST_SHA256` was recorded again when each stage's plan
#   came to place each invocation's simulations by their stage and their
#   positions in its file of simulations (`Simulated`), in place of its
#   sessions' requests, and `CompileInputs` lost the PDK's descriptor, which
#   the PDK's compile program reads of its own (pdk_packages step 6.6): the
#   manifest is the pool's last plan, while the planned operating_point
#   requests and the hooks' spec kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when the inverter gained
#   a use with a lifetime (`InvRequirements`), which its circuit-only sign-off,
#   of a target without a layout, holds its devices at: the hooks' spec keeps
#   the spec's requirements message. The manifest and the planned
#   operating_point requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when
#   ledare/spec/measurement.proto gained `CollectionReduction`, `ReductionKind`,
#   and `Measurement.collection_reduction` (spec_reductions step 3): the hooks'
#   spec keeps the spec's descriptors (`DataSpec.descriptors`), which include
#   measurement.proto. The manifest and the planned operating_point requests
#   kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when
#   ledare/spec/measurement.proto gained `Measurement.group` (`Group`,
#   `ConditionReduction` with its `member_unit`, `ConditionMember`;
#   spec_reductions step 5): the
#   hooks' spec keeps the spec's descriptors, which include measurement.proto.
#   The manifest and the planned operating_point requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when `Group` gained the
#   expectation that it is of and of each({...}) its key (`Group.expectation`,
#   `Group.key`; spec_reductions step 5): the hooks' spec keeps the spec's
#   descriptors, which include measurement.proto. The manifest and the planned
#   operating_point requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when `ConditionReduction`
#   gained its mark of a reduction of each sample
#   (`ConditionReduction.each_sample`; spec_reductions step 6), for the same
#   reason. The manifest and the planned operating_point requests kept their
#   bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when `Measurement` gained
#   the unit that the checker types its limit in (`Measurement.typed_unit`;
#   decibels_and_ratios step 1), for the same reason. The manifest and the
#   planned operating_point requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when `ReductionKind`
#   gained the spread by ratio (`GREATEST_TO_LEAST_RATIO`;
#   decibels_and_ratios step 6), for the same reason. The manifest and the
#   planned operating_point requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when `Sampled` gained its
#   mark of a geometric statistic (`Sampled.geometric`; decibels_and_ratios
#   step 7), for the same reason. The manifest and the planned operating_point
#   requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when `Sampled` gained
#   where a statistic's figures stand on its samples' axis (`Sampled.axis`,
#   `SampleAxis`), for the same reason. The manifest and the planned
#   operating_point requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again for protobuf 37.0, whose
#   descriptor.proto changes the descriptor set embedded in the hooks' spec.
#   The manifest and the planned operating_point requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when `ledare.EdgePin` was
#   retired from `ledare/parameters.proto`: the hooks' spec keeps the spec's
#   descriptors (`DataSpec.descriptors`), which include `parameters.proto`. The
#   manifest and the planned operating_point requests kept their bytes.
# - `_EXPECTED_HOOKS_SPEC_SHA256` was recorded again when benches and specs
#   came to say what kind of thing each name is of, `net("vss")`
#   (docs/proposals/done/explicit_references.md): the hooks' spec keeps their texts.
#   The manifest and the planned operating_point requests kept their bytes.
# - It was recorded again when a device's terminal, `term("VDD.p")`, came to be
#   told from a block's port, `port("DUT.inp")`, which the hooks' spec keeps.
#   The other two kept their bytes.
_EXPECTED_MANIFEST_SHA256 = (
    "e4ad2fff9c69b0139fa97f91fc82b3b68f7d2b809beaf5b832c272b5361da171"
)
_EXPECTED_OPERATING_POINT_REQUESTS_SHA256 = (
    "7bfa0dc5d2a7edbc021fbc48c7c698222ae604229d67643e97deef2a5141a1c9"
)
_EXPECTED_HOOKS_SPEC_SHA256 = (
    "979936f7d84cf3407a4a245caaa2435317247cbf77a79ee495061dab1961b0c8"
)


def _rlocation(rf: Runfiles, rpath: str) -> Path:
    resolved = rf.Rlocation(rpath)
    assert resolved is not None, f"missing runfile: {rpath}"
    path = Path(resolved)
    assert path.exists(), f"runfile path does not exist: {path}"
    return path


def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _run(
    cmd: list[str],
    *,
    input_bytes: bytes | None = None,
    expect_ok: bool = True,
) -> subprocess.CompletedProcess[bytes]:
    result = subprocess.run(
        cmd,
        input=input_bytes,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if expect_ok and result.returncode != 0:
        raise AssertionError(
            f"command failed ({result.returncode}): {cmd}\n"
            f"stdout:\n{result.stdout.decode(errors='replace')}\n"
            f"stderr:\n{result.stderr.decode(errors='replace')}"
        )
    if not expect_ok and result.returncode == 0:
        raise AssertionError(
            f"command unexpectedly succeeded: {cmd}\n"
            f"stdout:\n{result.stdout.decode(errors='replace')}"
        )
    return result


def _plan_command(
    spec_runner: Path,
    bench: Path,
    spec: Path,
    descriptors: Path,
    block_under_test: Path,
    operating_point_desc: Path,
    out_file: Path,
    inputs_file: Path,
    tests: Sequence[str] = (),
) -> list[str]:
    return [
        str(spec_runner),
        "plan",
        f"--bench={bench}",
        f"--spec={spec}",
        f"--descriptors={descriptors}",
        "--parameters-type=ledare.tests.bench_geometry_test.InvParameters",
        "--requirements-type=ledare.NoRequirements",
        f"--block={block_under_test}",
        "--stages=1",
        *(f"--test={test}" for test in tests),
        f"--type=operating_point={operating_point_desc}",
        f"--requests=operating_point={out_file}",
        f"--inputs=operating_point={inputs_file}",
    ]


def _plan_requests(
    spec_runner: Path,
    bench: Path,
    spec: Path,
    descriptors: Path,
    block_under_test: Path,
    operating_point_desc: Path,
    out_file: Path,
    inputs_file: Path,
    tests: Sequence[str] = (),
) -> tuple[bytes, bytes]:
    _run(
        _plan_command(
            spec_runner,
            bench,
            spec,
            descriptors,
            block_under_test,
            operating_point_desc,
            out_file,
            inputs_file,
            tests,
        )
    )
    return out_file.read_bytes(), inputs_file.read_bytes()


def _test_selected_tests(args: argparse.Namespace, rf: Runfiles, tmp: Path) -> None:
    """`spec_runner plan`'s `--test` plans the tests that it names alone, as
    a report names them, `test_<name>`, and refuses one that the spec
    doesn't have, naming its tests, as `ledare.spec._runner`'s constructor
    does (a sweep's `tests`)."""
    given = (
        _rlocation(rf, args.spec_runner),
        _rlocation(rf, args.geom_bench),
        _rlocation(rf, args.spec),
        _rlocation(rf, args.descriptors),
        _rlocation(rf, args.block_under_test),
        _rlocation(rf, args.operating_point_desc),
    )
    alone, _ = _plan_requests(
        *given, tmp / "alone_req.binpb", tmp / "alone_inputs.binpb", ["test_op"]
    )
    assert b"op/0/op/0" in alone, "--test=test_op planned no call of op"
    assert b"driven_op" not in alone, "--test=test_op planned driven_op's calls"
    both, _ = _plan_requests(
        *given,
        tmp / "both_req.binpb",
        tmp / "both_inputs.binpb",
        ["test_op", "test_driven_op"],
    )
    every, _ = _plan_requests(
        *given, tmp / "every_req.binpb", tmp / "every_inputs.binpb"
    )
    assert both == every, "naming every test plans as naming none"
    refused = _run(
        _plan_command(
            *given,
            tmp / "refused_req.binpb",
            tmp / "refused_inputs.binpb",
            ["test_op", "test_missing"],
        ),
        expect_ok=False,
    )
    words = "has no test test_missing: its tests are test_op, test_driven_op"
    stderr = refused.stderr.decode(errors="replace")
    assert words in stderr, f"{words!r} not in {stderr!r}"


def _test_pinned_requests(args: argparse.Namespace, rf: Runfiles, tmp: Path) -> None:
    geom_manifest = _rlocation(rf, args.geom_manifest).read_bytes()
    actual_manifest_sha = _sha256(geom_manifest)
    assert actual_manifest_sha == _EXPECTED_MANIFEST_SHA256, (
        "spec_simulations manifest SHA-256 drifted from its pinned value: "
        f"expected {_EXPECTED_MANIFEST_SHA256}, got {actual_manifest_sha}"
    )

    spec_runner = _rlocation(rf, args.spec_runner)
    geom_bench = _rlocation(rf, args.geom_bench)
    spec = _rlocation(rf, args.spec)
    descriptors = _rlocation(rf, args.descriptors)
    block = _rlocation(rf, args.block_under_test)
    op_desc = _rlocation(rf, args.operating_point_desc)

    geom_req, geom_inputs = _plan_requests(
        spec_runner,
        geom_bench,
        spec,
        descriptors,
        block,
        op_desc,
        tmp / "geom_req.binpb",
        tmp / "geom_inputs.binpb",
    )
    actual_req_sha = _sha256(geom_req)
    assert actual_req_sha == _EXPECTED_OPERATING_POINT_REQUESTS_SHA256, (
        "planned operating_point requests SHA-256 drifted from verified pre-Step-9 baseline: "
        f"expected {_EXPECTED_OPERATING_POINT_REQUESTS_SHA256}, got {actual_req_sha}"
    )
    # Verify both `op` (on `operating`) and `driven_op` (on `driven`) are
    # present in the pinned requests, while the full `driver(dut())` chain
    # (`XDRV`) lives in compile inputs rather than in `Requests`, and the PDK
    # in neither: its compile program reads its descriptor of its own.
    assert b"op/0/op/0" in geom_req and b"VIN" in geom_req, (
        "planned requests did not include operating-fixture call"
    )
    assert b"driven_op/0/driven_op/0" in geom_req and b"VA" in geom_req, (
        "planned requests did not include driven-fixture call"
    )
    assert b"XDRV" not in geom_req, "planned requests leaked full fixture instance XDRV"
    assert b"sky130A" not in geom_req, "planned requests leaked PDK descriptor"
    assert b"XDRV" in geom_inputs, (
        "planned compile inputs did not include the driver(dut()) chain XDRV"
    )
    assert b"sky130A" not in geom_inputs, "planned compile inputs leaked PDK descriptor"


def _test_hooks_invariance(args: argparse.Namespace, rf: Runfiles, tmp: Path) -> None:
    hooks_spec = _rlocation(rf, args.hooks_spec)
    base_data_path = _rlocation(rf, args.geom_data_spec)
    geom_hooks_spec = _rlocation(rf, args.geom_hooks_spec).read_bytes()
    actual_hooks_sha = _sha256(geom_hooks_spec)
    assert actual_hooks_sha == _EXPECTED_HOOKS_SPEC_SHA256, (
        "hooks_spec SHA-256 drifted from verified pre-Step-9 baseline: "
        f"expected {_EXPECTED_HOOKS_SPEC_SHA256}, got {actual_hooks_sha}"
    )

    base_data = data_spec_pb2.DataSpec()
    base_data.ParseFromString(base_data_path.read_bytes())

    def run_hooks(bench_text: str, tag: str) -> bytes:
        modified = data_spec_pb2.DataSpec()
        modified.CopyFrom(base_data)
        modified.bench = bench_text
        in_path = tmp / f"hooks_in_{tag}.binpb"
        out_path = tmp / f"hooks_out_{tag}.binpb"
        in_path.write_bytes(modified.SerializeToString())
        _run([str(hooks_spec), f"--data={in_path}", f"--out={out_path}"])
        return out_path.read_bytes()

    baseline = run_hooks(base_data.bench, "base")
    assert baseline == geom_hooks_spec, (
        "hooks_spec output differs from build target inv_geom_verification_hooks_spec"
    )

    # Moving coordinates, flipping/turning, rerouting wire tracks, reordering
    # labels, and changing docs must leave hooks_spec byte-identical.
    moved_bench = (
        base_data.bench.replace("(18, 12)", "(30, 20)")
        .replace("at = (4, 6)", "at = (2, 8), flip = True, turn = 180")
        .replace("y(12)", "x(14), y(16)")
        .replace('side = "right"', 'side = "bottom"')
        .replace(
            '        label(net("vdd"), at = term("VDD.p")),\n        label(net("vdd"), at = port("DUT.vdd")),',
            '        label(net("vdd"), at = port("DUT.vdd")),\n        label(net("vdd"), at = term("VDD.p")),',
        )
    )
    assert moved_bench != base_data.bench
    moved_hooks = run_hooks(moved_bench, "moved")
    assert moved_hooks == baseline, (
        "hooks_spec changed on coordinate/wire/label-order edit"
    )

    # Changing actual connectivity must change hooks_spec output.
    rewired_bench = base_data.bench.replace(
        'wire(net("asource"),', 'wire(net("drive_in"),'
    )
    rewired_bench = rewired_bench.replace(
        'label(net("asource"),', 'label(net("drive_in"),'
    )
    rewired_hooks = run_hooks(rewired_bench, "rewired")
    assert rewired_hooks != baseline, "hooks_spec failed to detect connectivity change"


def _test_legacy_ascii_refused(
    args: argparse.Namespace, rf: Runfiles, tmp: Path
) -> None:
    geom_bench = _rlocation(rf, args.geom_bench)
    spec_fmt = _rlocation(rf, args.spec_fmt)
    bench_scenes = _rlocation(rf, args.bench_scenes)
    spec_runner = _rlocation(rf, args.spec_runner)
    circuit = _rlocation(rf, args.circuit)
    symbol = _rlocation(rf, args.symbol)
    spec = _rlocation(rf, args.spec)
    descriptors = _rlocation(rf, args.descriptors)
    block = _rlocation(rf, args.block_under_test)
    op_desc = _rlocation(rf, args.operating_point_desc)

    legacy = geom_bench.read_text().replace(
        '    ground = net("vss"),\n',
        '    drawing = "",\n    ground = net("vss"),\n',
        1,
    )
    assert 'drawing = ""' in legacy
    legacy_path = tmp / "legacy_drawing.bench"
    legacy_path.write_text(legacy)

    fmt_res = _run(
        [str(spec_fmt), "--name=legacy_drawing.bench"],
        input_bytes=legacy.encode(),
        expect_ok=False,
    )
    assert "fixture has no keyword drawing" in fmt_res.stderr.decode()

    scenes_res = _run(
        [
            str(bench_scenes),
            f"--bench={legacy_path}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={tmp / 'legacy_scenes'}",
            "--name=legacy_drawing.bench",
        ],
        expect_ok=False,
    )
    assert "fixture has no keyword drawing" in scenes_res.stderr.decode()
    assert not (tmp / "legacy_scenes").exists()

    plan_res = _run(
        [
            str(spec_runner),
            "plan",
            f"--bench={legacy_path}",
            f"--spec={spec}",
            f"--descriptors={descriptors}",
            "--parameters-type=ledare.tests.bench_geometry_test.InvParameters",
            "--requirements-type=ledare.NoRequirements",
            f"--block={block}",
            "--stages=1",
            f"--type=operating_point={op_desc}",
            f"--requests=operating_point={tmp / 'legacy_req.binpb'}",
            f"--inputs=operating_point={tmp / 'legacy_inputs.binpb'}",
        ],
        expect_ok=False,
    )
    assert "fixture has no keyword drawing" in plan_res.stderr.decode()


def _test_cli_tools(args: argparse.Namespace, rf: Runfiles, tmp: Path) -> None:
    geom_bench = _rlocation(rf, args.geom_bench)
    circuit = _rlocation(rf, args.circuit)
    symbol = _rlocation(rf, args.symbol)
    spec_fmt = _rlocation(rf, args.spec_fmt)
    bench_places = _rlocation(rf, args.bench_places)
    bench_shift = _rlocation(rf, args.bench_shift)
    bench_scenes = _rlocation(rf, args.bench_scenes)
    bench_render = _rlocation(rf, args.bench_render)

    # 1. spec_fmt idempotence on inv_geom.bench -> bench_scenes pass.
    geom_bytes = geom_bench.read_bytes()
    fmt_out = _run(
        [str(spec_fmt), "--name=inv_geom.bench"], input_bytes=geom_bytes
    ).stdout
    assert fmt_out == geom_bytes, "inv_geom.bench is not canonical for spec_fmt"
    valid_scenes = tmp / "geom_scenes"
    _run(
        [
            str(bench_scenes),
            f"--bench={geom_bench}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={valid_scenes}",
        ]
    )
    assert sorted(os.listdir(valid_scenes)) == [
        "driven.scene.binpb",
        "operating.scene.binpb",
    ]

    # 2. bench_places on valid geometry bench & on a bench with a broken wire.
    places_out = _run(
        [
            str(bench_places),
            f"--bench={geom_bench}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
        ]
    ).stdout.decode()
    assert "fixture operating (ground vss)" in places_out
    assert "fixture driven (ground vss)" in places_out
    assert "XDRV (instance 4×" in places_out
    assert "wire out:" in places_out

    broken_wire = tmp / "broken_wire.bench"
    broken_wire.write_text(
        geom_bench.read_text().replace(
            'wire(net("y"), [port("DUT.y"), term("LF.a")])',
            'wire(net("y"), [port("DUT.y"), y(99), term("LF.a")])',
        )
    )
    places_broken = _run(
        [
            str(bench_places),
            f"--bench={broken_wire}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            "--fixture=operating",
        ]
    ).stdout.decode()
    assert "fixture operating (ground vss)" in places_broken
    assert "wire y: ERROR:" in places_broken

    # 3. bench_shift on one fixture only -> spec_fmt -> bench_scenes pass.
    shifted_text = _run(
        [
            str(bench_shift),
            f"--bench={geom_bench}",
            "--fixture=operating",
            "--axis=x",
            "--from=18",
            "--by=4",
        ]
    ).stdout.decode()
    shifted = tmp / "shifted.bench"
    shifted.write_text(shifted_text)
    assert '"DUT": dut(at = (22, 12))' in shifted_text
    assert '"CL": capacitor(q("10 fF"), at = (52, 18))' in shifted_text
    assert 'label(net("out"), at = (52, 12), side = "right")' in shifted_text
    # `driven` fixture was not selected so its DUT stayed at (32, 12).
    assert '"DUT": dut(at = (32, 12))' in shifted_text
    fmt_shifted = _run(
        [str(spec_fmt), "--name=shifted.bench"], input_bytes=shifted_text.encode()
    ).stdout.decode()
    assert fmt_shifted == shifted_text
    _run(
        [
            str(bench_scenes),
            f"--bench={shifted}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={tmp / 'shifted_scenes'}",
        ]
    )

    # 4. bench_scenes on a bench with no fixtures produces an empty dir, and
    #    bench_render refuses it cleanly.
    empty_bench = tmp / "empty.bench"
    empty_bench.write_text("bench(\n    measurements = {},\n)\n")
    empty_scenes_dir = tmp / "empty_scenes"
    _run(
        [
            str(bench_scenes),
            f"--bench={empty_bench}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={empty_scenes_dir}",
        ]
    )
    assert os.listdir(empty_scenes_dir) == []
    render_fail = _run(
        [
            str(bench_render),
            f"--scenes-dir={empty_scenes_dir}",
            f"--out-dir={tmp / 'empty_bench_render'}",
        ],
        expect_ok=False,
    )
    assert "no fixture scenes" in render_fail.stderr.decode()
    assert not (tmp / "empty_bench_render").exists()

    # 5. bench_scenes refuses overlapping elements with file:line:col diagnostics
    #    and writes no output files on failure — even when the first fixture
    #    (`operating`) is valid and the second fixture (`driven`) fails.
    overlap_bench = tmp / "overlap.bench"
    overlap_text = geom_bench.read_text()
    driven_vdd = (
        '        "XDRV": driver(dut(), at = (18, 12)),\n'
        '        "VDD": vsource(condition().vdd, at = (4, 6)),'
    )
    assert driven_vdd in overlap_text
    overlap_bench.write_text(
        overlap_text.replace(
            driven_vdd,
            '        "XDRV": driver(dut(), at = (18, 12)),\n'
            '        "VDD": vsource(condition().vdd, at = (32, 12)),',
            1,
        )
    )
    overlap_dir = tmp / "overlap_scenes"
    overlap_res = _run(
        [
            str(bench_scenes),
            f"--bench={overlap_bench}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={overlap_dir}",
            "--name=overlap.bench",
        ],
        expect_ok=False,
    )
    stderr = overlap_res.stderr.decode()
    assert "overlap.bench:" in stderr, (
        f"expected file:line:col diagnostic, got:\n{stderr}"
    )
    assert "overlap or stand too close" in stderr, (
        f"expected overlap diagnostic, got:\n{stderr}"
    )
    assert not overlap_dir.exists(), (
        "failing bench_scenes must not create/populate --out-dir"
    )

    # 6. bench_scenes refuses case-only net collisions (`vdd` vs `VDD`).
    clash_bench = tmp / "clash.bench"
    clash_bench.write_text(
        geom_bench.read_text().replace(
            'label(net("vdd"), at = port("DUT.vdd"))',
            'label(net("VDD"), at = port("DUT.vdd"))',
            1,
        )
    )
    clash_res = _run(
        [
            str(bench_scenes),
            f"--bench={clash_bench}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={tmp / 'clash_scenes'}",
            "--name=clash.bench",
        ],
        expect_ok=False,
    )
    assert "differ only in case" in clash_res.stderr.decode()
    assert not (tmp / "clash_scenes").exists()

    # 7. One valid scene + one corrupt or zero-byte empty scene -> bench_render
    #    fails and leaves --out-dir uncreated.
    mixed_scenes = tmp / "mixed_scenes"
    mixed_scenes.mkdir()
    (mixed_scenes / "a_good.scene.binpb").write_bytes(
        (valid_scenes / "operating.scene.binpb").read_bytes()
    )
    (mixed_scenes / "z_bad.scene.binpb").write_bytes(b"\xff\xff\xff\xff")
    partial_render_dir = tmp / "partial_render"
    bad_render = _run(
        [
            str(bench_render),
            f"--scenes-dir={mixed_scenes}",
            f"--out-dir={partial_render_dir}",
        ],
        expect_ok=False,
    )
    assert "invalid Scene proto" in bad_render.stderr.decode()
    assert not partial_render_dir.exists(), (
        "failing bench_render must not create or write --out-dir"
    )

    empty_mixed_scenes = tmp / "empty_mixed_scenes"
    empty_mixed_scenes.mkdir()
    (empty_mixed_scenes / "a_good.scene.binpb").write_bytes(
        (valid_scenes / "operating.scene.binpb").read_bytes()
    )
    (empty_mixed_scenes / "z_empty.scene.binpb").write_bytes(b"")
    empty_render_dir = tmp / "empty_render"
    empty_render = _run(
        [
            str(bench_render),
            f"--scenes-dir={empty_mixed_scenes}",
            f"--out-dir={empty_render_dir}",
        ],
        expect_ok=False,
    )
    assert "empty scene" in empty_render.stderr.decode()
    assert not empty_render_dir.exists(), (
        "bench_render on zero-byte Scene must not create or write --out-dir"
    )


def _test_renders_and_goldens(args: argparse.Namespace, rf: Runfiles) -> None:
    inv_render_dir = _rlocation(rf, args.inv_render_dir)
    plain_render_dir = _rlocation(rf, args.plain_render_dir)

    assert sorted(os.listdir(inv_render_dir)) == [
        "driven.png",
        "driven.svg",
        "operating.png",
        "operating.svg",
    ]
    assert sorted(os.listdir(plain_render_dir)) == [
        "operating.png",
        "operating.svg",
    ]

    checks: list[tuple[Path, Path, Path]] = [
        (
            inv_render_dir / "operating.svg",
            inv_render_dir / "operating.png",
            _rlocation(rf, args.golden_operating_svg),
        ),
        (
            inv_render_dir / "driven.svg",
            inv_render_dir / "driven.png",
            _rlocation(rf, args.golden_driven_svg),
        ),
        (
            plain_render_dir / "operating.svg",
            plain_render_dir / "operating.png",
            _rlocation(rf, args.golden_plain_svg),
        ),
    ]
    for svg_path, png_path, golden_path in checks:
        png_bytes = png_path.read_bytes()
        assert png_bytes.startswith(_PNG_MAGIC), f"{png_path} is not a valid PNG"
        assert len(png_bytes) > 1024, (
            f"{png_path} PNG unexpectedly tiny ({len(png_bytes)} B)"
        )
        actual_svg = svg_path.read_text()
        expected_svg = golden_path.read_text()
        assert actual_svg == expected_svg, (
            f"rendered SVG {svg_path.name} differs from golden {golden_path.name}"
        )


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--geom-bench", required=True)
    parser.add_argument("--spec", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--circuit", required=True)
    parser.add_argument("--symbol", required=True)
    parser.add_argument("--block-under-test", required=True)
    parser.add_argument("--geom-manifest", required=True)
    parser.add_argument("--geom-data-spec", required=True)
    parser.add_argument("--geom-hooks-spec", required=True)
    parser.add_argument("--operating-point-desc", required=True)
    parser.add_argument("--spec-runner", required=True)
    parser.add_argument("--hooks-spec", required=True)
    parser.add_argument("--spec-fmt", required=True)
    parser.add_argument("--bench-places", required=True)
    parser.add_argument("--bench-shift", required=True)
    parser.add_argument("--bench-scenes", required=True)
    parser.add_argument("--bench-render", required=True)
    parser.add_argument("--inv-render-dir", required=True)
    parser.add_argument("--plain-render-dir", required=True)
    parser.add_argument("--golden-operating-svg", required=True)
    parser.add_argument("--golden-driven-svg", required=True)
    parser.add_argument("--golden-plain-svg", required=True)
    args = parser.parse_args(argv)

    rf = Runfiles.Create()
    assert rf is not None
    with tempfile.TemporaryDirectory() as tmp_str:
        tmp = Path(tmp_str)
        _test_pinned_requests(args, rf, tmp)
        _test_selected_tests(args, rf, tmp)
        _test_hooks_invariance(args, rf, tmp)
        _test_legacy_ascii_refused(args, rf, tmp)
        _test_cli_tools(args, rf, tmp)
        _test_renders_and_goldens(args, rf)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
