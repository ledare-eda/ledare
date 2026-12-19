# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The build of a block whose schematic is a file: a script,
`<block>.schi.star`, or a drawn schematic, `<block>.schi`.

`ledare_block(schematic = "<block>.schi.star", parameters_message = ...)`, or
`"<block>.schi"`, states it (ledare/ledare.bzl), the file's kind told by its
extension (`SCHEMATIC_KINDS`). This file holds what is the file's own: the
checks of the attributes that its BUILD file fails to load with
(`schematic_problems`); the two actions that write its circuit on a
process, its front end's and the finish's (`script_circuit_actions`); and
the action that writes its generator file (`generator_file_action`), which
a block's rule runs and `generator_file` runs without a block
(proposals/done/procedural_schematics.md, "Step 4 in detail";
proposals/done/schematic_format.md, "The build";
docs/proposals/done/symbolic_block_macros.md, "The block's description").
"""

load("//ledare:block_attributes.bzl", "written")
load("//ledare:block_info.bzl", "LedareBlockInfo", "check_process")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:runfiles.bzl", _rlocationpath = "rlocationpath")

visibility(INTERNAL)

# The kinds of a schematic of a file, by its extension: what the BUILD
# file's errors call it (`noun`, and `what` with its article); its front end,
# the program that writes a variant's declarations of it, which takes the
# scripts' host's flags and exits as it does, so that the build's action and
# a generator run either the same way; and that action's mnemonic and
# progress message. The finish is one for both
# (proposals/done/schematic_format.md, "The front end").
SCHEMATIC_KINDS = {
    ".schi": struct(
        noun = "drawn schematic",
        what = "a drawn schematic",
        front_end = Label("//ledare/schematic/format:schi_declarations"),
        mnemonic = "LedareSchiDeclarations",
        progress_message = "Reading the drawn schematic of %{label}",
    ),
    ".schi.star": struct(
        noun = "script",
        what = "a script",
        front_end = Label("//ledare/schematic/procedural:script_declarations"),
        mnemonic = "LedareScriptDeclarations",
        progress_message = "Evaluating the schematic script of %{label}",
    ),
}

# The finish, which makes the circuit of either kind's declarations.
FINISH = Label("//ledare/schematic/procedural:script_circuit")

def _schematic_basename(schematic):
    """The file's basename from a Bazel Label or label string, or None."""
    if type(schematic) == "Label":
        return schematic.name.rpartition("/")[2]
    if type(schematic) == "string":
        target = schematic.rpartition(":")[2]
        return target.rpartition("/")[2]
    return None

def schematic_kind(schematic):
    """The kind of a schematic file, by its extension.

    Args:
      schematic: The file's name, label string, or Label.

    Returns:
      Its extension that `SCHEMATIC_KINDS` knows, `.schi.star` or `.schi`,
      or None.
    """
    basename = _schematic_basename(schematic)
    if not basename:
        return None
    for extension in SCHEMATIC_KINDS:
        if basename.endswith(extension):
            return extension
    return None

def _misnamed(name, text):
    """Why a Starlark file's name of no kind of ours is no schematic.

    A script names its dialect, so that a reader, an editor or an agent
    knows which host runs it (decisions/schematics.md, "A schematic in code
    is a script, ..."): a bare `.star` says none, and `.stk.star` a
    procedural layout's.

    Args:
      name: The block's name.
      text: Its `schematic` as its BUILD file writes it (`written`), a file
        of no kind of `SCHEMATIC_KINDS`.

    Returns:
      The problem, a sentence that names the attribute, or None for a name
      of no Starlark file.
    """
    if text.endswith(".stk.star"):
        return "schematic: %s's schematic is %r, a procedural layout by its name, `.stk.star`, which is a block's `layout`; a schematic script is `<name>.schi.star`, as `schematic = \"%s.schi.star\"`" % (name, text, name)
    if text.endswith(".star"):
        return "schematic: %s's schematic is %r, but a script names its dialect, so that a reader knows which host runs it: a schematic script is `<name>.schi.star`, as `schematic = \"%s\"`" % (name, text, text.removesuffix(".star") + ".schi.star")
    return None

def schematic_stem(schematic):
    """The name of a schematic file without its extension, its module's.

    Args:
      schematic: The file's name, label string, or Label, of an extension of
        `SCHEMATIC_KINDS`.

    Returns:
      The file's basename without its extension.
    """
    basename = _schematic_basename(schematic)
    extension = schematic_kind(basename) if basename else None
    if not extension:
        fail("schematic_stem: %r is no schematic file" % (schematic,))
    return basename.removesuffix(extension)

def schematic_problems(name, schematic, parameters_message, here):
    """What is wrong with how a block's BUILD states its schematic.

    A block's schematic is a file label with its parameters message's full
    name, `parameters_message`: a drawn schematic, `schematic = "<name>.schi"`,
    or a script, `schematic = "<name>.schi.star"`, of which the block's rule
    writes its generator file, which names the parameters' class by the
    message.

    Args:
      name: The block's name.
      schematic: Its `schematic`, a Label, or None.
      parameters_message: Its `parameters_message`, or "" for none.
      here: A Label of the calling package, as the block's own, from which
        the messages write `schematic` as its BUILD file does.

    Returns:
      Each problem, a sentence that names the attribute; none where the
      attributes are well formed.
    """
    if not schematic:
        return ["schematic: %s names no schematic; state a drawn schematic, `schematic = \"%s.schi\"`, or a script, `schematic = \"%s.schi.star\"`" % (
            name,
            name,
            name,
        )]
    text = written(schematic, here)
    extension = schematic_kind(schematic)
    if not extension:
        misnamed = _misnamed(name, text)
        if misnamed:
            return [misnamed]
        return ["schematic: %s's schematic is %r, but a schematic of a file is a drawn schematic, `<name>.schi`, or a script, `<name>.schi.star`, as `schematic = \"%s.schi\"`" % (name, text, name)]
    if not parameters_message:
        return ["parameters_message: %s's schematic is %s, %r, which names no class of its parameters: state their message's full name, as `parameters_message = \"<proto package>.<message>\"`" % (name, SCHEMATIC_KINDS[extension].what, text)]
    return []

def script_circuit_actions(ctx, info, pdk, parameters, pdk_descriptor, front_ends, finish, circuit, images, bindings = None):
    """The two actions that write the circuit of a schematic file on `pdk`.

    Its front end's, the scripts' host for a script and `schi_declarations`
    for a drawn schematic (`SCHEMATIC_KINDS`), reads the file on the
    block's or variant's parameters in binary and its children's circuits,
    and writes its declarations, `name_<pdk>_declarations.binpb`; the
    finish's, `LedareScriptCircuit`, writes the circuit, the images of
    its nets, and its span-free `SchematicBindings` from them, the file,
    the PDK's descriptor and the children's circuits
    (proposals/done/procedural_schematics.md, "The actions";
    proposals/done/schematic_format.md, "The build").

    Args:
      ctx: The context of `name_<pdk>_schematic_circuit`, whose name, without
        `_schematic_circuit`, names the declarations.
      info: The block's or variant's LedareBlockInfo, whose `script` is set.
      pdk: The process.
      parameters: The File of the parameters in binary on `pdk`
        (`name_<pdk>_parameters.binpb`).
      pdk_descriptor: The File of the PDK's descriptor in binary.
      front_ends: Dict from each extension of `SCHEMATIC_KINDS` to its
        front end's FilesToRunProvider.
      finish: The finish's FilesToRunProvider, `script_circuit`.
      circuit: The File of the circuit, a binary Package.
      images: The File of the images of its nets, a binary NetImages.
      bindings: Optional pre-declared File for the span-free
        `SchematicBindings`; declared as `<stem>_bindings.binpb` if None.

    Returns:
      A struct of `declarations` (the File of the declarations), `bindings`
      (the File of the span-free `SchematicBindings`), `scene` (the File of
      the resolved `ledare.schematic.Scene` for `.schi` files, else None),
      and `symbol` (the File of the block's `ledare.schematic.Symbol` for
      both `.schi` and `.schi.star` files).
    """
    script = info.script
    extension = schematic_kind(script.file.basename)
    kind = SCHEMATIC_KINDS[extension]
    stem = ctx.label.name.removesuffix("_schematic_circuit")
    declarations = ctx.actions.declare_file(stem + "_declarations.binpb")
    if bindings == None:
        bindings = ctx.actions.declare_file(stem + "_bindings.binpb")
    children = []
    child_symbol_args = []
    child_symbol_files = []
    for field, child in sorted(info.children.items()):
        check_process(child.info, pdk)
        if pdk not in child.circuits:
            fail("%s: its child in `%s`, %s, gives no circuit on %s, which its %s reads" % (ctx.label, field, child.info.block, pdk, kind.noun))
        children.append((field, child.circuits[pdk]))
        if extension == ".schi" and pdk in child.symbols:
            child_symbol_args.append("--child-symbol=%s=%s" % (field, child.symbols[pdk].path))
            child_symbol_files.append(child.symbols[pdk])
    child_args = ["--child=%s=%s" % (field, file.path) for field, file in children]
    child_files = [file for _, file in children]
    scene = None
    symbol = ctx.actions.declare_file(stem + "_symbol.binpb")
    front_end_extra_args = ["--symbol=" + symbol.path]
    front_end_outputs = [declarations, symbol]
    if extension == ".schi":
        scene = ctx.actions.declare_file(stem + "_scene.binpb")
        front_end_extra_args = child_symbol_args + [
            "--scene=" + scene.path,
            "--symbol=" + symbol.path,
        ]
        front_end_outputs = [declarations, scene, symbol]
    ctx.actions.run(
        executable = front_ends[extension],
        arguments = [
            "--script=" + script.file.path,
            "--name=" + script.file.short_path,
            "--descriptors=" + script.descriptors.path,
            "--message=" + script.parameters_message,
            "--parameters=" + parameters.path,
        ] + child_args + ["--output=" + declarations.path] + front_end_extra_args,
        inputs = [script.file, script.descriptors, parameters] + child_files + child_symbol_files,
        outputs = front_end_outputs,
        mnemonic = kind.mnemonic,
        progress_message = kind.progress_message,
    )

    # `scene`, `symbol`, and child symbols are never inputs to `script_circuit`,
    # keeping the finish strictly circuit-only and independent of child symbols.
    # Editing `symbol(...)` still reruns the front end, `script_circuit` (which
    # reads `script.file` for diagnostics and `declarations` with its source
    # spans), and the block's generator file (which embeds `script.file`, so
    # the actions that build the schematic in Python rerun), while `circuit`
    # and `images` stay
    # byte-identical so downstream actions depending only on the circuit or net
    # images keep their cache entries.
    ctx.actions.run(
        executable = finish,
        arguments = [
            "--declarations=" + declarations.path,
            "--script=" + script.file.path,
            "--pdk-descriptor=" + pdk_descriptor.path,
        ] + child_args + [
            "--circuit=" + circuit.path,
            "--images=" + images.path,
            "--bindings=" + bindings.path,
        ],
        inputs = [declarations, script.file, pdk_descriptor] + child_files,
        outputs = [circuit, images, bindings],
        mnemonic = "LedareScriptCircuit",
        progress_message = "Finishing the schematic of %{label}",
    )
    return struct(
        bindings = bindings,
        declarations = declarations,
        scene = scene,
        symbol = symbol,
    )

def generator_package(label):
    """The package of `label` as a generator file states it.

    It is part of a generator's identity (ledare/block.py, `identity`), by
    which two blocks of one schematic file share a generator only where
    their packages are one: "//blocks/ota", or "@@<repository>//<package>"
    in another repository.

    Args:
      label: The Label of the target whose rule writes the file.

    Returns:
      The package's text.
    """
    if label.repo_name:
        return "@@%s//%s" % (label.repo_name, label.package)
    return "//" + label.package

def generator_file_action(ctx, out, script, descriptors, parameters_message, children, front_end, finish, writer):
    """The action that writes a generator file, `out`.

    A binary `ledare.SchematicGenerator` (ledare/block.proto), written by
    ledare/schematic/procedural/generator_file.rs: a flat table of the
    generator's record, the schematic file's text, its parameters message's
    full name and defining `.proto` file path, which the writer finds in
    the descriptor set, the package of `ctx`'s target and the paths in the
    runfiles of the file's front end's program and the finish's, and of its
    children's records, taken from their generator files, each once, at any
    depth. So it names no file, and the Python that reads it needs neither
    the schematic nor the descriptor set, nor the children's files
    (docs/proposals/done/symbolic_block_macros.md, "The block's description").

    Args:
      ctx: The context of the rule that writes it, whose package the file
        states (`generator_package`).
      out: The File to write, declared.
      script: The File of the schematic file, of a kind of
        `SCHEMATIC_KINDS`.
      descriptors: The File of the descriptor set of the block's protos.
      parameters_message: The full name of the parameters message.
      children: Dict from a field of the parameters to the File of the
        generator of the child that fills it in.
      front_end: The File of the schematic file's front end's program, its
        kind's in `SCHEMATIC_KINDS`, whose path in the runfiles the file
        holds.
      finish: The File of the finish's program, alike.
      writer: The FilesToRunProvider of the writer, `generator_file`.
    """
    args = ctx.actions.args()
    args.add("--script=" + script.path)
    args.add("--name=" + script.short_path)
    args.add("--package=" + generator_package(ctx.label))
    args.add("--descriptors=" + descriptors.path)
    args.add("--message=" + parameters_message)
    for field, file in sorted(children.items()):
        args.add("--child=%s=%s" % (field, file.path))
    args.add("--host=" + _rlocationpath(ctx, front_end))
    args.add("--finish=" + _rlocationpath(ctx, finish))
    args.add("--output=" + out.path)
    ctx.actions.run(
        executable = writer,
        arguments = [args],
        inputs = [script, descriptors] + [file for _, file in sorted(children.items())],
        outputs = [out],
        mnemonic = "LedareGeneratorFile",
        progress_message = "Writing the generator of the schematic of %{label}",
    )

def generator_identity_action(ctx, out, generator, writer):
    """The action that writes what a generator is one of, `out`.

    A binary `ledare.GeneratorIdentity` (ledare/block.proto), written by
    ledare/schematic/procedural/generator_file.rs (`--generator` mode) from
    the generator file `generator`: its table with each record's identity
    alone, the package of the block whose rule wrote it, its schematic
    file, its parameters message's full name and its children, each
    distinct identity once, in an order of the identities alone. Two blocks
    of a package on one file, of one message and children, as `ota` and
    `ota_low_offset`, have one in one set of bytes, and a variant its
    block's, though their generator files differ. A program that compares
    generators and reads none, as the pool's readings (`_child_arguments`
    in ledare/ledare.bzl), takes it as an input file: an edit of a
    schematic's text reruns this action, whose output stays the same, and
    none of them; and its size grows with the hierarchy's distinct
    generators, not with its places.

    Args:
      ctx: The context of the rule that writes it.
      out: The File to write, declared.
      generator: The File of the generator file (`generator_file_action`).
      writer: The FilesToRunProvider of the writer, `generator_file`.
    """
    ctx.actions.run(
        executable = writer,
        arguments = ["--generator=" + generator.path, "--output=" + out.path],
        inputs = [generator],
        outputs = [out],
        mnemonic = "LedareGeneratorIdentity",
        progress_message = "Writing the identity of the generator of %{label}",
    )

# The attributes of a rule that writes a generator file
# (`generator_file_action`) and its identity (`generator_identity_action`):
# the finish's program and the writer. A rule names the front end of its
# schematic's kind itself.
GENERATOR_FILE_ATTRS = {
    "_finish": attr.label(
        default = FINISH,
        executable = True,
        cfg = "target",
    ),
    "_generator_writer": attr.label(
        default = "//ledare/schematic/procedural:generator_file",
        executable = True,
        cfg = "exec",
    ),
}

def _generator_file_impl(ctx):
    # A variant that a sweep made is a child of its own sweep's variants
    # alone, so of no generator file of a schematic file with no block
    # (decisions/blocks.md, "A sweep's variant is placed only by its own
    # sweep's variants, ...").
    for field, child in ctx.attr.children.items():
        found = child[LedareBlockInfo]
        if found.sweep:
            fail("%s: its child `%s`, %s, is a variant that the sweep %s made, which only that sweep's own variants can place" % (ctx.label, field, found.block, found.sweep))
    script = ctx.file.script
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    generator_file_action(
        ctx,
        out = out,
        script = script,
        descriptors = ctx.file.descriptors,
        parameters_message = ctx.attr.parameters_message,
        children = {field: target[LedareBlockInfo].generator for field, target in ctx.attr.children.items()},
        front_end = ctx.executable.host,
        finish = ctx.executable._finish,
        writer = ctx.executable._generator_writer,
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# A generator file, `<name>.binpb`, of a schematic file with no block, for
# a fixture of Ledare's whose test builds the file's schematic in its
# process (ledare/tests/schi_test), or for a test that may not depend on a
# block's target, as the drawers' may not, of a block's file, whose
# generator is then the block's where it is of the block's package
# (ledare/block.py, `identity`). A block's rule writes its own (`_block` in
# ledare/ledare.bzl).
generator_file = rule(
    implementation = _generator_file_impl,
    attrs = dict(GENERATOR_FILE_ATTRS, **{
        # Dict from a field of the parameters to its child's target, a
        # block's `name`, whose generator file's records the file holds.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
        # The descriptor set of the protos of the parameters.
        "descriptors": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The file's front end, its kind's in `SCHEMATIC_KINDS`, whose path
        # in the runfiles the file holds.
        "host": attr.label(
            mandatory = True,
            executable = True,
            cfg = "target",
        ),
        # The full name of the parameters message.
        "parameters_message": attr.string(mandatory = True),
        # The schematic file, a script or a drawn schematic.
        "script": attr.label(mandatory = True, allow_single_file = list(SCHEMATIC_KINDS)),
    }),
)
