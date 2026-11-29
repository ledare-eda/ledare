# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's spec, built from the references and the files that a check's
action names (ledare/ledare.bzl): its spec's class, "module:Class", its
schematic generator, "module:function", its built parameters on the
process and its use's requirements there. The programs of the checks that
build a spec call it: the electromigration, hot carrier and symmetry
checks' and those of the checks that read the electromigration check's
pool (signoff/pool.py); a sweep, which merges a variant's parameters over
the block's, and the children's test, its spec's class (`spec_class`)."""

from __future__ import annotations

import argparse
from pathlib import Path
from typing import Any

from ledare import child, importing, parameters
from ledare import requirements as requirements_lib
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.spec.spec import Spec


def spec_class(reference: str, expected: str | None = None) -> type[Spec[Any, Any]]:
    """The spec's class that `reference`, "module:Class", names: a
    reference without its class fails as `importing.imported` says, with
    `expected` "Class" refused, as the children test refuses one."""
    found = importing.imported(reference, expected)
    if not (isinstance(found, type) and issubclass(found, Spec)):
        raise TypeError(f"{reference} is not a Spec")
    return found


def built(
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    *,
    generator: str,
    spec: str,
    parameters_file: str,
    requirements_file: str | None,
    spec_first: bool = False,
) -> Spec[Any, Any]:
    """The block's spec, of the class that `spec` names, with its schematic
    under test, which the schematic generator that `generator` names
    builds on `pdk` from the parameters in `parameters_file`, and which
    must be the circuit that the block's layout action drew, `package`;
    and with its use's requirements, from `requirements_file` (without one,
    as `Spec` has them when given none). A reference without its attribute
    fails as `importing.imported` says without `expected`. The generator's
    module is imported first; then its type is checked and the spec's class
    found, or, with `spec_first`, as the symmetry check has them, the
    spec's class found before the generator's type is checked, so that a
    wrong reference of each fails with the same error as it did."""
    imported = importing.imported(generator)
    if spec_first:
        made_class = spec_class(spec)
        made = child.as_generator(imported, generator)
    else:
        made = child.as_generator(imported, generator)
        made_class = spec_class(spec)
    params = parameters.read_file(
        Path(parameters_file), made.parameters_type, parameters_file
    )
    schematic = made(params, pdk)
    if schematic.package != package:
        raise ValueError(
            f"{generator} doesn't build the circuit that was laid out, "
            f"{package.top}, from {parameters_file}"
        )
    requirements = requirements_lib.read(
        made_class,
        Path(requirements_file) if requirements_file else None,
        f"{spec} on {pdk.name}",
    )
    return made_class(schematic, pdk, params, requirements=requirements)


def from_arguments(
    args: argparse.Namespace,
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    spec_first: bool = False,
) -> Spec[Any, Any] | None:
    """The block's spec (`built`, with `spec_first`), from the references
    and the files that a check's action names, `--generator`, `--spec`,
    `--parameters-file` and `--requirements-file`; None for a block
    without one, whose action names no `--spec`."""
    if not args.spec:
        return None
    return built(
        pdk,
        package,
        generator=args.generator,
        spec=args.spec,
        parameters_file=args.parameters_file,
        requirements_file=args.requirements_file,
        spec_first=spec_first,
    )
