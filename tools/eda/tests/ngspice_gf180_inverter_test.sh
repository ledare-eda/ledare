#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Simulates a gf180mcu inverter with the PDK device models. Unlike sky130,
# gf180mcu's MOSFETs are binned .models, instantiated as M devices.
set -eu
# Runfiles paths are relative to the starting directory.
abspath() { echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"; }
ngspice="$(abspath "$1")"
pdk_root="$(cd "$(dirname "$2")" && pwd)"
cd "$TEST_TMPDIR"
cat > inv.spice <<SPICE
* gf180mcu inverter
.include $pdk_root/gf180mcuD/libs.tech/ngspice/design.ngspice
.lib $pdk_root/gf180mcuD/libs.tech/ngspice/sm141064.ngspice typical
MP out in vdd vdd pfet_03v3 w=3u l=0.28u
MN out in 0 0 nfet_03v3 w=1u l=0.28u
VDD vdd 0 3.3
VIN in 0 0
.control
dc VIN 0 3.3 3.3
wrdata out.txt v(out)
.endc
.end
SPICE
"$ngspice" -b inv.spice > log.txt 2>&1 || { cat log.txt; exit 1; }
# out.txt has rows of "vin vout".
awk '
  NR == 1 && !($2 > 3.2) { print "output low for input low: " $2; bad = 1 }
  NR == 2 && !($2 < 0.1) { print "output high for input high: " $2; bad = 1 }
  END { if (NR != 2) { print "expected 2 rows, got " NR; bad = 1 } exit bad }
' out.txt || { cat log.txt out.txt; exit 1; }
echo PASS
