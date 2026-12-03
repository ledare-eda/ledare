# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's own fixtures' blocks and variants, with their values in one line.

A fixture states a size or two of a transistor inline, as `parameters =
{"gf180mcuD": {"w": {"um": 0.36}}}`, which a block's or a variant's own macro
doesn't take: its values are files, and a dict reaches it through
`ledare_values` (ledare/values.bzl), which writes one. `fixture_block` and
`fixture_variant` are that, the macros as they took dicts: each process's dict
is written by a `ledare_values` of the fixture's, `values_<name>_parameters`
and `values_<name>_requirements`, over the fixture's own file there where it
has one, and a process whose dict is empty, `{}`, with no file, is one of its
`processes`. They are for Ledare's tests alone; a block states files, and
`ledare_values` where its values are composed (decisions/blocks.md, "A
.bzl file of blocks' values holds data and simple composition, ...").
"""

load("//ledare:ledare.bzl", "ledare_block", "ledare_variant")
load("//ledare:values.bzl", "ledare_values")
load("//ledare/tests:pdks.bzl", "PDKS")

visibility([
    "//framework_tests/...",
    "//ledare/tests/...",
])

def _ordered(*keyed):
    """The keys of each of `keyed`, in order, each once."""
    found = []
    for by_process in keyed:
        found += [pdk for pdk in by_process if pdk not in found]
    return found

def _files(name, kind, values, files, written):
    """Each process's file of `kind`: the fixture's own, or written.

    Args:
      name: The fixture's name.
      kind: "parameters" or "requirements".
      values: Dict from a process to its dict of values.
      files: Dict from a process to the fixture's own file there.
      written: The processes whose file `_write` writes.

    Returns:
      Dict from each process with a file, of `files` or written, to it, in
      the order of `files` and then `values`.
    """
    return {
        pdk: ":values_%s_%s_%s" % (name, kind, pdk) if pdk in written else files[pdk]
        for pdk in _ordered(files, values)
        if pdk in written or pdk in files
    }

def _write(name, kind, values, files, written, **values_args):
    """Writes the file of `kind` on each process of `written`.

    Each is its dict merged over the fixture's own file there, if it has one.

    Args:
      name: The fixture's name.
      kind: "parameters" or "requirements".
      values: Dict from a process to its dict of values.
      files: Dict from a process to the fixture's own file there.
      written: The processes whose file to write.
      **values_args: What `ledare_values` takes of the message: `message`
        and `deps` for a block's, `block` for a variant's.
    """
    if written:
        ledare_values(
            name = "values_%s_%s" % (name, kind),
            kind = kind,
            files = {pdk: files[pdk] for pdk in written if pdk in files},
            values = {pdk: json.encode(values[pdk]) for pdk in written},
            **values_args
        )

def _stated(values, everywhere):
    """The processes whose dict is written: each that states a value, or each."""
    return [pdk for pdk in values if everywhere or values[pdk]]

def _block_plan(name, parameters, parameters_files, everywhere):
    """Which of a block's processes take a written file, and its files and `processes`."""
    written = _stated(parameters, everywhere)
    files = _files(name, "parameters", parameters, parameters_files, written)
    return struct(
        written = written,
        files = files,
        processes = [pdk for pdk in _ordered(parameters_files, parameters) if pdk not in files],
    )

def _variant_plan(name, parameters, requirements, parameters_files, requirements_files, everywhere):
    """Which of a variant's processes take written files, and its files and `processes`."""
    written = _stated(parameters, everywhere)
    required = _stated(requirements, everywhere)
    files = _files(name, "parameters", parameters, parameters_files, written)
    required_files = _files(name, "requirements", requirements, requirements_files, required)
    return struct(
        written = written,
        required = required,
        files = files,
        required_files = required_files,
        processes = [
            pdk
            for pdk in _ordered(parameters_files, parameters, requirements_files, requirements)
            if pdk not in files and pdk not in required_files
        ],
    )

def fixture_block(
        name,
        parameters = {},
        requirements = {},
        parameters_files = {},
        requirements_files = {},
        parameters_message = None,
        verification = None,
        requirements_message = None,
        pdks = PDKS,
        deps = [],
        **kwargs):
    """A `ledare_block` that takes dicts of values beside its files.

    Args:
      name: The block's name.
      parameters: Dict from a process to a dict of its parameters there,
        merged over its file of `parameters_files`, or its parameters
        where it has none; `{}` without a file names the process alone.
      requirements: Dict from a process to a dict of its requirements
        there, merged over its file of `requirements_files`.
      parameters_files: As `ledare_block`'s.
      requirements_files: As `ledare_block`'s.
      parameters_message: As `ledare_block`'s, the message of `parameters`.
      verification: As `ledare_block`'s.
      requirements_message: The message of `requirements`, its
        verification's requirements message, which a BUILD file can't read
        of the verification's target; only with `requirements`.
      pdks: As `ledare_block`'s, defaulting to `//ledare/tests:pdks.bzl`'s
        `PDKS` for test fixtures.
      deps: As `ledare_block`'s, which hold the protos of both messages.
      **kwargs: The rest of `ledare_block`'s.
    """

    # A process with no file is one of `processes`, after those with one; a
    # file is written for each where that would change their order.
    order = _ordered(parameters_files, parameters)
    plan = _block_plan(name, parameters, parameters_files, False)
    if list(plan.files) + plan.processes != order:
        plan = _block_plan(name, parameters, parameters_files, True)
    written, files, processes = plan.written, plan.files, plan.processes
    _write(name, "parameters", parameters, parameters_files, written, message = parameters_message, deps = deps)
    if requirements and not verification:
        fail("%s: requirements of a block without a verification, whose message they would be" % name)
    if bool(requirements) != bool(requirements_message):
        fail("%s: `requirements_message` is the message of `requirements`, so the two come together" % name)

    # Every process of `requirements` has a file, as the block's processes
    # are those of its requirements where it has any.
    required = _stated(requirements, True)
    if required:
        _write(name, "requirements", requirements, requirements_files, required, message = requirements_message, deps = deps)
    ledare_block(
        name = name,
        pdks = pdks,
        parameters_files = files,
        requirements_files = _files(name, "requirements", requirements, requirements_files, required),
        processes = processes,
        parameters_message = parameters_message,
        verification = verification,
        deps = deps,
        **kwargs
    )

def fixture_variant(
        name,
        block,
        parameters = {},
        requirements = {},
        parameters_files = {},
        requirements_files = {},
        **kwargs):
    """A `ledare_variant` that takes dicts of values beside its files.

    Each process's dict and file are written to one overlay, which the
    variant's merge applies over its block's (`ledare_values`).

    Args:
      name: The variant's name.
      block: As `ledare_variant`'s.
      parameters: Dict from a process to a dict of the parameters that
        merge over its block's and its file's there; `{}` without a file
        keeps the process as the block has it.
      requirements: Dict from a process to a dict of requirements, as
        `parameters`.
      parameters_files: As `ledare_variant`'s.
      requirements_files: As `ledare_variant`'s.
      **kwargs: The rest of `ledare_variant`'s.
    """
    order = _ordered(parameters_files, parameters, requirements_files, requirements)
    plan = _variant_plan(name, parameters, requirements, parameters_files, requirements_files, False)
    if _ordered(plan.files, plan.required_files, plan.processes) != order:
        plan = _variant_plan(name, parameters, requirements, parameters_files, requirements_files, True)
    written, required, files, required_files, processes = plan.written, plan.required, plan.files, plan.required_files, plan.processes
    _write(name, "parameters", parameters, parameters_files, written, block = block)
    _write(name, "requirements", requirements, requirements_files, required, block = block)
    ledare_variant(
        name = name,
        block = block,
        parameters_files = files,
        requirements_files = required_files,
        processes = processes,
        **kwargs
    )
