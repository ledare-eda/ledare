#!/usr/bin/env bash
set -euo pipefail

launcher="${TEST_SRCDIR}/${TEST_WORKSPACE}/$1"
script="${TEST_SRCDIR}/${TEST_WORKSPACE}/$2"
env RUNFILES_DIR="${TEST_SRCDIR}" RUBYLIB=/invalid RUBYLIB_PREFIX=/invalid \
    GEM_HOME=/invalid GEM_PATH=/invalid RUBYOPT=--enable-gems \
    "$launcher" "$script"
