#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Runs sky130 DRC in Magic on a clean and on a dirty layout.
set -eu
# Runfiles paths are relative to the starting directory.
abspath() { echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"; }
magic="$(abspath "$1")"
PDK_ROOT="$(cd "$(dirname "$2")" && pwd)"
export PDK_ROOT
cd "$TEST_TMPDIR"
cat > drc.tcl <<'TCL'
proc drc_count {cell} {
    load $cell -silent
    select top cell
    drc check
    drc catchup
    set count [drc listall count total]
    if {$count == ""} { set count 0 }
    return $count
}
load clean -silent
box 0um 0um 1um 1um
paint metal1
puts "CLEAN=[drc_count clean]"
load dirty -silent
# 0.1um wide metal1 violates the 0.14um minimum width rule (met1.1).
box 0um 0um 0.1um 1um
paint metal1
puts "DIRTY=[drc_count dirty]"
# DBFlatCopyMaskHints must copy the root's hints as well as its child's.
# Adjacent hints merge into one rectangle, including when clipped by -dobox.
drc off
load hint_child -silent
box 0 0 20 20
paint metal1
property MASKHINTS_rpm 10 0 20 10
set childhint [property MASKHINTS_rpm]
load hint_top -silent
box 0 0 20 20
paint metal1
property MASKHINTS_rpm 0 0 10 10
set roothint [property MASKHINTS_rpm]
getcell hint_child
flatten hints_flat
box 5 0 15 10
set clipped [box values]
flatten -dobox hints_clipped
load hints_flat -silent
set expected [list 0 0 [lindex $childhint 2] [lindex $roothint 3]]
if {[property MASKHINTS_rpm] eq $expected} {puts "ROOT_HINTS=PASS"}
load hints_clipped -silent
if {[property MASKHINTS_rpm] eq $clipped} {puts "CLIPPED_HINTS=PASS"}
quit -noprompt
TCL
"$magic" -dnull -noconsole -rcfile "$PDK_ROOT/sky130A/libs.tech/magic/sky130A.magicrc" drc.tcl > log.txt 2>&1 || { cat log.txt; exit 1; }
grep -q '^CLEAN=0$' log.txt || { echo "Expected clean layout to pass DRC"; cat log.txt; exit 1; }
grep -q '^DIRTY=[1-9]' log.txt || { echo "Expected dirty layout to fail DRC"; cat log.txt; exit 1; }
grep -q '^ROOT_HINTS=PASS$' log.txt || { echo "Expected root and child mask hints after flatten"; cat log.txt; exit 1; }
grep -q '^CLIPPED_HINTS=PASS$' log.txt || { echo "Expected mask hints clipped to the flatten box"; cat log.txt; exit 1; }
echo PASS
