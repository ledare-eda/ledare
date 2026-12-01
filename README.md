<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare

Analog integrated circuit design with [Ledare](docs/concepts.md): an
agent-friendly library and workflow for designing analog blocks like software,
with reviewed code, automated tests and reusable blocks, on open source PDKs
(SKY130 and GF180MCU) and an open source toolchain. Works on Linux x86-64 and
Apple Silicon macOS.

Ledare is alpha-quality software that evolves quickly and has frequent breaking
API changes. It is not recommended for tape-out without independent
verification.

## Getting started

To start using Ledare in your own project, follow the quick-start guide in
[project_template/README.md](project_template/README.md).

## Commands

Everything is fetched and built by Bazel; no host-installed EDA tools are used.

```sh
bazel test //...                  # build, type check and test everything
bazel build --config=lint //...   # code linters, textproto headers, Markdown links
bazel run //:format.check         # check formatting
bazel run //:format               # format in place
bazel run //:requirements.update  # re-lock Python dependencies after editing requirements.in
```

Formatting covers Python, Starlark, Rust, Markdown and textprotos (`.txtpb`).
Textprotos use the pinned LLVM toolchain's clang-format in TextProto mode, with
two-space indentation and an 80-column limit. Append `-- path/to/file ...` to
either formatting command to limit it to those files or directories. Generated
golden snapshots keep their entry-per-line form and are excluded through
`.gitattributes`.

The lint build checks local Markdown links, images and heading anchors across
the source tree, including documents excluded from formatting, and verifies that
public docs under `docs/` do not link into internal documentation or repository-
internal trees (`docs/internal/`, `docs/proposals/`, `AGENTS.md`,
`framework_tests/`, `tools/`). Run just that check with
`bazel build //tools/lint:markdown_links`. Relative paths resolve from the
document; `/` starts at the repository root. Markdown fragments use GitHub-style
heading IDs (including repeated headings) or explicit HTML anchors. Fragments on
other file types belong to their viewer and are not checked. External URLs are
skipped, so the check needs no network access.
