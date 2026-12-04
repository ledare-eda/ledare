# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuit of alike.schi, built through the generator of the generator
file that the build writes of it, alike_generator.binpb (ledare/block.py),
which runs the drawn schematic's front end, `schi_declarations`, and the
finish, at two sizes on both PDKs: the circuit and the images of its nets
that the finish writes, as the build's two actions write them, are the
generator's package and the images that Python makes of it, and all of them
are as alike_golden.commented.txt holds them, the
package and the images as text, with the intents as the block describes
them (proposals/done/schematic_format.md, steps 3 and 4).

    alike_test --golden=PATH --spdx-header=PATH [--update]

With `--update`, run by `bazel run`, it writes the golden file into the
source tree."""

from __future__ import annotations

import argparse
import difflib
import os
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Iterator
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import block, parameters_pb2, units
from ledare.circuit import circuit_pb2, net_images, net_images_pb2
from ledare.descriptor_set import descriptor_set
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block
from ledare.tests.schi_test.alike_pb2 import AlikeParameters

# The golden file in the source tree, and the target that writes it.
SOURCE = "ledare/tests/schi_test/alike_golden.commented.txt"
TARGET = "//ledare/tests/schi_test:alike_test"

_GOLDEN: Path
_SPDX_HEADER: str

# The width of the loads, which differs between the PDKs, as each PDK has
# its own parameters: gf180mcuD's poly_high is 1 µm wide at least, and
# sky130A's is 0.35 µm wide alone.
_LOAD_WIDTH_NM = {"gf180mcuD": 1000, "sky130A": 350}


def _located(path: str) -> str:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return located


# The file's generator, of the generator file that the build writes of it
# without a block (`generator_file`, script.bzl).
alike = block.load_generator(
    _located(own_path("ledare/tests/schi_test/alike_generator.binpb"))
)


def _finished(parameters: AlikeParameters, pdk: Pdk) -> tuple[bytes, bytes]:
    """The circuit and the images of its nets that the finish writes of
    alike.schi's declarations at `parameters` on `pdk`, as the build's two
    actions write them: the front end's program, then the finish's, those
    that the generator file names, on the file's text that it holds."""
    message = AlikeParameters.DESCRIPTOR
    assert message is not None
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        script = directory / "alike.schi"
        script.write_text(alike.text, encoding="utf-8")
        descriptors = directory / "descriptors.binpb"
        descriptors.write_bytes(descriptor_set(message))
        values = directory / "parameters.binpb"
        values.write_bytes(parameters.SerializeToString(deterministic=True))
        declared = directory / "declarations.binpb"
        scene = directory / "scene.binpb"
        symbol = directory / "symbol.binpb"
        subprocess.run(
            [
                _located(alike.host),
                f"--script={script}",
                f"--name={alike.script}",
                f"--descriptors={descriptors}",
                f"--message={message.full_name}",
                f"--parameters={values}",
                f"--output={declared}",
                f"--scene={scene}",
                f"--symbol={symbol}",
            ],
            check=True,
        )
        assert scene.stat().st_size > 0
        assert symbol.stat().st_size > 0
        descriptor = directory / "pdk.binpb"
        descriptor.write_bytes(pdk.descriptor.SerializeToString(deterministic=True))
        circuit = directory / "circuit.binpb"
        images = directory / "images.binpb"
        subprocess.run(
            [
                _located(alike.finish),
                f"--declarations={declared}",
                f"--script={script}",
                f"--pdk-descriptor={descriptor}",
                f"--circuit={circuit}",
                f"--images={images}",
            ],
            check=True,
        )
        return circuit.read_bytes(), images.read_bytes()


def _size(
    w: int, l: int, fingers: int = 1, multiplier: int = 1
) -> parameters_pb2.MosfetSize:
    return parameters_pb2.MosfetSize(
        w=units.nm(w), l=units.nm(l), fingers=fingers, multiplier=multiplier
    )


def _small(pdk: str) -> AlikeParameters:
    return AlikeParameters(
        input=_size(2000, 500, fingers=2),
        input_matching=circuit_pb2.MatchGroup.PRECISE,
        bias=_size(1000, 500),
        tail_ratio=2,
        diode_width=units.nm(1000),
        diode_length=units.nm(500),
        switch=_size(2000, 500, fingers=2),
        load_width=units.nm(_LOAD_WIDTH_NM[pdk]),
        load_length=units.nm(2000),
        capacitor_side=units.nm(5000),
    )


def _large(pdk: str) -> AlikeParameters:
    """Other sizes, counts and another level than the small size's."""
    return AlikeParameters(
        input=_size(6000, 1000, fingers=3, multiplier=2),
        input_matching=circuit_pb2.MatchGroup.MODERATE,
        bias=_size(2000, 500, fingers=2, multiplier=2),
        tail_ratio=3,
        diode_width=units.nm(2000),
        diode_length=units.nm(1000),
        switch=_size(4000, 500, fingers=4, multiplier=2),
        load_width=units.nm(_LOAD_WIDTH_NM[pdk]),
        load_length=units.nm(3000),
        capacitor_side=units.nm(6000),
    )


def _cases() -> Iterator[tuple[str, AlikeParameters, Pdk]]:
    """Each case's name, `<pdk> <size>`, its parameters and its PDK."""
    for pdk_name in sorted(_LOAD_WIDTH_NM):
        pdk = pdk_testing.load(pdk_name)
        for size in (_small, _large):
            yield f"{pdk_name} {size.__name__.removeprefix('_')}", size(pdk_name), pdk


def _described(name: str, built: Block, images: bytes) -> str:
    """A case as the golden file holds it: the module's name, its intents
    as the block describes them, its package and the images of its nets,
    each as text."""
    read = net_images_pb2.NetImages.FromString(images)
    return (
        f"== {name}\n"
        f"module {built.name}\n"
        "-- intents\n"
        f"{built.describe_intents()}\n"
        "-- package\n"
        f"{text_format.MessageToString(built.package)}"
        "-- images\n"
        f"{text_format.MessageToString(read)}"
    )


def _golden_text(cases: list[str]) -> str:
    return (
        _SPDX_HEADER
        + "# The circuit that alike.schi builds through the generator file that the\n"
        "# build writes of it, at each size on each PDK, as alike_test writes it. After a\n"
        "# change that is meant to change them, update it with\n"
        f"#   bazel run {TARGET} -- --update\n" + "".join(f"\n{case}" for case in cases)
    )


def _built() -> list[str]:
    """Each case as the golden file holds it, in order."""
    described = []
    for name, parameters, pdk in _cases():
        built = alike(parameters, pdk)
        _, images = _finished(parameters, pdk)
        described.append(_described(name, built, images))
    return described


class AlikeTest(unittest.TestCase):
    def test_the_file_builds_the_schematics_package(self) -> None:
        # The generator is the file's, and runs its front end.
        self.assertEqual("ledare/tests/schi_test/alike.schi", alike.script)
        self.assertEqual(
            own_path("ledare/schematic/format/schi_declarations"), alike.host
        )
        names: set[str] = set()
        described: list[str] = []
        for name, parameters, pdk in _cases():
            with self.subTest(case=name):
                built = alike(parameters, pdk)
                self.assertTrue(built.name.startswith("alike_"), built.name)
                names.add(built.name)
                package = built.package.SerializeToString(deterministic=True)
                circuit, images = _finished(parameters, pdk)
                self.assertEqual(circuit, package)
                written = net_images.images(built.package, built.module.name)
                self.assertEqual(images, written.SerializeToString(deterministic=True))
                # The mirrored pairs map nets to their mirror images, the
                # inputs' among them, so that a wrong mapping fails rather
                # than two empty ones agreeing.
                read = net_images_pb2.NetImages.FromString(images)
                self.assertEqual(read.no_symmetry, "", read)
                self.assertIn(
                    ("inp", "inn"),
                    [(image.net, image.image) for image in read.images],
                )
                described.append(_described(name, built, images))
        # Each size on each PDK is a circuit of its own.
        self.assertEqual(len(names), 4)
        golden = _GOLDEN.read_text(encoding="utf-8")
        expected = _golden_text(described)
        if golden != expected:
            self.fail(
                f"{SOURCE} differs from what alike.schi builds:\n"
                + "".join(
                    difflib.unified_diff(
                        golden.splitlines(keepends=True),
                        expected.splitlines(keepends=True),
                        "golden",
                        "built",
                    )
                )
                + f"If the change is intended, write it with\n"
                f"  bazel run {TARGET} -- --update"
            )


def _update() -> int:
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if not workspace:
        print("--update writes into the source tree: run it with bazel run")
        return 2
    Path(workspace, SOURCE).write_text(_golden_text(_built()), encoding="utf-8")
    print(f"Wrote {SOURCE}")
    return 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--golden", required=True)
    parser.add_argument("--spdx-header", required=True)
    parser.add_argument("--update", action="store_true")
    known, rest = parser.parse_known_args()
    _GOLDEN = Path(_located(known.golden))
    _SPDX_HEADER = Path(_located(known.spdx_header)).read_text(encoding="utf-8")
    if known.update:
        sys.exit(_update())
    unittest.main(argv=[sys.argv[0], *rest])
