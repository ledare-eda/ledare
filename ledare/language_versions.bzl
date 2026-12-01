# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Language requirements shared by Ledare targets and their lint checks.

MODULE.bazel must register this Python version too; the lint build checks it.
The root project chooses the Rust compiler independently of the crate edition.
"""

visibility("public")

PYTHON_VERSION = "3.12"
RUST_EDITION = "2024"
