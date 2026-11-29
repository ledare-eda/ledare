# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The images of a module's nets under its schematic's symmetric and mirrored
pairs, as `symmetry.partial` gives them.

Stick's checks and `Layout.state` read them (`ledare/circuit/net_images.proto`,
mirrored in Rust by `ledare/circuit/images.rs`)."""

from __future__ import annotations

from ledare.circuit import circuit_pb2, net_images_pb2, symmetry


def images(package: circuit_pb2.Package, name: str) -> net_images_pb2.NetImages:
    """The images of the nets of `package`'s module `name` under its
    schematic's pairs, as `symmetry.partial` gives them and `Layout.state`
    reads them: each net whose image is another net, or none, with why, where
    the pairs are no symmetry."""
    modules = {m.name: m for m in package.modules}
    try:
        found = symmetry.partial(modules, name)
    except symmetry.SymmetryError as error:
        return net_images_pb2.NetImages(no_symmetry=str(error))
    return net_images_pb2.NetImages(
        images=[
            net_images_pb2.NetImage(net=net, image=image)
            for net, image in sorted(found.items())
            if image != net
        ]
    )
