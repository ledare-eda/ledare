# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sign-off's test fixtures' specs as data, each by the name of its spec
file in this package (`inverter_biased` of inverter_biased.spec): the class
that ledare/spec/data_spec.py makes of its hooks, as a block's checks
import a spec of data's (`spec_class`), and the reference that names it,
`ledare.spec.data_spec:<its hooks' file>`, as a program's `--spec` takes
one (`reference`). A fixture's generator or test instantiates a class on
its block, as it instantiated the Python spec's that the file replaced."""

from __future__ import annotations

from typing import Any

from ledare import runfiles as ledare_runfiles
from ledare.spec import data_spec
from ledare.spec.spec import Spec

# This package's files in the runfiles.
_PACKAGE = ledare_runfiles.own_path("ledare/signoff/fixture_specs")


def hooks_path(name: str) -> str:
    """The path in the runfiles of the hooks of the spec `name`, which its
    verification, `<name>_verification`, writes of its files (BUILD.bazel)."""
    return f"{_PACKAGE}/{name}_verification_hooks_spec.binpb"


def reference(name: str) -> str:
    """The reference of the spec `name`'s class, as a program imports a spec
    of data's class by its hooks' file."""
    return f"{data_spec.MODULE}:{hooks_path(name)}"


def spec_class(name: str) -> type[Spec[Any, Any]]:
    """The class of the spec `name`, of its hooks' file in the runfiles, the
    same class each time in a process, as a reference to it imports."""
    found: type[Spec[Any, Any]] = getattr(data_spec, hooks_path(name))
    return found
