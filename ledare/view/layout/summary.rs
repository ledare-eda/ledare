// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic structured plain-text summary of a [`Scene`] for coding
//! agents and MR descriptions (`docs/proposals/done/routing_view.md`, "Static output
//! for agents").

use std::fmt::Write;

use crate::scene::Scene;

/// Renders a concise, deterministic plain-text summary of `scene`, capturing
/// structural counts, freedom degrees, devices, nets, statements with `why`
/// prose, lowering choices, and diagnostics.
#[must_use]
pub fn render(scene: &Scene, has_mask: bool) -> String {
    let mut out = String::with_capacity(4096);
    let _ = writeln!(
        out,
        "Routing View Summary: {}{}",
        scene.title,
        if scene.pdk.is_empty() {
            String::new()
        } else {
            format!(" ({})", scene.pdk)
        }
    );
    let mut modes = Vec::new();
    if scene.has_logical {
        modes.push("Logical");
    }
    if scene.has_proportional {
        modes.push("Proportional");
    }
    if has_mask {
        modes.push("Mask");
    }
    let _ = writeln!(out, "Modes: {}", modes.join(", "));
    if scene.has_proportional || !scene.has_logical {
        let pw = (scene.p_extent[2] - scene.p_extent[0]) * scene.unit_um_per_nm;
        let ph = (scene.p_extent[3] - scene.p_extent[1]) * scene.unit_um_per_nm;
        let _ = writeln!(out, "Silicon extent (padded): {pw:.2} × {ph:.2} µm");
    }

    let s = &scene.stats;
    if scene.has_logical {
        let total_cols = s.anchored_columns + s.slot_columns + s.free_columns;
        let _ = writeln!(
            out,
            "Structure: {} frame(s), {} row(s), {} track(s), {} column(s) ({} anchored, {} slot, {} free), {} via(s), {} segment(s)",
            scene.frames.len(),
            s.row_count,
            s.track_count,
            total_cols,
            s.anchored_columns,
            s.slot_columns,
            s.free_columns,
            s.via_count,
            s.segment_count,
        );
        let _ = writeln!(
            out,
            "Summary counts: {} device(s), {} net(s), {} statement(s)/choice(s), {} unordered column pair(s), {} unpaired pin(s)",
            scene.devices.len(),
            scene.nets.len(),
            scene.statements.len(),
            s.unordered_pairs,
            s.unpaired_pins,
        );
    } else {
        let _ = writeln!(
            out,
            "Summary counts: {} device(s), {} net(s)",
            scene.devices.len(),
            scene.nets.len(),
        );
    }
    if scene.has_proportional {
        let _ = writeln!(
            out,
            "Lowering choices: {} room(s) decided, {} single-cut kept, {} open order(s) taken, {} pad side(s) taken, {} end-pad room(s)",
            s.rooms_decided, s.cuts_kept, s.open_orders_taken, s.sides_taken, s.end_rooms_count,
        );
    }

    if !scene.frames.is_empty() {
        out.push_str("\nFrames:\n");
        for (idx, f) in scene.frames.iter().enumerate() {
            let name = if f.name.is_empty() {
                format!("#{idx}")
            } else {
                f.name.clone()
            };
            if scene.has_proportional {
                let fw = (f.p[2] - f.p[0]) * scene.unit_um_per_nm;
                let fh = (f.p[3] - f.p[1]) * scene.unit_um_per_nm;
                let _ = writeln!(out, "  - {name}: {fw:.2} × {fh:.2} µm");
            } else {
                let _ = writeln!(out, "  - {name}");
            }
        }
    }

    if !scene.limits.is_empty() {
        out.push_str("\nLimits (hard limit: fixed before the lowering; order only: the lowering places both):\n");
        for line in &scene.limits {
            let _ = writeln!(out, "  - {line}");
        }
    }

    if !scene.devices.is_empty() {
        out.push_str("\nDevices:\n");
        for d in &scene.devices {
            let mut flags = Vec::new();
            if !d.row.is_empty() {
                flags.push(format!("row={}", d.row));
            }
            if !d.mate.is_empty() {
                flags.push(format!("mate={}", d.mate));
            }
            if d.matched {
                flags.push("matched".to_owned());
            }
            let suffix = if flags.is_empty() {
                String::new()
            } else {
                format!(" [{}]", flags.join(", "))
            };
            let _ = writeln!(out, "  - {} ({}) {}{}", d.name, d.kind, d.summary, suffix);
        }
    }

    if !scene.nets.is_empty() {
        out.push_str("\nNets:\n");
        for n in &scene.nets {
            let mut meta = vec![n.role.as_str()];
            if !n.direction.is_empty() {
                meta.push(n.direction.as_str());
            }
            if !n.edge.is_empty() {
                meta.push(n.edge.as_str());
            }
            let mate = if n.mate.is_empty() {
                String::new()
            } else {
                format!(" mate={}", n.mate)
            };
            let rules = if n.rules.is_empty() {
                String::new()
            } else {
                format!(" rules=[{}]", n.rules.join("; "))
            };
            let _ = writeln!(out, "  - {} ({}){}{}", n.name, meta.join("/"), mate, rules);
        }
    }

    if !scene.statements.is_empty() {
        out.push_str("\nStatements & Lowering Choices:\n");
        for st in &scene.statements {
            let loc = if st.source.is_empty() {
                String::new()
            } else {
                format!(" @ {}", st.source)
            };
            let _ = writeln!(out, "  - [{}] {}{}", st.badge, st.title, loc);
            if !st.detail.is_empty() {
                let _ = writeln!(out, "      {}", st.detail);
            }
            if !st.why.is_empty() {
                let _ = writeln!(out, "      why: {}", st.why);
            }
        }
    }

    if scene.has_logical {
        let _ = writeln!(
            out,
            "Row contacts in Logical: {} adjacent pair(s), {} reversed, {} off their row's mapping",
            s.contact_pairs, s.contacts_reversed, s.contacts_off_mapping,
        );
    }
    if !s.order_conflicts.is_empty() {
        out.push_str(
            "\nOrder Conflicts (Logical couldn't hold them; the view's inputs contradict each other):\n",
        );
        for conflict in &s.order_conflicts {
            let _ = writeln!(out, "  - {conflict}");
        }
    }
    if !s.no_cut_notes.is_empty() {
        out.push_str("\nNo-Cut Contact Restrictions:\n");
        for note in &s.no_cut_notes {
            let _ = writeln!(out, "  - {note}");
        }
    }

    out
}
