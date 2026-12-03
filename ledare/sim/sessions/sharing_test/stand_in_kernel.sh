#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Stands in for the solver's kernel in the sharing test: writes, as its
# session's protobuf and each plot's file, what a session's cache key is
# made of, its command line, its environment and each of its inputs by its
# path and its digest, as a sandboxed or remote spawn sees them, then the
# request's content, and a nonce, which only a session that is run again
# changes.
plots=""
for argument in "$@"; do
  case $argument in
    --request=*) request=${argument#--request=} ;;
    --output=*) output=${argument#--output=} ;;
    --plot=*) plots="$plots ${argument#--plot=}" ;;
  esac
done
inputs=$(find -L . -type f ! -path "./${output%/*}/*" -exec sha256sum {} + | sort -k 2)
{
  echo "argv: $*"
  # Bazel's environment, without what the shell sets of its own.
  env | grep -Ev '^(PWD|OLDPWD|SHLVL|_)=' | sort | sed 's/^/env: /'
  printf '%s\n' "$inputs" | sed 's/^/input: /'
  echo "request: $(cat "$request")"
  echo "nonce: $(cat /proc/sys/kernel/random/uuid)"
} > "$output"
for plot in $plots; do
  cp "$output" "$plot"
done
