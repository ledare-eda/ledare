# Ledare project template

Use these files to get started with Ledare in your own Bazel project.

From your project's Git working tree:

```sh
bazel build --config=lint //...  # Python/Starlark lint, formatting, Markdown links
bazel run //:format.check        # check formatting without editing files
bazel run //:format              # format in place
```

Append `-- path/to/file ...` to either formatting command to select files or
directories. The commands honor Git's ignored files and formatting exclusions in
`.gitattributes`.
