// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 5: per-frame top-down logical Y accumulation, flipped into Y-up
//! world coordinates bottom-aligned at `y = 0`.

use std::collections::BTreeMap;

use super::tracks::TracksData;
use super::{
    CHANNEL_GAP, CHANNEL_GAP_DENSE, GROUP_PAD, GROUP_TOP_PAD, PlaceInput, ROW_H_CAP_SINGLE,
    ROW_H_CAP_UNIT, ROW_H_CELL_BOT, ROW_H_CELL_TOP, ROW_H_DIODE, ROW_H_MOS, ROW_H_MOS_DENSE,
    ROW_H_RES, ROW_H_TAP, RowKind, SOLO_H, TRACK_H, TRACK_H_DENSE, TRACK_OWNED_H,
    TRACK_OWNED_H_DENSE,
};

pub(super) struct YPlacement {
    pub(super) band_y: BTreeMap<String, (f64, f64)>,
    pub(super) row_group_y: BTreeMap<String, (f64, f64)>,
    pub(super) frame_y_bounds: BTreeMap<String, (f64, f64)>,
}

impl YPlacement {
    pub(super) fn y_in_row(&self, input: &PlaceInput<'_>, rname: &str, y_nm: f64) -> f64 {
        let (y0, y1) = self.band_y.get(rname).copied().unwrap_or((0.0, 40.0));
        let env = input
            .row_env_nm
            .get(rname)
            .copied()
            .unwrap_or([0, 0, 1000, 1000]);
        if env[3] > env[1] {
            y0 + ((y_nm - env[1] as f64) / (env[3] - env[1]) as f64) * (y1 - y0)
        } else {
            (y0 + y1) * 0.5
        }
    }
}

pub(super) fn solve(input: &PlaceInput<'_>, tracks: &TracksData) -> YPlacement {
    let PlaceInput {
        row_kinds,
        multi_frame,
        frame_order,
        row_env_nm,
        ..
    } = input;
    let multi_frame = *multi_frame;
    let TracksData {
        owned_by,
        pin_anchored_track,
        frame_stacks,
        ..
    } = tracks;
    // 5. Compute Logical Y per frame (top-down height accumulation, then flip
    //    into Y-up world coordinates bottom-aligned at y = 0!).
    let max_tracks_in_frame = frame_stacks
        .values()
        .map(|st| st.iter().filter(|(k, _)| *k == 't').count())
        .max()
        .unwrap_or(0);
    let dense_y = max_tracks_in_frame > 16;
    let track_h = if dense_y { TRACK_H_DENSE } else { TRACK_H };
    let track_owned_h = if dense_y {
        TRACK_OWNED_H_DENSE
    } else {
        TRACK_OWNED_H
    };
    let channel_gap = if dense_y {
        CHANNEL_GAP_DENSE
    } else {
        CHANNEL_GAP
    };

    let owner_of = |k: char, name: &str| -> Option<String> {
        if k == 'r' {
            return Some(name.to_owned());
        }
        if (k == 't' || k == 's')
            && let Some((rn, _)) = owned_by.get(name)
        {
            return Some(rn.clone());
        }
        None
    };

    // Pass 1: top-down distances [top_d, bot_d] per frame.
    let mut frame_local_td: BTreeMap<String, BTreeMap<String, (f64, f64)>> = BTreeMap::new();
    let mut frame_group_td: BTreeMap<String, BTreeMap<String, (f64, f64)>> = BTreeMap::new();
    let mut frame_heights: BTreeMap<String, f64> = BTreeMap::new();

    for (fn_key, _, _) in frame_order {
        let Some(st) = frame_stacks.get(fn_key) else {
            continue;
        };
        let mut y_c = 0.0_f64;
        let mut lboxes: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        let mut lgroups: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        let mut prev_owner: Option<String> = None;
        let mut prev_kind: Option<char> = None;
        let mut prev_row: Option<String> = None;

        for (idx, (k, name)) in st.iter().enumerate() {
            let own = owner_of(*k, name);
            if idx > 0 {
                let abutting_cells = *k == 'r'
                    && prev_kind == Some('r')
                    && prev_row.as_ref().is_some_and(|pr| {
                        row_kinds.get(name) == Some(&RowKind::Instances)
                            && row_kinds.get(pr) == Some(&RowKind::Instances)
                    });
                if abutting_cells {
                    y_c += 2.0;
                } else if own != prev_owner {
                    if prev_owner.is_some() {
                        y_c += GROUP_PAD;
                    }
                    y_c += channel_gap;
                    if own.is_some() {
                        y_c += GROUP_TOP_PAD;
                    }
                } else if (*k == 't' || *k == 's') && matches!(prev_kind, Some('t' | 's')) {
                    y_c += if dense_y { 2.0 } else { 3.0 };
                } else {
                    y_c += if dense_y { 3.0 } else { 4.0 };
                }
            } else if own.is_some() {
                y_c += GROUP_TOP_PAD;
            }
            let h = match *k {
                'R' => ROW_H_TAP,
                'r' => match row_kinds.get(name).copied().unwrap_or(RowKind::Unknown) {
                    RowKind::CapacitorUnits => ROW_H_CAP_UNIT,
                    RowKind::Capacitors => ROW_H_CAP_SINGLE,
                    RowKind::Resistors => ROW_H_RES,
                    RowKind::Diodes => ROW_H_DIODE,
                    RowKind::Instances => {
                        if idx == 0 {
                            ROW_H_CELL_TOP
                        } else {
                            ROW_H_CELL_BOT
                        }
                    }
                    RowKind::Transistors => {
                        if multi_frame && dense_y {
                            ROW_H_MOS_DENSE
                        } else {
                            ROW_H_MOS
                        }
                    }
                    _ => 42.0,
                },
                's' => SOLO_H,
                _ => {
                    if own.is_some() {
                        track_owned_h
                    } else {
                        track_h
                    }
                }
            };
            lboxes.insert(name.clone(), (y_c, y_c + h));
            if let Some(o) = &own
                && row_kinds.get(o) == Some(&RowKind::Transistors)
            {
                lgroups
                    .entry(o.clone())
                    .and_modify(|g| g.1 = y_c + h + GROUP_PAD)
                    .or_insert((y_c - GROUP_TOP_PAD, y_c + h + GROUP_PAD));
            }
            y_c += h;
            prev_owner = own;
            prev_kind = Some(*k);
            prev_row = if *k == 'r' { Some(name.clone()) } else { None };
        }
        if prev_owner.is_some() {
            y_c += GROUP_PAD;
        }
        frame_local_td.insert(fn_key.clone(), lboxes);
        frame_group_td.insert(fn_key.clone(), lgroups);
        frame_heights.insert(fn_key.clone(), y_c.max(60.0));
    }

    // Expand passive-only frames (e.g. `miller_ota`'s `compensation`) so they
    // align gracefully beside taller transistor frames.
    let max_frame_h = frame_heights.values().copied().fold(120.0_f64, f64::max);
    if multi_frame {
        for (fn_key, _, f_rows) in frame_order {
            if f_rows.len() == 2
                && row_kinds.get(&f_rows[0]) == Some(&RowKind::Capacitors)
                && frame_heights.get(fn_key).copied().unwrap_or(0.0) < max_frame_h * 0.65
            {
                let cap_h = (max_frame_h * 0.48).max(140.0);
                let res_h = (max_frame_h * 0.22).max(72.0);
                let gap_h = 20.0;
                if let Some(lboxes) = frame_local_td.get_mut(fn_key) {
                    lboxes.insert(f_rows[0].clone(), (0.0, cap_h));
                    lboxes.insert(f_rows[1].clone(), (cap_h + gap_h, cap_h + gap_h + res_h));
                }
                frame_heights.insert(fn_key.clone(), cap_h + gap_h + res_h);
            }
        }
    }

    // Convert top-down [top_d, bot_d] into Y-up [y0, y1] bottom-aligned at y = 0!
    // For a frame of height H, top-down y maps to Y-up = H - y (so bottom = 0, top = H).
    let mut band_y: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    let mut row_group_y: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    let mut frame_y_bounds: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for (fn_key, _, _) in frame_order {
        let fh = frame_heights.get(fn_key).copied().unwrap_or(100.0);
        frame_y_bounds.insert(fn_key.clone(), (0.0, fh));
        if let Some(lboxes) = frame_local_td.get(fn_key) {
            for (name, &(td0, td1)) in lboxes {
                band_y.insert(name.clone(), (fh - td1, fh - td0));
            }
        }
        if let Some(lgroups) = frame_group_td.get(fn_key) {
            for (name, &(td0, td1)) in lgroups {
                row_group_y.insert(name.clone(), (fh - td1, fh - td0));
            }
        }
    }

    for (tname, (rname, y_nm)) in pin_anchored_track {
        let (y0, y1) = band_y.get(rname).copied().unwrap_or((0.0, 40.0));
        let env = row_env_nm.get(rname).copied().unwrap_or([0, 0, 1000, 1000]);
        let cy = if env[3] > env[1] {
            y0 + ((*y_nm - env[1] as f64) / (env[3] - env[1]) as f64) * (y1 - y0)
        } else {
            (y0 + y1) * 0.5
        };
        band_y.insert(tname.clone(), (cy - 4.0, cy + 4.0));
    }

    YPlacement {
        band_y,
        row_group_y,
        frame_y_bounds,
    }
}
