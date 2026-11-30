#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Checks that ngspice runs, using a resistive divider (no PDK needed).
set -eu
# Runfiles paths are relative to the starting directory.
abspath() { echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"; }
ngspice="$(abspath "$1")"
cd "$TEST_TMPDIR"
cat > divider.spice <<'SPICE'
* divider
V1 in 0 1.8
R1 in out 1k
R2 out 0 2k
.control
op
print v(out)
.endc
.end
SPICE
"$ngspice" -b divider.spice > out.txt 2>&1 || { cat out.txt; exit 1; }
grep -q 'v(out) = 1.200000e+00' out.txt || { echo "Unexpected output:"; cat out.txt; exit 1; }
echo PASS
