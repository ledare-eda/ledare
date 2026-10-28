"""Analysis tests of what a block's `name` returns: LedareBlockInfo, and its code."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("@rules_python//python:py_info.bzl", "PyInfo")
load(":block_info.bzl", "LedareBlockInfo")

def _short_paths(files):
    return {pdk: file.short_path for pdk, file in files.items()}

def _block_info_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareBlockInfo]
    asserts.equals(env, ctx.attr.block, info.block)
    asserts.equals(env, ctx.attr.children, {field: child.block for field, child in info.children.items()})
    for field, child in info.children.items():
        asserts.equals(env, info.processes, [pdk for pdk in info.processes if pdk in child.parameters_files], "%s's child %s has parameters on each of its processes" % (info.block, field))
    asserts.equals(env, ctx.attr.generator, info.generator)
    asserts.equals(env, ctx.attr.spec, info.spec)
    asserts.equals(env, ctx.attr.layout or None, info.layout)
    asserts.equals(env, ctx.attr.processes, info.processes)
    asserts.equals(env, ctx.attr.parameters_files, _short_paths(info.parameters_files))
    asserts.equals(env, ctx.attr.requirements_files, _short_paths(info.requirements_files))
    asserts.equals(env, json.decode(ctx.attr.known_mismatches), info.known_mismatches)
    asserts.equals(env, json.decode(ctx.attr.known_overcurrents), info.known_overcurrents)
    asserts.equals(env, ctx.attr.no_electromigration_check or None, info.no_electromigration_check)
    asserts.equals(env, json.decode(ctx.attr.simulations), json.decode(json.encode(info.simulations)))
    asserts.equals(env, json.decode(ctx.attr.symmetry_simulations), json.decode(json.encode(info.symmetry_simulations)))
    asserts.equals(env, bool(ctx.attr.layout), info.layout_generator != None, "a block has a layout generator if it has a layout")
    asserts.true(env, info.parameters_merger != None, "every block has its parameters merger")
    asserts.true(env, info.requirements_checker != None, "every block has its requirements checker")

    # A variant's binaries are its block's.
    for field, path in ctx.attr.binaries.items():
        executable = getattr(info, field).executable.short_path
        asserts.equals(env, path, executable, "%s's %s" % (target.label, field))

    # The block's code, forwarded: what depends on `name` imports its
    # sources and those of the blocks that it uses, and gets them in its
    # runfiles, but `name` has no default files, so that `$(locations)`
    # names none of its private sources.
    sources = [file.short_path for file in target[PyInfo].transitive_sources.to_list()]
    runfiles = [file.short_path for file in target[DefaultInfo].default_runfiles.files.to_list()]
    for source in ctx.attr.sources:
        asserts.true(env, source in sources, "%s imports %s" % (target.label, source))
        asserts.true(env, source in runfiles, "%s's runfiles have %s" % (target.label, source))
    asserts.equals(env, [], target[DefaultInfo].files.to_list())

    # Nothing of the provider's reaches the runfiles: the parameter files
    # of a block reach a test only from the rules that write its
    # arguments, or from its parameters library (`name_parameters`).
    for file in info.parameters_files.values() + info.requirements_files.values():
        asserts.false(env, file.short_path in runfiles, "%s's runfiles have %s" % (target.label, file.short_path))
    return analysistest.end(env)

# Tests that `target_under_test`, a block's `name` (or `name_library`),
# returns the LedareBlockInfo that its ledare_block states, and forwards the
# block's code; or a variant's, its block's code.
block_info_test = analysistest.make(
    _block_info_test_impl,
    attrs = {
        # Dict from a field of the binaries (`layout_generator`,
        # `parameters_merger`, `requirements_checker`) to the short path of
        # its executable, which a variant's are its block's; others aren't
        # checked.
        "binaries": attr.string_dict(),
        "block": attr.string(mandatory = True),
        # Dict from a field to its child's label, for a parent.
        "children": attr.string_dict(),
        "generator": attr.string(mandatory = True),
        # A dict from process to group to rule to why, as json.encode
        # gives it.
        "known_mismatches": attr.string(default = "{}"),
        # A dict from process to net to layer to the worst ratio accepted
        # and why, as json.encode gives it.
        "known_overcurrents": attr.string(default = "{}"),
        # The layout generator, "module:function", or none.
        "layout": attr.string(),
        # Why the electromigration test checks nothing, or "" for none.
        "no_electromigration_check": attr.string(),
        "parameters_files": attr.string_dict(mandatory = True),
        "processes": attr.string_list(mandatory = True),
        "requirements_files": attr.string_dict(mandatory = True),
        # The spec checks' schedule, as json.encode gives a
        # simulation_schedule(...).
        "simulations": attr.string(mandatory = True),
        # Python sources that what depends on the block must import.
        "sources": attr.string_list(mandatory = True),
        "spec": attr.string(mandatory = True),
        # The symmetry test's schedule, as `simulations`.
        "symmetry_simulations": attr.string(mandatory = True),
    },
)
