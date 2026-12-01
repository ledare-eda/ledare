# Ledare project template

Use these files to get started with Ledare in your own Bazel project. Copy the
dotfiles as well as `MODULE.bazel`, `BUILD.bazel` and `pyproject.toml`.

From your project's Git working tree:

```sh
bazel build --config=lint //...  # Python/Starlark lint, formatting, Markdown links
bazel run //:format.check        # check formatting without editing files
bazel run //:format              # format in place
```

Formatting covers `.schi`, `.stk`, `.spec`, `.bench`, `.star`, `.py`,
`BUILD.bazel`, `.bzl` and `.md` (and the Bazel module file). Append
`-- path/to/file ...` to either formatting command to select files or
directories. The commands honor Git's ignored files and formatting exclusions in
`.gitattributes`.

The lint target also checks unreferenced files across BUILD package boundaries.
It checks Python with Ruff, Starlark with Buildifier, the authored data formats
with their formatters, and local Markdown links and anchors. It runs in Bazel's
sandbox and never edits sources. `project_sources.exclude` in `MODULE.bazel`
selects files and directories to omit from that source inventory. It does not
apply Ledare's repository-specific copyright or licensing policies.

The data-format checks validate syntax and canonical formatting. Checks that
need a block's schema, parameters or PDK still belong to its build and tests.
