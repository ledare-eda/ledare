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

function resolve_doc_dest(dest,    q_idx, h_idx, suffix_idx, target, suffix, unesc, decoded, norm_decoded, norm_raw) {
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
  unesc = unescape_md_dest(target)
  decoded = decode_url(unesc)
  if (substr(decoded, 1, 1) == "/") {
    norm_decoded = normalize_rel_path(substr(decoded, 2))
    if (substr(norm_decoded, 1, 5) == "docs/") {
      norm_decoded = substr(norm_decoded, 6)
      if (norm_decoded in doc_map) {
        return encode_url(doc_map[norm_decoded]) suffix
      }
    }
    return ""
  }
  norm_decoded = normalize_rel_path(decoded)
  if (norm_decoded in doc_map) {
    return encode_url(doc_map[norm_decoded]) suffix
  }
  norm_raw = normalize_rel_path(target)
  if (norm_raw in doc_map) {
    return encode_url(doc_map[norm_raw]) suffix
  }
  return ""
}

function parse_dest(text, start,    n, j, ch, depth) {
  p_ok = 0
  p_dest = ""
  p_after = start
  n = length(text)
  if (start > n) {
    return 0
  }
  if (substr(text, start, 1) == "<") {
    j = start + 1
    while (j <= n) {
      ch = substr(text, j, 1)
      if (ch == "\\" && j < n) {
        j += 2
        continue
      }
      if (ch == ">") {
        p_ok = 1
        p_dest = substr(text, start + 1, j - start - 1)
        p_after = j + 1
        return 1
      }
      if (ch == "<") {
        return 0
      }
      j++
    }
    return 0
  }
  j = start
  depth = 0
  while (j <= n) {
    ch = substr(text, j, 1)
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
  if (j == start || depth != 0) {
    return 0
  }
  p_ok = 1
  p_dest = substr(text, start, j - start)
  p_after = j
  return 1
}

function strip_blockquote(line,    pos, n, spaces, rest) {
  bq_depth = 0
  pos = 1
  n = length(line)
  while (pos <= n) {
    spaces = 0
    while (pos + spaces <= n && spaces < 3 && substr(line, pos + spaces, 1) == " ") {
      spaces++
    }
    if (pos + spaces <= n && substr(line, pos + spaces, 1) == ">") {
      bq_depth++
      pos = pos + spaces + 1
      if (pos <= n && substr(line, pos, 1) == " ") {
        pos++
      }
    } else {
      break
    }
  }
  bq_prefix = substr(line, 1, pos - 1)
  bq_rest = substr(line, pos)
}

function leading_indent_cols(text,    i, n, ch, col) {
  col = 0
  n = length(text)
  for (i = 1; i <= n; i++) {
    ch = substr(text, i, 1)
    if (ch == " ") {
      col++
    } else if (ch == "\t") {
      col = col + (4 - (col % 4))
    } else {
      break
    }
  }
  return col
}

function list_item_content_indent(text,    i, n, ch, col, digits) {
  n = length(text)
  i = 1
  col = 0
  while (i <= n && col < 4 && substr(text, i, 1) == " ") {
    i++
    col++
  }
  if (col >= 4 || i > n) {
    return -1
  }
  ch = substr(text, i, 1)
  if (ch == "-" || ch == "*" || ch == "+") {
    if (i == n) {
      return col + 2
    }
    if (substr(text, i + 1, 1) == " " || substr(text, i + 1, 1) == "\t") {
      return col + 2
    }
    return -1
  }
  if (ch ~ /^[0-9]$/) {
    digits = 0
    while (i + digits <= n && digits < 9 && substr(text, i + digits, 1) ~ /^[0-9]$/) {
      digits++
    }
    if (digits > 0 && i + digits <= n) {
      ch = substr(text, i + digits, 1)
      if ((ch == "." || ch == ")") && (i + digits == n || substr(text, i + digits + 1, 1) == " " || substr(text, i + digits + 1, 1) == "\t")) {
        return col + digits + 2
      }
    }
  }
  return -1
}

function has_multiline_link_close(line_idx, init_state, init_end_quote,    idx, l, n, k, quote, end_quote, ch, state, saved_depth, saved_prefix, saved_rest) {
  # state: 0 = before title/close, 1 = inside title, 2 = after title awaiting )
  saved_depth = bq_depth
  saved_prefix = bq_prefix
  saved_rest = bq_rest
  state = init_state
  end_quote = init_end_quote
  for (idx = line_idx + 1; idx <= body_count; idx++) {
    strip_blockquote(body[idx])
    l = bq_rest
    if (l ~ /^[ \t]*$/) {
      bq_depth = saved_depth
      bq_prefix = saved_prefix
      bq_rest = saved_rest
      return 0
    }
    n = length(l)
    k = 1
    if (state == 0 || state == 2) {
      while (k <= n && (substr(l, k, 1) == " " || substr(l, k, 1) == "\t")) {
        k++
      }
      if (k > n) {
        continue
      }
      ch = substr(l, k, 1)
      if (ch == ")") {
        bq_depth = saved_depth
        bq_prefix = saved_prefix
        bq_rest = saved_rest
        return 1
      }
      if (state == 0 && (ch == "\"" || ch == "\047" || ch == "(")) {
        quote = ch
        end_quote = (quote == "(" ? ")" : quote)
        state = 1
        k++
      } else {
        bq_depth = saved_depth
        bq_prefix = saved_prefix
        bq_rest = saved_rest
        return 0
      }
    }
    while (k <= n) {
      ch = substr(l, k, 1)
      if (ch == "\\" && k < n) {
        k += 2
        continue
      }
      if (ch == end_quote) {
        k++
        while (k <= n && (substr(l, k, 1) == " " || substr(l, k, 1) == "\t")) {
          k++
        }
        if (k <= n && substr(l, k, 1) == ")") {
          bq_depth = saved_depth
          bq_prefix = saved_prefix
          bq_rest = saved_rest
          return 1
        }
        if (k > n) {
          state = 2
          break
        }
        bq_depth = saved_depth
        bq_prefix = saved_prefix
        bq_rest = saved_rest
        return 0
      }
      k++
    }
  }
  bq_depth = saved_depth
  bq_prefix = saved_prefix
  bq_rest = saved_rest
  return 0
}

function find_closing_ticks(line_idx, start_pos, tick_len,    idx, l, n, p, run, saved_depth, saved_prefix, saved_rest) {
  saved_depth = bq_depth
  saved_prefix = bq_prefix
  saved_rest = bq_rest
  for (idx = line_idx; idx <= body_count; idx++) {
    strip_blockquote(body[idx])
    l = bq_rest
    if (idx > line_idx && l ~ /^[ \t]*$/) {
      bq_depth = saved_depth
      bq_prefix = saved_prefix
      bq_rest = saved_rest
      return 0
    }
    n = length(l)
    p = (idx == line_idx ? start_pos : 1)
    while (p <= n) {
      if (substr(l, p, 1) == "`") {
        run = 0
        while (p + run <= n && substr(l, p + run, 1) == "`") {
          run++
        }
        if (run == tick_len) {
          bq_depth = saved_depth
          bq_prefix = saved_prefix
          bq_rest = saved_rest
          return 1
        }
        p += run
      } else {
        p++
      }
    }
  }
  bq_depth = saved_depth
  bq_prefix = saved_prefix
  bq_rest = saved_rest
  return 0
}

function detect_fence(line,    n, i, ch, count, rest) {
  f_kind = ""
  f_len = 0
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

function rewrite_ref_def_dest(line, start_pos,    n, i, resolved) {
  n = length(line)
  i = start_pos
  while (i <= n && (substr(line, i, 1) == " " || substr(line, i, 1) == "\t")) {
    i++
  }
  if (i > n) {
    return ""
  }
  if (!parse_dest(line, i)) {
    return ""
  }
  resolved = resolve_doc_dest(p_dest)
  if (resolved == "") {
    return ""
  }
  return substr(line, 1, i - 1) resolved substr(line, p_after)
}

function try_rewrite_ref_def(line,    n, i, j, ch, colon_pos, rest_after, rewritten) {
  ref_def_expect_next = 0
  n = length(line)
  i = 1
  while (i <= n && i <= 3 && substr(line, i, 1) == " ") {
    i++
  }
  if (i > n || substr(line, i, 1) != "[") {
    return ""
  }
  j = i + 1
  while (j <= n) {
    ch = substr(line, j, 1)
    if (ch == "\\" && j < n) {
      j += 2
      continue
    }
    if (ch == "]") {
      break
    }
    if (ch == "[") {
      return ""
    }
    j++
  }
  if (j == i + 1 || j + 1 > n || substr(line, j, 2) != "]:") {
    return ""
  }
  colon_pos = j + 2
  rest_after = substr(line, colon_pos)
  if (rest_after ~ /^[ \t]*$/) {
    ref_def_expect_next = 1
    return line
  }
  rewritten = rewrite_ref_def_dest(line, colon_pos)
  return (rewritten != "" ? rewritten : line)
}

function rewrite_inline_line(line, line_idx,    out, pos, n, ch, run, i, k, lead, quote, end_quote, found_end_quote, raw_inner, tail, resolved, rest_after) {
  out = ""
  pos = 1
  n = length(line)
  while (pos <= n) {
    if (in_code_ticks > 0) {
      if (substr(line, pos, 1) == "`") {
        run = 0
        while (pos + run <= n && substr(line, pos + run, 1) == "`") {
          run++
        }
        out = out substr(line, pos, run)
        pos += run
        if (run == in_code_ticks) {
          in_code_ticks = 0
        }
        continue
      }
      out = out substr(line, pos, 1)
      pos++
      continue
    }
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
      out = out substr(line, pos, run)
      pos += run
      if (find_closing_ticks(line_idx, pos, run)) {
        in_code_ticks = run
      }
      continue
    }
    if (ch == "[") {
      bracket_depth++
      out = out ch
      pos++
      continue
    }
    if (ch == "]" && pos < n && substr(line, pos + 1, 1) == "(") {
      if (bracket_depth <= 0) {
        out = out ch
        pos++
        continue
      }
      bracket_depth--
      out = out "]("
      pos += 2
      i = pos
      while (i <= n && (substr(line, i, 1) == " " || substr(line, i, 1) == "\t")) {
        i++
      }
      lead = substr(line, pos, i - pos)
      if (!parse_dest(line, i)) {
        continue
      }
      k = p_after
      while (k <= n && (substr(line, k, 1) == " " || substr(line, k, 1) == "\t")) {
        k++
      }
      if (k > n) {
        if (has_multiline_link_close(line_idx, 0, "")) {
          resolved = resolve_doc_dest(p_dest)
          if (resolved != "") {
            out = out lead resolved substr(line, p_after)
          } else {
            out = out substr(line, pos)
          }
          pos = n + 1
        }
        continue
      }
      if (substr(line, k, 1) != ")") {
        if (k == p_after) {
          continue
        }
        quote = substr(line, k, 1)
        if (quote == "\"" || quote == "\047" || quote == "(") {
          end_quote = (quote == "(" ? ")" : quote)
          k++
          found_end_quote = 0
          while (k <= n) {
            ch = substr(line, k, 1)
            if (ch == "\\" && k < n) {
              k += 2
              continue
            }
            if (ch == end_quote) {
              found_end_quote = 1
              k++
              break
            }
            k++
          }
          if (!found_end_quote) {
            if (has_multiline_link_close(line_idx, 1, end_quote)) {
              resolved = resolve_doc_dest(p_dest)
              if (resolved != "") {
                out = out lead resolved substr(line, p_after)
              } else {
                out = out substr(line, pos)
              }
              pos = n + 1
            }
            continue
          }
          while (k <= n && (substr(line, k, 1) == " " || substr(line, k, 1) == "\t")) {
            k++
          }
          if (k > n) {
            if (has_multiline_link_close(line_idx, 2, "")) {
              resolved = resolve_doc_dest(p_dest)
              if (resolved != "") {
                out = out lead resolved substr(line, p_after)
              } else {
                out = out substr(line, pos)
              }
              pos = n + 1
            }
            continue
          }
        }
      }
      if (k > n || substr(line, k, 1) != ")") {
        continue
      }
      raw_inner = substr(line, pos, k - pos)
      tail = substr(line, p_after, k - p_after)
      resolved = resolve_doc_dest(p_dest)
      if (resolved != "") {
        out = out lead resolved tail ")"
      } else {
        out = out raw_inner ")"
      }
      pos = k + 1
      continue
    }
    if (ch == "]") {
      if (bracket_depth > 0) {
        bracket_depth--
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
  body_count++
  body[body_count] = $0
}

END {
  while (body_count > 0 && body[body_count] ~ /^[ \t]*$/) {
    body_count--
  }
  in_fence = 0
  fence_char = ""
  fence_len = 0
  fence_bq_depth = 0
  in_indented_code = 0
  indent_bq_depth = 0
  indent_min_cols = 4
  can_start_indented = 1
  list_indent = 0
  prev_bq_depth = 0
  in_code_ticks = 0
  bracket_depth = 0
  expect_ref_dest = 0
  expect_ref_bq_depth = 0
  for (idx = 1; idx <= body_count; idx++) {
    line = body[idx]
    strip_blockquote(line)
    if (in_fence) {
      if (bq_depth < fence_bq_depth) {
        in_fence = 0
        can_start_indented = 1
      } else {
        if (bq_depth == fence_bq_depth && detect_fence(bq_rest) && f_kind == fence_char && f_len >= fence_len && f_rest ~ /^[ \t]*$/) {
          in_fence = 0
          can_start_indented = 1
        }
        print line
        prev_bq_depth = bq_depth
        continue
      }
    }
    if (bq_depth != prev_bq_depth) {
      can_start_indented = 1
      list_indent = 0
    }
    if (bq_rest ~ /^[ \t]*$/) {
      in_code_ticks = 0
      bracket_depth = 0
      expect_ref_dest = 0
      can_start_indented = 1
      print line
      prev_bq_depth = bq_depth
      continue
    }
    cols = leading_indent_cols(bq_rest)
    if (in_indented_code) {
      if (bq_depth == indent_bq_depth && cols >= indent_min_cols) {
        print line
        prev_bq_depth = bq_depth
        continue
      }
      in_indented_code = 0
    }
    if (in_code_ticks == 0 && can_start_indented && cols >= list_indent + 4) {
      in_indented_code = 1
      indent_bq_depth = bq_depth
      indent_min_cols = list_indent + 4
      bracket_depth = 0
      expect_ref_dest = 0
      print line
      prev_bq_depth = bq_depth
      continue
    }
    if (cols < list_indent) {
      list_indent = 0
    }
    if (in_code_ticks == 0 && detect_fence(bq_rest)) {
      in_fence = 1
      fence_char = f_kind
      fence_len = f_len
      fence_bq_depth = bq_depth
      bracket_depth = 0
      expect_ref_dest = 0
      can_start_indented = 0
      print line
      prev_bq_depth = bq_depth
      continue
    }
    li = list_item_content_indent(bq_rest)
    if (li >= 0) {
      list_indent = li
    }
    if (expect_ref_dest && bq_depth == expect_ref_bq_depth) {
      expect_ref_dest = 0
      rewritten_next = rewrite_ref_def_dest(bq_rest, 1)
      if (rewritten_next != "") {
        can_start_indented = 1
        print bq_prefix rewritten_next
        prev_bq_depth = bq_depth
        continue
      }
    }
    expect_ref_dest = 0
    if (in_code_ticks == 0) {
      ref_result = try_rewrite_ref_def(bq_rest)
      if (ref_result != "") {
        expect_ref_dest = ref_def_expect_next
        expect_ref_bq_depth = bq_depth
        can_start_indented = 1
        print bq_prefix ref_result
        prev_bq_depth = bq_depth
        continue
      }
    }
    if (bq_rest ~ /^[ ]{0,3}#+([ \t]|$)/) {
      can_start_indented = 1
      list_indent = 0
    } else {
      can_start_indented = 0
    }
    print bq_prefix rewrite_inline_line(bq_rest, idx)
    prev_bq_depth = bq_depth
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
