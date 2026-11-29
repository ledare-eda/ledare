<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: GPL-3.0-only
-->

# Fonts for schematic PNG rendering

`schematic_png` embeds the Regular and Bold fonts from the `@roboto` Bazel
repository. Bazel fetches the pinned release before compilation, so rendering
uses the same fonts on Linux, macOS and sandboxed workers.

- **Font family:** Roboto (unhinted TrueType)
- **Upstream release:**
  [googlefonts/roboto-2 v2.138](https://github.com/googlefonts/roboto-2/releases/tag/v2.138)
  (`roboto-unhinted.zip`, SHA-256
  `70f64c718510a601fbcf752aafe644314dacaeb85474dc689c89787c4a72a728`)
- **License:** Apache-2.0. The [Bazel declaration](roboto.BUILD.bazel) points to
  the `LICENSE` file in the release archive.

| File | SHA-256 |
| -- | -- |
| `Roboto-Regular.ttf` | `f3edb8058e523f5612bfd99d0745e661568ad85e1b6217bc62f786fabae624c6` |
| `Roboto-Bold.ttf` | `2ca2b3bfc2c2d43fa8f2b7227982d735fd537ecf113a4c56cc2d292bcc3106c8` |
| `LICENSE` | `c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4` |
