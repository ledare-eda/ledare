#!/usr/bin/env bash
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Print Ledare's user-facing agent instructions (docs/agents.md) with resolved
# filesystem paths for all exported public documentation files.
#
# Supported Markdown subset for docs/agents.md (enforced by //docs:agents_md_test):
# single-line inline links `[label](path#fragment)` (optionally using `./`,
# `<...>`, percent-encoding, or a single-line title) outside top-level fenced
# code blocks (``` / ~~~) and inline code spans.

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
    found="$(LC_ALL=C awk -v k="$key" '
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
} | LC_ALL=C awk -v sentinel="$sentinel" '
BEGIN {
  in_body = 0
  stripping_spdx = 1
  in_spdx = 0
  in_fence = 0
  fence_char = ""
  fence_len = 0
  map_count = 0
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

function resolve_doc_dest(dest,    q_idx, h_idx, suffix_idx, target, suffix, decoded, norm_path) {
  if (dest == "" || index(dest, "://") > 0 || substr(dest, 1, 1) == "#") {
    return ""
  }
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
  decoded = decode_url(target)
  if (substr(decoded, 1, 1) == "/") {
    norm_path = normalize_rel_path(substr(decoded, 2))
    if (substr(norm_path, 1, 5) == "docs/") {
      norm_path = substr(norm_path, 6)
      if (norm_path in doc_map) {
        return encode_url(doc_map[norm_path]) suffix
      }
    }
    return ""
  }
  norm_path = normalize_rel_path(decoded)
  if (norm_path in doc_map) {
    return encode_url(doc_map[norm_path]) suffix
  }
  norm_path = normalize_rel_path(target)
  if (norm_path in doc_map) {
    return encode_url(doc_map[norm_path]) suffix
  }
  return ""
}

function detect_fence(line,    n, i, ch, count, rest) {
  f_kind = ""
  f_len = 0
  f_rest = ""
  n = length(line)
  i = 1
  while (i <= n && i <= 3 && substr(line, i, 1) == " ") {
    i++
  }
  if (i > n) {
    return 0
  }
  ch = substr(line, i, 1)
  if (ch != "`" && ch != "~") {
    return 0
  }
  count = 0
  while (i + count <= n && substr(line, i + count, 1) == ch) {
    count++
  }
  if (count < 3) {
    return 0
  }
  rest = substr(line, i + count)
  if (ch == "`" && index(rest, "`") > 0) {
    return 0
  }
  f_kind = ch
  f_len = count
  f_rest = rest
  return 1
}

function rewrite_links(line,    out, pos, n, ch, run, close_bt, p, bdepth, i, j, k, depth, lead, dest, after_dest, quote, end_quote, raw_inner, tail, resolved) {
  out = ""
  pos = 1
  n = length(line)
  bdepth = 0
  while (pos <= n) {
    ch = substr(line, pos, 1)
    if (ch == "\\" && pos < n) {
      out = out substr(line, pos, 2)
      pos += 2
      continue
    }
    if (ch == "`") {
      run = 0
      while (pos + run <= n && substr(line, pos + run, 1) == "`") {
        run++
      }
      close_bt = 0
      p = pos + run
      while (p <= n) {
        if (substr(line, p, 1) == "`") {
          k = 0
          while (p + k <= n && substr(line, p + k, 1) == "`") {
            k++
          }
          if (k == run) {
            close_bt = p + k - 1
            break
          }
          p += k
        } else {
          p++
        }
      }
      if (close_bt > 0) {
        out = out substr(line, pos, close_bt - pos + 1)
        pos = close_bt + 1
      } else {
        out = out substr(line, pos, run)
        pos += run
      }
      continue
    }
    if (ch == "[") {
      bdepth++
      out = out ch
      pos++
      continue
    }
    if (ch == "]" && pos < n && substr(line, pos + 1, 1) == "(") {
      if (bdepth <= 0) {
        out = out ch
        pos++
        continue
      }
      bdepth--
      out = out "]("
      pos += 2
      i = pos
      while (i <= n && (substr(line, i, 1) == " " || substr(line, i, 1) == "\t")) {
        i++
      }
      lead = substr(line, pos, i - pos)
      if (i > n) {
        continue
      }
      if (substr(line, i, 1) == "<") {
        j = i + 1
        while (j <= n && substr(line, j, 1) != ">") {
          if (substr(line, j, 1) == "\\" && j < n) {
            j += 2
          } else {
            j++
          }
        }
        if (j > n) {
          continue
        }
        dest = substr(line, i + 1, j - i - 1)
        after_dest = j + 1
      } else {
        j = i
        depth = 0
        while (j <= n) {
          ch = substr(line, j, 1)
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
        if (j == i || depth != 0) {
          continue
        }
        dest = substr(line, i, j - i)
        after_dest = j
      }
      k = after_dest
      while (k <= n && (substr(line, k, 1) == " " || substr(line, k, 1) == "\t")) {
        k++
      }
      if (k <= n && substr(line, k, 1) != ")") {
        if (k == after_dest) {
          continue
        }
        quote = substr(line, k, 1)
        if (quote == "\"" || quote == "\047" || quote == "(") {
          end_quote = (quote == "(" ? ")" : quote)
          k++
          while (k <= n && substr(line, k, 1) != end_quote) {
            if (substr(line, k, 1) == "\\" && k < n) {
              k += 2
            } else {
              k++
            }
          }
          if (k > n) {
            continue
          }
          k++
          while (k <= n && (substr(line, k, 1) == " " || substr(line, k, 1) == "\t")) {
            k++
          }
        }
      }
      if (k > n || substr(line, k, 1) != ")") {
        continue
      }
      raw_inner = substr(line, pos, k - pos)
      tail = substr(line, after_dest, k - after_dest)
      resolved = resolve_doc_dest(dest)
      if (resolved != "") {
        out = out lead resolved tail ")"
      } else {
        out = out raw_inner ")"
      }
      pos = k + 1
      continue
    }
    if (ch == "]") {
      if (bdepth > 0) {
        bdepth--
      }
      out = out ch
      pos++
      continue
    }
    out = out ch
    pos++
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
  if (in_fence) {
    if (detect_fence($0) && f_kind == fence_char && f_len >= fence_len && f_rest ~ /^[ \t]*$/) {
      in_fence = 0
    }
    body_count++
    body[body_count] = $0
    next
  }
  if (detect_fence($0)) {
    in_fence = 1
    fence_char = f_kind
    fence_len = f_len
    body_count++
    body[body_count] = $0
    next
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
