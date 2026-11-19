"""The circuit of alike.schi, built through a `ScriptGenerator` that runs
the drawn schematic's front end, `schi_declarations`, and the finish, is
the one that alike.py's `@schematic` builds, byte for byte, at two sizes on
both PDKs, and so are the images of its nets that the finish writes beside
it, as the build's action does, to those that the Python writes of the
`@schematic`'s (proposals/schematic_format.md, step 3)."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters_pb2, schematic_circuit, units
from ledare.circuit import circuit_pb2, net_images_pb2
from ledare.descriptor_set import descriptor_set
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.script import ScriptGenerator
from ledare.tests.schi_test import alike
from ledare.tests.schi_test.alike_pb2 import AlikeParameters

_FILE = "ledare/tests/schi_test/alike.schi"
_FRONT_END = "_main/ledare/schematic/format/schi_declarations"
_FINISH = "_main/ledare/schematic/procedural/script_circuit"

# The width of the loads, which differs between the PDKs, as each PDK has
# its own parameters: gf180mcuD's poly_high is 1 µm wide at least, and
# sky130A's is 0.35 µm wide alone.
_LOAD_WIDTH_NM = {"gf180mcuD": 1000, "sky130A": 350}


def _located(path: str) -> str:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return located


def _text() -> str:
    return Path(_located(f"_main/{_FILE}")).read_text(encoding="utf-8")


def _finished(parameters: AlikeParameters, pdk: Pdk) -> tuple[bytes, bytes]:
    """The circuit and the images of its nets that the finish writes of
    alike.schi's declarations at `parameters` on `pdk`, as the build's two
    actions write them: the front end's program, then the finish's."""
    message = AlikeParameters.DESCRIPTOR
    assert message is not None
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        script = directory / "alike.schi"
        script.write_text(_text(), encoding="utf-8")
        descriptors = directory / "descriptors.binpb"
        descriptors.write_bytes(descriptor_set(message))
        values = directory / "parameters.binpb"
        values.write_bytes(parameters.SerializeToString(deterministic=True))
        declared = directory / "declarations.binpb"
        subprocess.run(
            [
                _located(_FRONT_END),
                f"--script={script}",
                f"--name={_FILE}",
                f"--descriptors={descriptors}",
                f"--message={message.full_name}",
                f"--parameters={values}",
                f"--output={declared}",
            ],
            check=True,
        )
        descriptor = directory / "pdk.binpb"
        descriptor.write_bytes(pdk.descriptor.SerializeToString(deterministic=True))
        circuit = directory / "circuit.binpb"
        images = directory / "images.binpb"
        subprocess.run(
            [
                _located(_FINISH),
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


class AlikeTest(unittest.TestCase):
    def test_the_file_builds_the_schematics_package(self) -> None:
        drawn = ScriptGenerator(
            "alike",
            AlikeParameters,
            module="ledare.tests.schi_test.alike",
            script=_FILE,
            text=_text(),
            children={},
            host=_FRONT_END,
            finish=_FINISH,
        )
        names: set[str] = set()
        for pdk_name in sorted(_LOAD_WIDTH_NM):
            pdk = pdk_lib.load(pdk_name)
            for size in (_small, _large):
                with self.subTest(pdk=pdk_name, size=size.__name__):
                    parameters = size(pdk_name)
                    built = drawn(parameters, pdk)
                    expected = alike.alike(parameters, pdk)
                    self.assertEqual(
                        built.package.SerializeToString(deterministic=True),
                        expected.package.SerializeToString(deterministic=True),
                    )
                    self.assertEqual(
                        built.describe_intents(), expected.describe_intents()
                    )
                    self.assertTrue(built.name.startswith("alike_"), built.name)
                    names.add(built.name)
                    circuit, images = _finished(parameters, pdk)
                    self.assertEqual(
                        circuit, expected.package.SerializeToString(deterministic=True)
                    )
                    written = schematic_circuit.images(
                        expected.package, expected.module.name
                    )
                    self.assertEqual(
                        images, written.SerializeToString(deterministic=True)
                    )
                    # The mirrored pairs map nets to their mirror images,
                    # the inputs' among them, so that a wrong mapping fails
                    # rather than two empty ones agreeing.
                    read = net_images_pb2.NetImages.FromString(images)
                    self.assertEqual(read.no_symmetry, "", read)
                    self.assertIn(
                        ("inp", "inn"),
                        [(image.net, image.image) for image in read.images],
                    )
        # Each size on each PDK is a circuit of its own.
        self.assertEqual(len(names), 4)


if __name__ == "__main__":
    unittest.main()
