#!/usr/bin/env bash
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Runs the Bazel-built tclsh on a script that needs its script library: clock
# formats dates with the library's clock.tcl and time zone data.
set -euo pipefail
tclsh="$1"
export TCL_LIBRARY="$(cd "$(dirname "$2")" && pwd)"
out="$(echo 'puts "[info patchlevel] [clock format 0 -gmt 1 -format %Y-%m-%d] [zlib crc32 tcl]"' | "$tclsh")"
expected="8.6.18 1970-01-01 $(echo 'puts [zlib crc32 tcl]' | "$tclsh")"
if [ "$out" != "$expected" ] || [ "${out#8.6.18 1970-01-01 }" = "$out" ]; then
    echo "unexpected output: $out" >&2
    exit 1
fi
echo "$out"
