"""C++ that uses OR-Tools, built as OR-Tools needs, in a configuration of its
own: optimized, as C++20, which OR-Tools needs, and with `:native` set, so
that a target whose `target_compatible_with` is `NATIVE` is built there
alone, through `native_extension`, `native_test` and `native_binary`, never in the
repository's own configuration, whose C++17 OR-Tools doesn't build in. Lint's
configuration sets `:native` too, so that clang-tidy reads those targets
(.bazelrc)."""

load("@rules_rust//rust:defs.bzl", "rust_clippy_aspect")

NATIVE = select({
    Label("//third_party/ortools:native_configuration"): [],
    "//conditions:default": ["@platforms//:incompatible"],
})

def _native_impl(settings, _attr):
    return {
        "//command_line_option:compilation_mode": "opt",
        "//command_line_option:cxxopt": settings["//command_line_option:cxxopt"] + ["-std=c++20"],
        "//third_party/ortools:native": True,
    }

_native = transition(
    implementation = _native_impl,
    inputs = ["//command_line_option:cxxopt"],
    outputs = [
        "//command_line_option:compilation_mode",
        "//command_line_option:cxxopt",
        "//third_party/ortools:native",
    ],
)

def _native_extension_impl(ctx):
    files = ctx.attr.extension[0][DefaultInfo].files
    return [DefaultInfo(files = files, runfiles = ctx.runfiles(transitive_files = files))]

native_extension = rule(
    implementation = _native_extension_impl,
    doc = "A Python extension module, a `cc_binary` with `linkshared`, built in the native configuration.",
    attrs = {"extension": attr.label(cfg = _native, mandatory = True)},
)

def _linked(ctx, built):
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = built[DefaultInfo].files_to_run.executable)
    runfiles = ctx.runfiles(files = [executable]).merge(built[DefaultInfo].default_runfiles)
    return [DefaultInfo(executable = executable, runfiles = runfiles)]

def _native_test_impl(ctx):
    test = ctx.attr.test[0]
    linked = _linked(ctx, test)

    # The test's own environment (a `rust_test`'s `env`), as Bazel gives it
    # when the test runs itself.
    if RunEnvironmentInfo in test:
        linked.append(test[RunEnvironmentInfo])
    return linked

native_test = rule(
    implementation = _native_test_impl,
    doc = "A test binary, compatible with the native configuration alone, run there as a test, in its own environment.",
    test = True,
    attrs = {
        "test": attr.label(cfg = _native, mandatory = True, executable = True),
    },
)

def _native_binary_impl(ctx):
    return _linked(ctx, ctx.attr.binary[0])

native_binary = rule(
    implementation = _native_binary_impl,
    doc = "A binary, compatible with the native configuration alone, run there with `bazel run`.",
    executable = True,
    attrs = {"binary": attr.label(cfg = _native, mandatory = True, executable = True)},
)

def _native_clippy_impl(ctx):
    return [OutputGroupInfo(clippy_checks = ctx.attr.crate[0][OutputGroupInfo].clippy_checks)]

native_clippy = rule(
    implementation = _native_clippy_impl,
    doc = """Clippy's check of a Rust test or binary that links C++ using OR-Tools, built in the native configuration, as the output group `clippy_checks` that `--config=lint` builds. Lint's own configuration builds OR-Tools' C++ as C++17, which it doesn't build in, and a test's or a binary's check reads what it links; so the aspect that lint applies at the top can't check such a crate, which is `manual` for that reason.""",
    attrs = {"crate": attr.label(cfg = _native, mandatory = True, aspects = [rust_clippy_aspect])},
)
