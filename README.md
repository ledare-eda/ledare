# mic

Analog integrated circuit design with [Ledare](ic/ledare/docs/concepts.md): a
library and workflow for designing analog blocks like software, with reviewed
code, automated tests and reusable blocks, on open source PDKs (SKY130 and
GF180MCU) and an open source toolchain.

## Layout

| Directory | Contents |
| -- | -- |
| `ic/ledare/` | The Ledare library; start with [docs/concepts.md](ic/ledare/docs/concepts.md) |
| `ic/blocks/` | Circuit blocks |
| `tools/ngspice/` | ngspice, built from source |
| `tools/magic/`, `tools/tcl/` | Magic, and the Tcl it runs in, built from source |
| `tools/conda/` | netgen, from a pinned conda package |
| `tools/pdk/` | PDKs, from pinned ciel releases |
| `tools/python/`, `tools/lint/`, `tools/format/` | Type checking, linting and formatting |
| `third_party/eda/` | The conda environment's lockfile, and tests of the tools and PDKs |

## Commands

Everything is fetched and built by Bazel; no host-installed EDA tools are used.
Linux x86-64 only.

```sh
bazel test //...                  # build, type check and test everything
bazel build --config=lint //...   # Ruff, Buildifier, Clippy, rustfmt, textproto headers
bazel run //:format.check         # check formatting
bazel run //:format               # format in place
bazel run //:requirements.update  # re-lock Python dependencies after editing requirements.in
```

Formatting covers Python (including routing pictures), Starlark, Rust, Markdown
and textprotos (`.txtpb`). Textprotos use the pinned LLVM toolchain's
clang-format in TextProto mode, with two-space indentation and an 80-column
limit. Append `-- path/to/file ...` to either formatting command to limit it to
those files or directories. Generated golden snapshots keep their entry-per-line
form and are excluded through `.gitattributes`.
