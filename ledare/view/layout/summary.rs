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
    // In the mode bar's order.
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
    if scene.has_interface {
        modes.push("Interface");
    }
    let _ = writeln!(out, "Modes: {}", modes.join(", "));
    if scene.has_proportional
        || (!scene.has_logical
            && (has_mask || scene.interface.as_ref().is_some_and(|i| i.has_geometry)))
    {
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
        let _ = writeln!(
            out,
            "Orders up and down in Logical: {}, {} not held; between frames {}, {} not held",
            s.heights.all,
            s.heights.broken,
            s.heights_between_frames.all,
            s.heights_between_frames.broken,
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

    if let Some(iface) = &scene.interface {
        out.push_str("\nPhysical Interface:\n");
        if iface.is_private_subcell {
            let _ = writeln!(
                out,
                "  - Private subcell cut `{}` (enclosing check: {})",
                iface.occurrence_path,
                iface.enclosing_wiring_check.as_deref().unwrap_or("none")
            );
        }
        if iface.declaration_only {
            out.push_str("  - Declaration-only fallback (no drawn geometry)\n");
        } else if let Some(o) = iface.outline {
            let _ = writeln!(
                out,
                "  - Outline: [{:.0}, {:.0}, {:.0}, {:.0}] nm",
                o[0], o[1], o[2], o[3]
            );
        }
        let passed_str = match iface.passed {
            Some(true) => "true",
            Some(false) => "false",
            None => "unchecked",
        };
        let _ = writeln!(
            out,
            "  - Contract: checked={}, passed={passed_str}, {} port group(s), {} port(s), {} landmark(s), {} guarantee(s)",
            iface.checked,
            iface.port_groups.len(),
            iface.ports.len(),
            iface.landmarks.len(),
            iface.guarantees.len()
        );
        if !iface.abutting_edges.is_empty() {
            let edges: Vec<&str> = iface
                .abutting_edges
                .iter()
                .map(|a| a.edge.as_str())
                .collect();
            let _ = writeln!(out, "  - Abutting edges: {}", edges.join(", "));
        }
        for lm in &iface.landmarks {
            let tick = lm
                .published_position
                .as_ref()
                .map(|t| format!(" [line_at={} nm, {}]", t.requested_nm, t.status))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "  - Landmark {} ({}): {} nm{tick}",
                lm.name, lm.axis, lm.coordinate_nm
            );
        }
        for port in &iface.ports {
            let sides: Vec<&str> = port
                .side_coverage
                .iter()
                .filter(|sc| sc.covers_all)
                .map(|sc| sc.side.as_str())
                .collect();
            let _ = writeln!(
                out,
                "  - Port {} ({} pin(s), status={}, full-cover sides=[{}])",
                port.name,
                port.pins.len(),
                port.status,
                sides.join(", ")
            );
            for row in &port.policy_rows {
                let _ = writeln!(out, "      * {}: {} ({})", row.form, row.label, row.status);
            }
        }
        for diag in &iface.diagnostics {
            let _ = writeln!(
                out,
                "  - Diagnostic [{} / {}]: {}",
                diag.rule, diag.status, diag.message
            );
        }
    }

    if !scene.child_boundaries.is_empty() {
        out.push_str("\nChild Interface Boundaries:\n");
        for cb in &scene.child_boundaries {
            let _ = writeln!(
                out,
                "  - {} (row={}, pos=({}, {}) nm, rot={}°, mirror={}, {} port(s), {} landmark(s), {} continued route(s), {} detail indicator(s))",
                cb.instance,
                cb.row,
                cb.x,
                cb.y,
                cb.rotation,
                cb.mirror,
                cb.ports.len(),
                cb.landmarks.len(),
                cb.continued_routes.len(),
                cb.detail_indicators.len(),
            );
        }
    }

    out
}
