# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A compiled file's quantities held to their fields, between the file's
compilation and its readers (decisions/specs.md, "Every Quantity field of
every proto states its dimension and its kind, ...")."""

load(":internal.bzl", "INTERNAL")

visibility(INTERNAL)

# The attribute of the checker, //ledare/params:check_quantities, for a rule
# that runs `checked_quantities_action`, under the name `_check_quantities`.
CHECK_QUANTITIES = attr.label(
    default = Label("//ledare/params:check_quantities"),
    executable = True,
    cfg = "exec",
)

def checked_quantities_action(ctx, src, out, message, descriptor_sets, source):
    """Writes `out`, the bytes of `src` unchanged, where its quantities pass.

    Each quantity of `src`, a binary `message`, nested, repeated, in a map or
    an extension, has its value and its unit, of its field's kind and
    dimension (`quantity::of_dimension`), as the loader holds a block's
    parameters and requirements; else the action fails, naming `source` and
    each field, and writes nothing. A rule gives its readers `out`, so that
    none reads a file that it refused: a PDK's descriptor
    (`ledare_pdk_descriptor`, and `ledare_pdk` of one that no such target
    checked) and a verification's process gradients. A textproto is compiled
    first to a path of the target's own, which only the check reads, so that
    `out` keeps the public path and the bytes that readers read before; a
    `.binpb` given is checked into a path of the target's own, so that no
    producer's file meets `out`. The rule runs the checker of its
    `_check_quantities` (`CHECK_QUANTITIES`).

    Args:
      ctx: The rule's context.
      src: The File of the binary message, compiled or given.
      out: The File that its readers read, declared.
      message: The message's full proto name.
      descriptor_sets: A depset of FileDescriptorSet Files that hold the
        message's file and every file that it imports.
      source: What an error names the file by, its path as written.
    """
    arguments = ctx.actions.args()
    arguments.add("--message=" + message)
    arguments.add("--source=" + source)
    arguments.add_all(descriptor_sets, format_each = "--descriptor-set=%s")
    arguments.add(src)
    arguments.add(out)
    ctx.actions.run(
        executable = ctx.executable._check_quantities,
        arguments = [arguments],
        inputs = depset([src], transitive = [descriptor_sets]),
        outputs = [out],
        mnemonic = "LedareCheckQuantities",
        progress_message = "Checking the quantities of %{input}",
    )
