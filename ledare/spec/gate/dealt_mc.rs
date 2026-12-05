// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Structural Decided 4 dealt-Monte Carlo mismatch matcher
//! (`docs/proposals/done/measurement_api.md`, Decided 4), used by
//! `//ledare/spec/gate:pool_gate_lib` (`analyze_mismatch_member`).

use std::collections::{BTreeMap, BTreeSet};

use session_buffa_proto::ledare::sim::SessionRequest;

/// Normalized dealt-Monte Carlo deck and character offsets produced by
/// [`strip_dealt_mc`] for a positively eligible mismatch member request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrippedDealt {
    pub stripped_deck: String,
    pub dealt_values_stripped: u32,
    pub normalized_shared: u32,
    pub normalized_seams: Vec<u32>,
}

/// Checks whether `val` is a valid finite decimal or scientific numeric literal
/// with no leading/trailing whitespace, no SPICE unit suffix, and no NaN/Inf.
fn is_valid_finite_numeric(val: &str) -> bool {
    !val.is_empty()
        && val
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'))
        && val.parse::<f64>().is_ok_and(f64::is_finite)
}

/// Parses `alterparam ledare_mm_<digits>=<val>`, returning `(digits, val)` for
/// any line matching `^alterparam ledare_mm_[0-9]+=(.+)$`.
fn parse_dealt_alterparam_line(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("alterparam ledare_mm_")?;
    let (digits, val) = rest.split_once('=')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || val.is_empty() {
        return None;
    }
    Some((digits, val))
}

/// Adjusts a character-counted deck offset (`shared` or a seam) by subtracting
/// the lengths of all stripped dealt-value spans preceding `off`. Refuses any
/// offset past the deck end or landing inside a stripped span.
fn adjust_char_offset(
    off: u32,
    deck_chars: usize,
    stripped_spans: &[(usize, usize)],
) -> Result<u32, String> {
    if off == 0 {
        return Ok(0);
    }
    let pos = off as usize;
    if pos > deck_chars {
        return Err(format!(
            "deck offset {off} exceeds deck character length {deck_chars}"
        ));
    }
    let mut removed = 0usize;
    for &(val_start, val_end) in stripped_spans {
        if val_start < pos && pos <= val_end {
            return Err(format!(
                "deck offset {off} lands inside stripped dealt value span {val_start}..={val_end}"
            ));
        }
        if val_end < pos {
            removed += val_end - val_start;
        }
    }
    u32::try_from(pos - removed).map_err(|_| format!("normalized offset overflow for {off}"))
}

/// Parses a canonical base-10 `u32` with no leading zeros (except `"0"`).
fn parse_canonical_u32(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if s.len() > 1 && s.starts_with('0') {
        return None;
    }
    s.parse::<u32>().ok()
}

/// Extracts the positive Monte Carlo seed set from a member `SessionRequest`'s
/// `<seed>_0.raw` analysis outputs. Returns `None` if `0_0.raw` is present or
/// no positive seed output exists.
fn parse_output_seeds(req: &SessionRequest) -> Option<BTreeSet<u32>> {
    let mut seeds = BTreeSet::new();
    for out in &req.outputs {
        if let Some(prefix) = out.name.strip_suffix("_0.raw")
            && let Some(seed) = parse_canonical_u32(prefix)
        {
            if seed == 0 {
                return None;
            }
            seeds.insert(seed);
        }
    }
    if seeds.is_empty() { None } else { Some(seeds) }
}

/// Analyzes an authenticated mismatch member `SessionRequest` for positive
/// dealt-Monte Carlo eligibility (Decided 4).
///
/// Strips ONLY the numeric values inside each seed's exact compiler-emitted
/// seeded draw block (`ledare/toolbox/ngspice/compile/deck.rs`), identified
/// by structure rather than parameter name alone:
/// - a single `.control`..`.endc` block with `set filetype=binary` first,
///   `optran 1 1 1 0 0 0` second, and the first `setseed <seed>` immediately
///   after;
/// - before `.control`, exactly one `.param ledare_sign=1` immediately followed
///   by contiguous `.param ledare_mm_0=0` .. `.param ledare_mm_<N-1>=0`
///   (`N >= 1`), with no other `.param ledare_sign` or `.param ledare_mm_`
///   declarations anywhere in the deck;
/// - positive seed outputs `<seed>_0.raw` in `req.outputs` (never `0_0.raw`),
///   matching the exact set of `setseed <seed>` lines in `.control` with no
///   duplicates or extras;
/// - every `setseed <seed>` block having the exact contiguous structure:
///   `setseed <seed>`, `alterparam ledare_sign=1`,
///   `alterparam ledare_mm_0=<val_0>` .. `alterparam ledare_mm_<N-1>=<val_{N-1}>`
///   (each `<val_k>` a valid finite numeric literal), `mc_source`, followed
///   immediately by a `save ...` line.
///
/// Any other `alterparam ledare_mm_*` assignment anywhere in the deck (inside
/// `.control` or outside it) is never stripped and is compared strictly.
/// Returns `Ok(None)` when positive dealt-MC eligibility fails, and `Err(...)`
/// when a positively eligible deck carries invalid `shared`/`seams` offsets.
pub fn strip_dealt_mc(
    req: &SessionRequest,
    shared: u32,
    seams: &[u32],
) -> Result<Option<StrippedDealt>, String> {
    struct DeckLine<'a> {
        raw: &'a str,
        text: &'a str,
        has_nl: bool,
        char_start: usize,
    }

    let Some(output_seeds) = parse_output_seeds(req) else {
        return Ok(None);
    };

    let deck = req.deck.as_str();
    let mut lines: Vec<DeckLine<'_>> = Vec::new();
    let mut char_pos = 0usize;
    for raw in deck.split_inclusive('\n') {
        let (text, has_nl) = match raw.strip_suffix('\n') {
            Some(stripped) => (stripped, true),
            None => (raw, false),
        };
        let line_chars = text.chars().count();
        lines.push(DeckLine {
            raw,
            text,
            has_nl,
            char_start: char_pos,
        });
        char_pos += line_chars + usize::from(has_nl);
    }
    let deck_chars = char_pos;

    let mut control_idx: Option<usize> = None;
    let mut endc_idx: Option<usize> = None;
    for (idx, dl) in lines.iter().enumerate() {
        if dl.text == ".control" {
            if control_idx.is_some() {
                return Ok(None);
            }
            control_idx = Some(idx);
        } else if dl.text == ".endc" {
            if endc_idx.is_some() {
                return Ok(None);
            }
            endc_idx = Some(idx);
        }
    }
    let (Some(control_idx), Some(endc_idx)) = (control_idx, endc_idx) else {
        return Ok(None);
    };
    if control_idx >= endc_idx {
        return Ok(None);
    }

    // Locate the contiguous `.param ledare_sign=1` + `.param ledare_mm_0..N-1=0`
    // declaration block before `.control`, refusing duplicates or stray `.param`
    // declarations anywhere in the deck.
    let mut sign_idx: Option<usize> = None;
    for (idx, dl) in lines.iter().enumerate() {
        if dl.text == ".param ledare_sign=1" {
            if idx >= control_idx || sign_idx.is_some() {
                return Ok(None);
            }
            sign_idx = Some(idx);
        } else if dl.text.starts_with(".param ledare_sign") {
            return Ok(None);
        }
    }
    let Some(sign_idx) = sign_idx else {
        return Ok(None);
    };

    let mut declared_count = 0usize;
    while sign_idx + 1 + declared_count < control_idx {
        let expected = format!(".param ledare_mm_{declared_count}=0");
        if lines[sign_idx + 1 + declared_count].text == expected {
            declared_count += 1;
        } else {
            break;
        }
    }
    if declared_count == 0 {
        return Ok(None);
    }
    let decl_start = sign_idx + 1;
    let decl_end = decl_start + declared_count;
    for (idx, dl) in lines.iter().enumerate() {
        if (idx < decl_start || idx >= decl_end) && dl.text.starts_with(".param ledare_mm_") {
            return Ok(None);
        }
    }

    // Match compiler-emitted seeded draw blocks inside `.control`..`.endc`.
    let control = &lines[control_idx + 1..endc_idx];
    if control.len() < 3
        || control[0].text != "set filetype=binary"
        || control[1].text != "optran 1 1 1 0 0 0"
        || !control[2].text.starts_with("setseed ")
    {
        return Ok(None);
    }

    let mut seen_draw_seeds: BTreeSet<u32> = BTreeSet::new();
    let mut strip_line_prefixes: BTreeMap<usize, usize> = BTreeMap::new();
    let mut i = 2usize;
    while i < control.len() {
        let Some(raw_seed) = control[i].text.strip_prefix("setseed ") else {
            i += 1;
            continue;
        };
        let Some(seed) = parse_canonical_u32(raw_seed) else {
            return Ok(None);
        };
        if seed == 0 || !output_seeds.contains(&seed) || !seen_draw_seeds.insert(seed) {
            return Ok(None);
        }
        // Exact seeded draw block:
        //   control[i]                 == "setseed <seed>"
        //   control[i + 1]             == "alterparam ledare_sign=1"
        //   control[i + 2 + k]         == "alterparam ledare_mm_<k>=<val_k>" (k = 0..N)
        //   control[i + 2 + N]         == "mc_source"
        //   control[i + 3 + N]         starts with "save "
        if i + 3 + declared_count >= control.len()
            || control[i + 1].text != "alterparam ledare_sign=1"
            || control[i + 2 + declared_count].text != "mc_source"
            || !control[i + 3 + declared_count].text.starts_with("save ")
        {
            return Ok(None);
        }
        for k in 0..declared_count {
            let line_text = control[i + 2 + k].text;
            let Some((digits, val)) = parse_dealt_alterparam_line(line_text) else {
                return Ok(None);
            };
            if parse_canonical_u32(digits) != Some(k as u32) || !is_valid_finite_numeric(val) {
                return Ok(None);
            }
            let global_idx = control_idx + 1 + i + 2 + k;
            let prefix_len = "alterparam ledare_mm_".len() + digits.len() + 1;
            strip_line_prefixes.insert(global_idx, prefix_len);
        }
        i += 3 + declared_count;
    }

    if seen_draw_seeds != output_seeds || strip_line_prefixes.is_empty() {
        return Ok(None);
    }

    let mut stripped_spans: Vec<(usize, usize)> = Vec::with_capacity(strip_line_prefixes.len());
    let mut stripped_deck = String::with_capacity(deck.len());
    for (global_idx, dl) in lines.iter().enumerate() {
        if let Some(&prefix_len) = strip_line_prefixes.get(&global_idx) {
            let val = &dl.text[prefix_len..];
            let val_start = dl.char_start + prefix_len;
            let val_end = val_start + val.chars().count();
            stripped_spans.push((val_start, val_end));
            stripped_deck.push_str(&dl.text[..prefix_len]);
            if dl.has_nl {
                stripped_deck.push('\n');
            }
        } else {
            stripped_deck.push_str(dl.raw);
        }
    }

    if shared == 0 && !seams.is_empty() {
        return Err(format!("has shared=0 with non-empty seams {seams:?}"));
    }
    let normalized_shared = adjust_char_offset(shared, deck_chars, &stripped_spans)
        .map_err(|err| format!("shared: {err}"))?;
    let mut normalized_seams = Vec::with_capacity(seams.len());
    for &seam in seams {
        normalized_seams.push(
            adjust_char_offset(seam, deck_chars, &stripped_spans)
                .map_err(|err| format!("seam {seam}: {err}"))?,
        );
    }
    let dealt_values_stripped = u32::try_from(stripped_spans.len())
        .map_err(|_| "dealt value count overflow".to_string())?;

    Ok(Some(StrippedDealt {
        stripped_deck,
        dealt_values_stripped,
        normalized_shared,
        normalized_seams,
    }))
}
