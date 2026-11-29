# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of `ledare.circuit.net_images.images`: net images under a module's
symmetric pairs, and `no_symmetry` where the pairs are no symmetry."""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2, net_images


def _pair_package() -> circuit_pb2.Package:
    """A differential pair whose two sides are mirror images."""
    package = circuit_pb2.Package(top="pair")
    module = package.modules.add(name="pair", kind=circuit_pb2.Module.MANUFACTURABLE)
    for port_name, direction, role in [
        ("inp", circuit_pb2.Port.INPUT, circuit_pb2.Port.SIGNAL),
        ("inn", circuit_pb2.Port.INPUT, circuit_pb2.Port.SIGNAL),
        ("outp", circuit_pb2.Port.OUTPUT, circuit_pb2.Port.SIGNAL),
        ("outn", circuit_pb2.Port.OUTPUT, circuit_pb2.Port.SIGNAL),
        ("vss", circuit_pb2.Port.INOUT, circuit_pb2.Port.GROUND),
    ]:
        module.ports.add(name=port_name, direction=direction, role=role)
    module.netlist.nets.extend(["inn", "inp", "outn", "outp", "tail", "vss"])
    for dev_name, d, g, s in [
        ("M0", "tail", "vss", "vss"),
        ("M1", "outn", "inp", "tail"),
        ("M2", "outp", "inn", "tail"),
    ]:
        dev = module.netlist.devices.add(name=dev_name)
        dev.mosfet.cell = "nfet"
        dev.mosfet.device_class = "core"
        dev.mosfet.polarity = circuit_pb2.NMOS
        dev.mosfet.finger_width_nm = 2000
        dev.mosfet.length_nm = 150
        dev.mosfet.fingers = 1
        dev.mosfet.multiplier = 1
        dev.mosfet.d = d
        dev.mosfet.g = g
        dev.mosfet.s = s
        dev.mosfet.b = "vss"
    intent = module.netlist.intents.add()
    intent.symmetry.a = "M1"
    intent.symmetry.b = "M2"
    return package


class NetImagesTest(unittest.TestCase):
    def test_the_images_of_the_nets(self) -> None:
        """The nets' images under the schematic's pairs, as
        `symmetry.partial` gives them: the pair's sides', and none of the
        nets on the axis."""
        found = net_images.images(_pair_package(), "pair")
        self.assertEqual(
            [
                ("inn", "inp"),
                ("inp", "inn"),
                ("outn", "outp"),
                ("outp", "outn"),
            ],
            [(i.net, i.image) for i in found.images],
        )
        self.assertEqual("", found.no_symmetry)

    def test_no_images_where_the_pairs_are_no_symmetry(self) -> None:
        """A package whose pairs are no symmetry has no images, and says why."""
        package = _pair_package()
        (module,) = package.modules
        (m2,) = (d for d in module.netlist.devices if d.name == "M2")
        m2.mosfet.g = "tail"
        found = net_images.images(package, "pair")
        self.assertEqual([], list(found.images))
        self.assertIn("not a symmetry", found.no_symmetry)


if __name__ == "__main__":
    unittest.main()
