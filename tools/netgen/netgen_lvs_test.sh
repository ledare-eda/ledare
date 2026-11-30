#!/usr/bin/env bash
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail

# Copy, rather than symlink, the runtime to prove it needs no build/install
# location. Spaces exercise both the shell launcher and Tcl's extension load.
relocated="${TEST_TMPDIR}/relocated runfiles"
mkdir -p "${relocated}" "${TEST_TMPDIR}/bin" "${TEST_TMPDIR}/work space"
cp -RL "${TEST_SRCDIR}/." "${relocated}/"
netgen="${relocated}/${TEST_WORKSPACE}/$1"
ln -s "$(command -v bash)" "${TEST_TMPDIR}/bin/bash"
cd "${TEST_TMPDIR}/work space"
trap 'cat ./*.log ./*.out >&2' ERR

cat > reference.spice <<'SPICE'
* CMOS inverter
.subckt inv in out vdd vss
M1 out in vss vss nmos w=1u l=0.15u
M2 out in vdd vdd pmos w=2u l=0.15u
.ends inv
SPICE
cp reference.spice clean.spice
sed 's/nmos w=1u/nmos w=3u/' reference.spice > property.spice
sed 's/M1 out in/M1 in in/' reference.spice > connectivity.spice

run_netgen() {
    # Only bash is on PATH; no host Tcl, Tk, EDA binary or configure/make.
    # Deliberately wrong inherited paths must be replaced by the launcher.
    env -u DISPLAY PATH="${TEST_TMPDIR}/bin" CAD_ROOT=/invalid TCL_LIBRARY=/invalid \
        RUNFILES_DIR="${relocated}" "$netgen" "$@"
}

for case in clean property connectivity; do
    run_netgen -batch lvs "${case}.spice inv" "reference.spice inv" \
        '' "${case}.out" > "${case}.log" 2>&1 || { cat "${case}.log"; exit 1; }
    # netgen exits zero on mismatches, so inspect the report itself.
    test -s "${case}.out" || { cat "${case}.log"; exit 1; }
done
grep -q 'Netgen 1.5.330 compiled on 9d93e4169a43132985be04dcc6ec0d2b4097d937' clean.log
grep -q 'Circuits match uniquely' clean.out
! grep -q 'Property errors' clean.out
grep -q 'Property errors were found' property.out
grep -q 'Netlists do not match' connectivity.out

# Upstream's version-only command must exit without its normal startup banner.
test "$(run_netgen --version)" = '1.5.330'
test "$(run_netgen -batch --version)" = '1.5.330'

# 1.5.330 elaborates parameters passed through multiple levels of hierarchy.
# The same leaf is instantiated at two widths, and local defaults shadow the
# deliberately different global parameter. A wrong override must still fail.
cat > parameterized.spice <<'SPICE'
* Hierarchical parameter overrides
.param width=9u
.subckt leaf in out vss width=5u
M1 out in vss vss nmos w={width} l=0.15u
.ends leaf
.subckt stage in out vss width=4u
X1 in out vss leaf width={width}
.ends stage
.subckt top in out vss
X1 in mid vss stage width=1u
X2 mid out vss stage width=2u
.ends top
SPICE
cat > explicit.spice <<'SPICE'
* Equivalent circuit with explicit sizes
.subckt top in out vss
M1 mid in vss vss nmos w=1u l=0.15u
M2 out mid vss vss nmos w=2u l=0.15u
.ends top
SPICE
sed 's/stage width=2u/stage width=3u/' parameterized.spice > parameter_error.spice
for case in parameterized parameter_error; do
    run_netgen -batch lvs "${case}.spice top" 'explicit.spice top' \
        '' "${case}.out" > "${case}.log" 2>&1
    test -s "${case}.out"
done
grep -q 'Circuits match uniquely' parameterized.out
! grep -q 'Property errors' parameterized.out
grep -q 'Property errors were found' parameter_error.out

# Also exercise discovery next to the launcher, without RUNFILES_DIR, and the
# relative-argument handling used by `bazel run`.
ln -s "${relocated}" "${netgen}.runfiles"
cat > relative.tcl <<'TCL'
if {[package present Tclnetgen] ne "1.5"} {error "wrong netgen package"}
if {[package present Tcl] ne "8.6.18"} {error "wrong Tcl runtime"}
puts "relative script loaded"
TCL
cd "${relocated}/${TEST_WORKSPACE}"
env -u RUNFILES_DIR -u DISPLAY PATH="${TEST_TMPDIR}/bin" \
    BUILD_WORKING_DIRECTORY="${TEST_TMPDIR}/work space" \
    "$netgen" -batch source relative.tcl > "${TEST_TMPDIR}/relative.log" 2>&1
grep -q 'relative script loaded' "${TEST_TMPDIR}/relative.log"
echo PASS
