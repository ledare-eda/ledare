#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Generates an nfet with the sky130 Magic device generator, extracts it, and
# runs netgen LVS against a matching and a mismatching reference netlist.
set -eu
# Runfiles paths are relative to the starting directory.
abspath() { echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"; }
magic="$(abspath "$1")"
netgen="$(abspath "$2")"
PDK_ROOT="$(cd "$(dirname "$3")" && pwd)"
export PDK_ROOT
cd "$TEST_TMPDIR"
cat > layout.tcl <<'TCL'
load top -silent
box 0 0 0 0
magic::gencell sky130::sky130_fd_pr__nfet_01v8 M1 w 1.0 l 0.15 nf 1 guard 1
save top
extract all
ext2spice lvs
ext2spice -o layout.spice
quit -noprompt
TCL
"$magic" -dnull -noconsole -rcfile "$PDK_ROOT/sky130A/libs.tech/magic/sky130A.magicrc" layout.tcl > magic.log 2>&1 || { cat magic.log; exit 1; }
cell="$(sed -n 's/^\.subckt \(sky130_fd_pr__nfet_01v8_[A-Za-z0-9]*\) .*/\1/p' layout.spice)"
[ -n "$cell" ] || { echo "No extracted nfet cell"; cat magic.log layout.spice; exit 1; }

lvs() {
  cat > ref.spice <<SPICE
.subckt nfet B D S G
X0 D G S B sky130_fd_pr__nfet_01v8 w=$1 l=0.15
.ends
SPICE
  # netgen exits 0 even when LVS fails, so the report has to be inspected.
  "$netgen" -batch lvs "layout.spice $cell" "ref.spice nfet" \
      "$PDK_ROOT/sky130A/libs.tech/netgen/sky130A_setup.tcl" "lvs_w$1.out" > "netgen_w$1.log" 2>&1
}

lvs 1
grep -q 'Circuits match uniquely' lvs_w1.out && ! grep -q 'Property errors' lvs_w1.out \
  || { echo "Expected w=1 to match"; cat lvs_w1.out; exit 1; }
lvs 2
grep -q 'Property errors were found' lvs_w2.out \
  || { echo "Expected w=2 to have property errors"; cat lvs_w2.out; exit 1; }
echo PASS
