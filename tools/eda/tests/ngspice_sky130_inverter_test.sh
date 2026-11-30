#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Simulates a sky130 inverter with the PDK device models.
set -eu
# Runfiles paths are relative to the starting directory.
abspath() { echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"; }
ngspice="$(abspath "$1")"
pdk_root="$(cd "$(dirname "$2")" && pwd)"
cd "$TEST_TMPDIR"
cat > inv.spice <<SPICE
* sky130 inverter
.lib $pdk_root/sky130A/libs.tech/ngspice/sky130.lib.spice tt
XMP out in vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15
XMN out in 0 0 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15
VDD vdd 0 1.8
VIN in 0 0
.control
dc VIN 0 1.8 1.8
wrdata out.txt v(out)
.endc
.end
SPICE
"$ngspice" -b inv.spice > log.txt 2>&1 || { cat log.txt; exit 1; }
# out.txt has rows of "vin vout".
awk '
  NR == 1 && !($2 > 1.7) { print "output low for input low: " $2; bad = 1 }
  NR == 2 && !($2 < 0.1) { print "output high for input high: " $2; bad = 1 }
  END { if (NR != 2) { print "expected 2 rows, got " NR; bad = 1 } exit bad }
' out.txt || { cat log.txt out.txt; exit 1; }
echo PASS
