# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crates, binaries and tests in Rust of the package that calls
`circuit_crates`, which ledare/circuit's guards hold to reach nothing of
ledare/layout or ledare/signoff (//ledare/circuit:crates_test)."""

def circuit_crates():
    """The package's crates, binaries and tests in Rust above the call.

    The rules declared above it, as `existing_rules` gives them, by label.

    Returns:
      Their labels, sorted.
    """
    return sorted([
        "//%s:%s" % (native.package_name(), rule["name"])
        for rule in native.existing_rules().values()
        if rule["kind"] in ("rust_library", "rust_binary", "rust_test")
    ])
