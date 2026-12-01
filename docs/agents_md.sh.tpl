#!/usr/bin/env bash
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Print Ledare's user-facing agent instructions with resolved filesystem paths.

set -euo pipefail

# --- begin runfiles.bash initialization v3 ---
# Copy-pasted from the Bazel Bash runfiles library v3.
set -uo pipefail; set +e; f=bazel_tools/tools/bash/runfiles/runfiles.bash
# shellcheck disable=SC1090
source "${RUNFILES_DIR:-/dev/null}/$f" 2>/dev/null || \
  source "$(grep -sm1 "^$f " "${RUNFILES_MANIFEST_FILE:-/dev/null}" | cut -f2- -d' ')" 2>/dev/null || \
  source "$0.runfiles/$f" 2>/dev/null || \
  source "$(grep -sm1 "^$f " "$0.runfiles_manifest" | cut -f2- -d' ')" 2>/dev/null || \
  source "$(grep -sm1 "^$f " "$0.exe.runfiles_manifest" | cut -f2- -d' ')" 2>/dev/null || \
  { echo>&2 "ERROR: cannot find $f"; exit 1; }; f=; set -e
# --- end runfiles.bash initialization v3 ---

manifest_override=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --manifest)
      if [[ $# -lt 2 ]]; then
        echo >&2 "ERROR: --manifest requires a path argument"
        exit 2
      fi
      manifest_override="$2"
      shift 2
      ;;
    --manifest=*)
      manifest_override="${1#--manifest=}"
      shift
      ;;
    -h|--help)
      echo "Usage: agents_md [--manifest <path>]"
      exit 0
      ;;
    *)
      echo >&2 "ERROR: unexpected argument: $1"
      exit 2
      ;;
  esac
done

resolve_realpath() {
  local target="$1"
  local dir base link
  while [[ -L "$target" ]]; do
    dir="$(cd -P -- "$(dirname -- "$target")" && pwd -P)"
    link="$(readlink -- "$target")"
    if [[ "$link" == /* ]]; then
      target="$link"
    else
      target="$dir/$link"
    fi
  done
  dir="$(cd -P -- "$(dirname -- "$target")" && pwd -P)"
  base="$(basename -- "$target")"
  printf '%s/%s\n' "$dir" "$base"
}

if [[ -n "$manifest_override" ]]; then
  manifest_path="$manifest_override"
else
  manifest_path="$(rlocation "@@MANIFEST_RLOCATION@@")"
fi

if [[ -z "$manifest_path" || ! -f "$manifest_path" ]]; then
  echo >&2 "ERROR: could not locate public docs manifest"
  exit 1
fi

agents_path=""
map_lines=()
while IFS=$'\t' read -r rel rloc; do
  [[ -z "$rel" ]] && continue
  if [[ -n "$manifest_override" && "$rloc" == /* ]]; then
    located="$rloc"
  else
    located="$(rlocation "$rloc")"
  fi
  if [[ -z "$located" || ! -f "$located" ]]; then
    echo >&2 "ERROR: could not locate public doc '$rel' ($rloc)"
    exit 1
  fi
  resolved="$(resolve_realpath "$located")"
  map_lines+=("${rel}"$'\t'"${resolved}")
  if [[ "$rel" == "agents.md" ]]; then
    agents_path="$resolved"
  fi
done < "$manifest_path"

if [[ -z "$agents_path" ]]; then
  echo >&2 "ERROR: agents.md missing from public docs manifest"
  exit 1
fi

sentinel="===LEDARE_AGENTS_MD_BODY_SENTINEL==="

{
  for entry in "${map_lines[@]}"; do
    printf '%s\n' "$entry"
  done
  printf '%s\n' "$sentinel"
  cat "$agents_path"
} | awk -v sentinel="$sentinel" '
BEGIN {
  in_body = 0
  stripping_spdx = 1
  in_spdx = 0
  map_count = 0
  # Precompute ASCII byte -> hex table for portable URL percent-encoding.
  for (i = 0; i < 256; i++) {
    c = sprintf("%c", i)
    hex[c] = sprintf("%%%02X", i)
  }
}

function encode_url(path,    i, n, ch, out) {
  out = ""
  n = length(path)
  for (i = 1; i <= n; i++) {
    ch = substr(path, i, 1)
    if (ch ~ /^[A-Za-z0-9\/:._~-]$/) {
      out = out ch
    } else {
      out = out hex[ch]
    }
  }
  return out
}

function rewrite_links(line,    out, pos, open_idx, close_idx, dest, hash_idx, target, frag, replacement) {
  out = ""
  pos = 1
  while (pos <= length(line)) {
    rest = substr(line, pos)
    open_idx = index(rest, "](")
    if (open_idx == 0) {
      out = out rest
      break
    }
    out = out substr(rest, 1, open_idx + 1)
    pos = pos + open_idx + 1
    rest = substr(line, pos)
    close_idx = index(rest, ")")
    if (close_idx == 0) {
      out = out rest
      break
    }
    dest = substr(rest, 1, close_idx - 1)
    if (index(dest, "://") == 0 && substr(dest, 1, 1) != "#" && index(dest, " ") == 0) {
      hash_idx = index(dest, "#")
      if (hash_idx > 0) {
        target = substr(dest, 1, hash_idx - 1)
        frag = substr(dest, hash_idx)
      } else {
        target = dest
        frag = ""
      }
      if (target in doc_map) {
        replacement = encode_url(doc_map[target]) frag
        out = out replacement ")"
      } else {
        out = out dest ")"
      }
    } else {
      out = out dest ")"
    }
    pos = pos + close_idx
  }
  return out
}

!in_body {
  if ($0 == sentinel) {
    in_body = 1
    next
  }
  tab = index($0, "\t")
  if (tab > 0) {
    rel = substr($0, 1, tab - 1)
    abs = substr($0, tab + 1)
    doc_map[rel] = abs
    map_count++
    order[map_count] = rel
  }
  next
}

{
  if (stripping_spdx) {
    if (!in_spdx && $0 ~ /^<!--/) {
      in_spdx = 1
      if ($0 ~ /-->/) {
        in_spdx = 0
      }
      next
    }
    if (in_spdx) {
      if ($0 ~ /-->/) {
        in_spdx = 0
      }
      next
    }
    if ($0 ~ /^[ \t]*$/) {
      next
    }
    stripping_spdx = 0
  }
  body_count++
  body[body_count] = rewrite_links($0)
}

END {
  while (body_count > 0 && body[body_count] ~ /^[ \t]*$/) {
    body_count--
  }
  for (i = 1; i <= body_count; i++) {
    print body[i]
  }
  print ""
  print "## Public documentation files"
  print ""
  print "Resolved paths for the active Ledare version:"
  print ""
  for (i = 1; i <= map_count; i++) {
    rel = order[i]
    printf "- `%s`: `%s`\n", rel, doc_map[rel]
  }
}
'
