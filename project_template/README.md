# Ledare project template

Use these files to get started with Ledare in your own Bazel project. Copy this
directory's contents, including the dotfiles, to the new project's root, then
rename `my_project` in `MODULE.bazel`. Run Bazel through Bazelisk so that
`.bazelversion` selects the supported release.

`MODULE.bazel` fetches Ledare from the `main` branch of its GitHub repository
over SSH. Your GitHub SSH credentials must have access to the repository. For a
reproducible project, replace `branch = "main"` with `commit = "..."` after
choosing a revision. Ledare selects Python 3.12 for its executables and Rust
2024 for its crates; the project does not need to set either as its language
default. Ledare's protoc and Python protobuf wheel use version 35.

The host must provide a C/C++ compiler and linker. Ledare's LLVM toolchain is
registered for its own root build, so this template uses Bazel's detected host
toolchain. The optional settings in `.bazelrc` describe how to select another.

To check the public quantity API, add
`bazel_dep(name = "rules_python", version = "1.7.0")` to `MODULE.bazel` and add
a `BUILD.bazel`:

```starlark
load("@ledare//ledare:language_versions.bzl", "PYTHON_VERSION")
load("@rules_python//python:py_test.bzl", "py_test")

py_test(
    name = "smoke_test",
    size = "small",
    python_version = PYTHON_VERSION,
    srcs = ["smoke_test.py"],
    deps = ["@ledare//ledare/quantity"],
)
```

And `smoke_test.py`:

```python
import unittest

from ledare.quantity.quantity import Quantity, value_in


class SmokeTest(unittest.TestCase):
    def test_quantity(self) -> None:
        quantity = Quantity(value=2500, unit="mV")
        restored = Quantity.FromString(quantity.SerializeToString())
        self.assertEqual(value_in(restored, "V"), 2.5)


if __name__ == "__main__":
    unittest.main()
```

Run `timeout -k 60 -s INT 1800 bazel test //:smoke_test` on Linux. This
exercises Python, generated protobuf code and Ledare's native Rust extension.

The template currently supports Ledare's public APIs. Declaring blocks from
another repository is still blocked by the load visibility of
`@ledare//ledare:ledare.bzl`, which admits only Ledare's own packages. Adding
this module file does not complete that packaging work.

`bazel mod graph` currently reports an error in protobuf 35's unused Rust
extension: its `crate.from_specs()` declaration has no lockfile, which
rules_rust requires for dependency modules. Building Ledare's public APIs does
not evaluate that extension.
