#!/usr/bin/env bash
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Print Ledare's user-facing agent instructions with resolved filesystem paths.

set -euo pipefail

runfiles_dir=""
runfiles_manifest=""
if [[ -n "${RUNFILES_DIR:-}" && -d "${RUNFILES_DIR}" ]]; then
  runfiles_dir="${RUNFILES_DIR}"
elif [[ -d "$0.runfiles" ]]; then
  runfiles_dir="$0.runfiles"
fi

if [[ -n "${RUNFILES_MANIFEST_FILE:-}" && -f "${RUNFILES_MANIFEST_FILE}" ]]; then
  runfiles_manifest="${RUNFILES_MANIFEST_FILE}"
elif [[ -f "$0.runfiles_manifest" ]]; then
  runfiles_manifest="$0.runfiles_manifest"
elif [[ -n "$runfiles_dir" && -f "$runfiles_dir/MANIFEST" ]]; then
  runfiles_manifest="$runfiles_dir/MANIFEST"
fi

locate_runfile() {
  local key="$1"
  if [[ -n "$runfiles_dir" && -e "$runfiles_dir/$key" ]]; then
    printf '%s\n' "$runfiles_dir/$key"
    return 0
  fi
  if [[ -n "$runfiles_manifest" ]]; then
    local found
    found="$(awk -v k="$key" '
      function unescape_manifest(s,    out, i, n, ch, nxt) {
        out = ""
        n = length(s)
        i = 1
        while (i <= n) {
          ch = substr(s, i, 1)
          if (ch == "\\" && i < n) {
            nxt = substr(s, i + 1, 1)
            if (nxt == "s") {
              out = out " "
              i += 2
              continue
            } else if (nxt == "n") {
              out = out "\n"
              i += 2
              continue
            } else if (nxt == "b") {
              out = out "\\"
              i += 2
              continue
            }
          }
          out = out ch
          i++
        }
        return out
      }
      {
        line = $0
        escaped = (substr(line, 1, 1) == " ")
        if (escaped) {
          line = substr(line, 2)
        }
        sp = index(line, " ")
        if (sp == 0) {
          next
        }
        entry_key = substr(line, 1, sp - 1)
        entry_val = substr(line, sp + 1)
        if (escaped) {
          entry_key = unescape_manifest(entry_key)
          entry_val = unescape_manifest(entry_val)
        }
        if (entry_key == k) {
          print entry_val
          exit
        }
      }
    ' "$runfiles_manifest")"
    if [[ -n "$found" ]]; then
      printf '%s\n' "$found"
      return 0
    fi
  fi
  return 1
}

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
  manifest_path="$(locate_runfile "@@MANIFEST_RLOCATION@@" || true)"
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
    located="$(locate_runfile "$rloc" || true)"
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
  # Precompute ASCII byte <-> hex tables for portable URL encoding/decoding.
  for (i = 0; i < 256; i++) {
    c = sprintf("%c", i)
    upper = sprintf("%02X", i)
    lower = sprintf("%02x", i)
    hex[c] = "%" upper
    unhex[upper] = c
    unhex[lower] = c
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

function decode_url(s,    i, n, ch, code, out) {
  out = ""
  n = length(s)
  i = 1
  while (i <= n) {
    ch = substr(s, i, 1)
    if (ch == "%" && i + 2 <= n) {
      code = toupper(substr(s, i + 1, 2))
      if (code in unhex) {
        out = out unhex[code]
        i += 3
        continue
      }
    }
    out = out ch
    i++
  }
  return out
}

function normalize_rel_path(path,    parts, n, i, seg, stack, sp, out) {
  if (substr(path, 1, 1) == "/") {
    return path
  }
  n = split(path, parts, "/")
  sp = 0
  for (i = 1; i <= n; i++) {
    seg = parts[i]
    if (seg == "" || seg == ".") {
      continue
    }
    if (seg == "..") {
      if (sp > 0 && stack[sp] != "..") {
        sp--
      } else {
        sp++
        stack[sp] = ".."
      }
    } else {
      sp++
      stack[sp] = seg
    }
  }
  out = ""
  for (i = 1; i <= sp; i++) {
    out = (i == 1 ? stack[i] : out "/" stack[i])
  }
  return out
}

function unescape_md_dest(s,    i, n, ch, nxt, out) {
  out = ""
  n = length(s)
  i = 1
  while (i <= n) {
    ch = substr(s, i, 1)
    if (ch == "\\" && i < n) {
      nxt = substr(s, i + 1, 1)
      if (nxt ~ /^[!"#$%&'\''()*+,\-.\/:;<=>?@\[\\\]^_`{|}~]$/) {
        out = out nxt
        i += 2
        continue
      }
    }
    out = out ch
    i++
  }
  return out
}

function rewrite_links(line,    out, pos, open_idx, close_idx, rest, n, i, j, k, ch, depth, lead, dest, after_dest, quote, end_quote, raw_inner, tail, q_idx, h_idx, suffix_idx, target, suffix, decoded_norm, raw_norm) {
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
    n = length(rest)
    i = 1
    while (i <= n && (substr(rest, i, 1) == " " || substr(rest, i, 1) == "\t")) {
      i++
    }
    lead = substr(rest, 1, i - 1)
    if (i > n) {
      continue
    }
    if (substr(rest, i, 1) == "<") {
      j = i + 1
      while (j <= n) {
        ch = substr(rest, j, 1)
        if (ch == "\\" && j < n) {
          j += 2
          continue
        }
        if (ch == ">") {
          break
        }
        if (ch == "<") {
          j = n + 1
          break
        }
        j++
      }
      if (j > n || substr(rest, j, 1) != ">") {
        continue
      }
      dest = substr(rest, i + 1, j - i - 1)
      after_dest = j + 1
    } else {
      j = i
      depth = 0
      while (j <= n) {
        ch = substr(rest, j, 1)
        if (ch == "\\" && j < n) {
          j += 2
          continue
        }
        if (ch == " " || ch == "\t") {
          break
        }
        if (ch == "(") {
          depth++
        } else if (ch == ")") {
          if (depth == 0) {
            break
          }
          depth--
        }
        j++
      }
      dest = substr(rest, i, j - i)
      after_dest = j
    }
    k = after_dest
    while (k <= n && (substr(rest, k, 1) == " " || substr(rest, k, 1) == "\t")) {
      k++
    }
    if (k <= n && substr(rest, k, 1) != ")") {
      if (k == after_dest) {
        continue
      }
      quote = substr(rest, k, 1)
      if (quote == "\"" || quote == "\047" || quote == "(") {
        end_quote = (quote == "(" ? ")" : quote)
        k++
        while (k <= n) {
          ch = substr(rest, k, 1)
          if (ch == "\\" && k < n) {
            k += 2
            continue
          }
          if (ch == end_quote) {
            k++
            break
          }
          k++
        }
        while (k <= n && (substr(rest, k, 1) == " " || substr(rest, k, 1) == "\t")) {
          k++
        }
      }
    }
    if (k > n || substr(rest, k, 1) != ")") {
      continue
    }
    close_idx = k
    raw_inner = substr(rest, 1, close_idx - 1)
    tail = substr(rest, after_dest, close_idx - after_dest)
    if (dest != "" && index(dest, "://") == 0 && substr(dest, 1, 1) != "#" && substr(dest, 1, 1) != "/") {
      q_idx = index(dest, "?")
      h_idx = index(dest, "#")
      suffix_idx = 0
      if (q_idx > 0 && h_idx > 0) {
        suffix_idx = (q_idx < h_idx ? q_idx : h_idx)
      } else if (q_idx > 0) {
        suffix_idx = q_idx
      } else if (h_idx > 0) {
        suffix_idx = h_idx
      }
      if (suffix_idx > 0) {
        target = substr(dest, 1, suffix_idx - 1)
        suffix = substr(dest, suffix_idx)
      } else {
        target = dest
        suffix = ""
      }
      decoded_norm = normalize_rel_path(decode_url(unescape_md_dest(target)))
      raw_norm = normalize_rel_path(target)
      if (decoded_norm in doc_map) {
        out = out lead encode_url(doc_map[decoded_norm]) suffix tail ")"
      } else if (raw_norm in doc_map) {
        out = out lead encode_url(doc_map[raw_norm]) suffix tail ")"
      } else {
        out = out raw_inner ")"
      }
    } else {
      out = out raw_inner ")"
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
