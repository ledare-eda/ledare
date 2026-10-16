# Coding agent instructions

## Before changing Ledare

Read [ic/ledare/docs/concepts.md](ic/ledare/docs/concepts.md) and
[ic/ledare/docs/decisions.md](ic/ledare/docs/decisions.md). Record new design
decisions in `decisions.md`, with the reason and the rejected alternatives.

## Bazel

- Use the pinned Bazel version from `.bazelversion` (via bazelisk).
- Use finite timeouts so a stalled build cannot run indefinitely.
- Trust Bazel's cache; do not force cached tests to rerun.
- `bazel test //...` builds, type checks (ty) and tests everything.

## Exploring a block's parameters

Use the block's sweep binary rather than editing its parameter files one
variant at a time: `bazel run //ic/blocks/<block>:<block>_sweep --
scratch/<sweep>.textproto` checks many variants at once, through layout,
DRC, LVS and post-layout simulation, with the spec's own tests and
conditions. See [ic/ledare/docs/sweeps.md](ic/ledare/docs/sweeps.md).

## Writing a layout

Read [ic/ledare/docs/layout.md](ic/ledare/docs/layout.md) first: transistors
are drawn from a picture of rows (`Layout.rows`), blocks of blocks with
`Layout.instance` and `Layout.connect`, resistors and capacitors with
`Layout.resistors` and `Layout.capacitor`. The `LayoutError` that `finish`
raises names the nets of a short or an open, where they are in um, and
shows the rows' description; fix the picture or the code that drew the shape
before running DRC and LVS (see "When a layout fails" in layout.md).

## Looking at a layout

Look at a block's layout when working on it: `bazel build
//ic/blocks/<block>:<block>_<pdk>_render` writes
`bazel-bin/ic/blocks/<block>/<block>_<pdk>.png` (read it as an image). The
targets are tagged `manual`, so build them by name. To zoom in, run
`bazel run //ic/ledare/layout:render -- --gds=... --pdk=... --out=scratch/x.png
--window=x1,y1,x2,y2`. See "Looking at a layout" in
[ic/ledare/docs/writing_a_block.md](ic/ledare/docs/writing_a_block.md).

## Scratch code

Throwaway code for exploring (probing a simulation, rendering a layout,
one-off sweeps) goes in `scratch/` at the top of the repository, which git
ignores. Tag its targets so that `bazel test //...` skips them and ty doesn't
check them:

```starlark
py_binary(
    name = "probe",
    srcs = ["probe.py"],
    tags = ["manual", "no-typecheck"],
    deps = ["//ic/blocks/ota"],
)
```

A block is used as `//ic/blocks/<block>`. A block that is known to fail
post-layout (`known_postlayout_failures` in its `BUILD.bazel`) can't be used
by other targets, but scratch code can use its library,
`//ic/blocks/<block>:<block>_library`.

`no-typecheck` skips the target's own sources (its dependencies are still
checked); `manual` keeps it out of `//...`, so a broken experiment doesn't
fail the build. Run it with `bazel run //scratch:probe -- ...`. Before
committing, move anything worth keeping out of `scratch/` and drop the tags.

## Linting and formatting

- `bazel build --config=lint //...` runs Ruff, Buildifier, Clippy and rustfmt.
- `bazel run //:format.check` checks formatting; `bazel run //:format` fixes it.
  Append `-- path/to/file ...` to limit either to some files.

## Conventions

- Python: every function is annotated; ty runs with warnings as errors.
- File formats are protobuf: textproto where humans read or write them, binary
  otherwise. Don't add JSON or YAML formats. A .proto file lives in the package
  of the code that owns the format, not in a shared proto directory.
- Block code (schematic generators, benches, specs) has no side effects: no
  file or network I/O, no subprocesses, no environment variables, no unseeded
  randomness. Simulation goes through the simulator the framework provides.
