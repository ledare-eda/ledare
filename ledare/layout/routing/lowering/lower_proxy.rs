// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Stand-in proxy for the lowering program (`lower`): reads a
//! `ledare.lowering.LoweringRequest` from stdin, optionally rewrites every
//! contained `Request.completion` (e.g. to `REVERSED`) and/or reverses every
//! routing name via `//ledare/layout/routing:renaming_rust` (`--rename=reversed`),
//! forwards the request and the original limit flags to the real `lower`
//! binary, records each `(forwarded_request, flags, raw_result)` into
//! `--record-dir`, strictly validates and unmaps the `draw`-consumed fields of
//! any returned `Result::Drawn` back to original routing names when
//! `--rename=reversed` is active, and writes stdout, stderr, and exit status
//! back to the caller.
//!
//! ## `--rename=reversed` contract
//!
//! `--rename=reversed` preserves `draw`'s cell, `finish`, `--placed`, and
//! `--choices` contract, **not** the lowering's diagnostic trace:
//!
//! - **Requests:** renames every routing object name in `First`,
//!   `Drawing.{first, native_rows}` (leaving round 1's `decision` untouched),
//!   `Room.request` (leaving `conflict`/`orders`/`crossings` untouched), and
//!   `NeededRoom` deterministically via `renaming::reversed_names_avoiding`,
//!   keeping pins, pin anchors, and diagnostic labels intact. Names that the
//!   lowering treats as reserved or refuses (`""`, names starting with `'$'`,
//!   and `"existing geometry"`) are never renamed, so a request the lowering
//!   refuses for its names is still refused after renaming.
//! - **Two-round widening (`First` -> `Decision` -> `Drawing` -> `Drawn`) and
//!   conflict room requests (`First` -> `Failure` -> `Room`)** work without
//!   cross-call state because `reversed_names_avoiding` is deterministic on
//!   `First`: round 1 leaves `Result::Decision` / `Result::Failure` in the
//!   renamed namespace, and round 2 renames `Drawing.first` +
//!   `Drawing.native_rows` (or `Room.request`) with the identical map while
//!   leaving `Drawing.decision` (or `Room.{conflict, orders, crossings}`) as
//!   round 1 produced it.
//! - **`Result::Drawn` fields strictly validated and unmapped** (what `draw`
//!   reads for `Cell`, `finish`, `--placed`, `--choices`, authored physical
//!   interfaces, and shape provenance):
//!   - `points`: verified strictly sorted by `name` in renamed order, each
//!     `name` strictly unmapped as a graph node alias, and re-sorted in
//!     original order.
//!   - `runs`: each `name` and every `segments[*]` strictly unmapped as a
//!     graph segment alias, keeping graph order.
//!   - `shapes[*].owner`: every graph node or segment alias strictly unmapped
//!     back to its original name; synthetic `$`-prefixed lowering fill owners
//!     (whose pair ordering or counters may reflect renamed order and are never
//!     read by `draw` by name) cleared.
//!   - `vias_found`: verified strictly sorted in renamed order, strictly
//!     unmapped as graph via aliases, and re-sorted in original order.
//!   - `orders_found`: every `Ordered` statement's `first` and `second`
//!     strictly unmapped as graph-node, segment, or placed-object aliases.
//!   - `named_cuts` and `single_vias`: each verified non-decreasing by
//!     `(via, layer)` in renamed order, each `via` strictly unmapped as a
//!     graph via alias, and re-sorted by `(via, layer)`.
//!   - `to_edges[*].segment`: strictly unmapped as a graph segment alias.
//!   - `choices`:
//!     - `rooms`: every `vias[*].via` strictly unmapped as a graph via alias;
//!       `choice` and `free` keys validated (each raw key must be a generated
//!       via alias in that room's / free group's renamed membership, or the
//!       `Decision`'s winning key for each via in the room as carried by a
//!       `Drawing` request — i.e., the last `decision.choices` entry naming
//!       that via, with no least-via rule) and mapped bijectively through the
//!       proxy's own renaming (non-alias decision keys stay verbatim; custom
//!       non-alias decision keys must remain disjoint from original routing
//!       names that generated aliases map back into, otherwise the proxy
//!       refuses the collision explicitly naming both keys); trailing stated
//!       `ONE_CUT` singleton rooms restored to original via order where
//!       emitted in `BTreeSet` order.
//!     - `orders`: each `Ordered` statement's `first` and `second` strictly
//!       unmapped as graph-node, segment, or placed-object aliases.
//!     - `sides`: `via` strictly unmapped as a graph via alias, `other`
//!       strictly unmapped as a graph-node, segment, or placed-object alias
//!       (or `"existing geometry"`), and canonicalized by original names
//!       `(via, layer, other, shape, relation)`.
//!     - `gaps`: `upper` and `lower` verified against kept row names; `frame`
//!       verified to be empty or a frame label carried by the request (either
//!       a declared `frames[*].name` or a `rows[*].frame` label such as
//!       `"implicit-frame"` when `frames` is empty).
//!     - `frame_gaps`: `left` and `right` verified against declared frame
//!       names.
//!     - `sites`: each `site` strictly unmapped as a site alias; each
//!       `alternative` kept, as the renaming keeps alternatives' names.
//!   - `cuts_kept[*].choice`: validated against the room / decision choices
//!     and mapped through the exact same choice-key bijection.
//! - **What `--rename=reversed` does not hold identical:** besides the
//!   cleared diagnostic trace and the solve's tie order, `--choices` and
//!   `--placed` may report a different mirrored room representative (e.g.
//!   `vq` vs `vp`) in `choices.rooms[*].choice`, `choices.rooms[*].free`, and
//!   `cuts_kept[*].choice` while keeping identical room memberships, cut
//!   ways, modes, `stated` flags, free-group partition, and geometry.
//! - **`Result::Drawn` fields passed through unchanged** (carry no routing
//!   names, only geometry, nets, layers, devices, or scalars): `pins`,
//!   `meeting`, `kept` (verified to contain only `Spaced`, `Widened`, or
//!   `SameMetal`), `shapes[*].shape`, `end_rooms[*].shape`, `constraints`,
//!   `objective`, `decided`, and `work`.
//! - **`Result::Drawn` diagnostic/owner fields cleared** (never read by `draw`
//!   for `Cell`, `finish`, `--choices`, or authored interfaces): `discovery`
//!   (reset to empty `Discovery::default()`, keeping the required field set for
//!   `messages::drawn_of_message`), `decided_points`, `access_bounds`,
//!   `orders`, synthetic `$`-prefixed `shapes[*].owner` fill labels, and
//!   `end_rooms[*].owner`.
//! - Every field of `Drawn` and each touched nested message is destructured
//!   exhaustively so any future schema addition fails to compile until it is
//!   classified as mapped or cleared.
//!
//! Usage (invoked by a shell launcher placed at the lowering program's
//! runfiles path in a temporary `RUNFILES_DIR`):
//!
//!     lower_proxy --real-lower=<path> --record-dir=<dir> \
//!         [--completion=rule|reversed] [--rename=reversed] -- [lower-flags...] - -

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString, c_int};
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{NamedCut, Shape as ProtoShape};
use graph_rust_proto::ledare::routing::node;
use lowering_rust_proto::ledare::lowering::request::Completion;
use lowering_rust_proto::ledare::lowering::{
    self, LoweringRequest, Request, cut_choice, lowering_request, result,
};
use placed_rust_proto::ledare::rows as placed;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Ordered as OrderedStatement, Statement};

// Default signal disposition (`SIG_DFL` in `<signal.h>` on Linux).
const SIG_DFL: usize = 0;

// The lowering's own reserved name for shapes drawn before the routing that no
// placed object holds (`graph_order::UNHELD`, refused by `passes::unreserved`).
const UNHELD: &str = "existing geometry";

unsafe extern "C" {
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn signal(signum: c_int, handler: usize) -> usize;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RenameMode {
    Reversed,
}

struct Config {
    real_lower: OsString,
    record_dir: PathBuf,
    completion: Option<Completion>,
    rename: Option<RenameMode>,
    lower_args: Vec<OsString>,
}

/// Choice keys and memberships carried by a `Drawing` request's `Decision`.
struct DecisionChoices {
    /// Choice keys in `decision.choices` order (for deterministic collision
    /// reporting on omitted overlapping choices).
    choice_order: Vec<String>,
    /// Each `CutChoice.name` -> (set of raw member via names, raw `free` key).
    by_name: HashMap<String, (HashSet<String>, String)>,
    /// Each raw member via name -> the last `CutChoice.name` in
    /// `decision.choices` that names it (the winning choice under
    /// `realization::rooms_taken`).
    winner_by_via: HashMap<String, String>,
}

/// Metadata captured from the original `LoweringRequest` before renaming, used
/// to validate and unmap `draw`'s consumed fields of `Result::Drawn` strictly.
struct UnmapContext {
    names: BTreeMap<String, String>,
    /// Generated aliases of all nodes in `graph.nodes` (and site alternatives).
    node_aliases: HashSet<String>,
    /// Generated aliases of `node::Kind::Via` nodes in `graph.nodes`.
    via_aliases: HashSet<String>,
    /// Generated aliases of `graph.segments[*].name`.
    segment_aliases: HashSet<String>,
    /// Generated aliases of graph nodes and segments that may own drawn shapes.
    shape_owner_aliases: HashSet<String>,
    /// Generated aliases of routing items that may appear in spatial orders
    /// or via-side pairs: graph nodes, graph segments, and placed objects.
    order_item_aliases: HashSet<String>,
    /// Generated aliases of `graph.sites[*].name`, valid in `choices.sites`.
    site_aliases: HashSet<String>,
    kept_rows: HashSet<String>,
    /// Declared frame names (`rows.frames[*].name`), valid in `frame_gaps` and
    /// `gaps[*].frame`.
    kept_declared_frames: HashSet<String>,
    /// All frame labels permitted on `gaps[*].frame`: declared frame names
    /// plus every non-empty `row.frame` label carried on `rows.rows` (such as
    /// `"implicit-frame"` when `rows.frames` is empty).
    kept_gap_frames: HashSet<String>,
    /// Present when the request is a `Drawing` carrying a `Decision`.
    decision_choices: Option<DecisionChoices>,
}

fn parse_args(argv: &[OsString]) -> Result<Config, String> {
    let mut real_lower: Option<OsString> = None;
    let mut record_dir: Option<PathBuf> = None;
    let mut completion: Option<Completion> = None;
    let mut rename: Option<RenameMode> = None;
    let mut index = 0;
    let mut sep = None;
    while index < argv.len() {
        let raw = argv[index].as_bytes();
        if raw == b"--" {
            sep = Some(index + 1);
            break;
        }
        let Some(eq) = raw.iter().position(|&b| b == b'=') else {
            return Err(format!("expected --flag=value, got {:?}", argv[index]));
        };
        let flag = std::str::from_utf8(&raw[..eq])
            .map_err(|_| format!("non-utf8 flag {:?}", argv[index]))?;
        let value = OsStr::from_bytes(&raw[eq + 1..]);
        match flag {
            "--real-lower" => {
                if real_lower.is_some() {
                    return Err("duplicate flag --real-lower".to_string());
                }
                if value.is_empty() {
                    return Err("empty value for --real-lower".to_string());
                }
                real_lower = Some(value.to_os_string());
            }
            "--record-dir" => {
                if record_dir.is_some() {
                    return Err("duplicate flag --record-dir".to_string());
                }
                if value.is_empty() {
                    return Err("empty value for --record-dir".to_string());
                }
                record_dir = Some(PathBuf::from(value));
            }
            "--completion" => {
                if completion.is_some() {
                    return Err("duplicate flag --completion".to_string());
                }
                completion = Some(match value.as_bytes() {
                    b"rule" => Completion::RULE,
                    b"reversed" => Completion::REVERSED,
                    _ => return Err(format!("unknown --completion={value:?}")),
                });
            }
            "--rename" => {
                if rename.is_some() {
                    return Err("duplicate flag --rename".to_string());
                }
                rename = Some(match value.as_bytes() {
                    b"reversed" => RenameMode::Reversed,
                    _ => return Err(format!("unknown --rename={value:?}")),
                });
            }
            other => return Err(format!("unknown flag {other}")),
        }
        index += 1;
    }
    let real_lower = real_lower.ok_or_else(|| "missing --real-lower".to_string())?;
    let record_dir = record_dir.ok_or_else(|| "missing --record-dir".to_string())?;
    let lower_args = match sep {
        Some(start) => argv[start..].to_vec(),
        None => return Err("missing `--` before lower arguments".to_string()),
    };
    if lower_args.len() < 2
        || lower_args[lower_args.len() - 2] != "-"
        || lower_args[lower_args.len() - 1] != "-"
        || !lower_args[..lower_args.len() - 2].iter().all(|f| {
            let b = f.as_bytes();
            b.starts_with(b"--") && b.contains(&b'=')
        })
    {
        return Err(format!(
            "lower stand-in takes `[--flag=value ...] - -`, not {lower_args:?}"
        ));
    }
    Ok(Config {
        real_lower,
        record_dir,
        completion,
        rename,
        lower_args,
    })
}

/// Returns true for routing names that the lowering treats as reserved or
/// refuses as invalid, so `--rename=reversed` leaves them untouched and never
/// turns a name-refused request into a drawing or a different failure:
/// - `""`: empty name (refused on nodes, segments, objects, accesses,
///   spacings, widths, same_metals, correspondences, withins, and distances),
/// - names starting with `'$'`: the lowering's internal variable namespace
///   (refused on nodes, segments, objects, accesses, spacings, widths, and
///   same_metals),
/// - `"existing geometry"` (`graph_order::UNHELD`, refused on nodes, segments,
///   and objects by `passes::unreserved`).
fn is_reserved_or_refused_name(name: &str) -> bool {
    name.is_empty() || name.starts_with('$') || name == UNHELD
}

/// Collects every placed `Object` known to `request` (from `request.objects`
/// and `request.placed.native_rows.objects`) so `reversed_names_avoiding`
/// assigns a single consistent name map across both.
fn all_objects(request: &Request) -> Vec<placed::Object> {
    let mut objects: Vec<placed::Object> = request
        .objects
        .as_option()
        .map(|o| o.objects.clone())
        .unwrap_or_default();
    if let Some(rows) = request
        .placed
        .as_option()
        .and_then(|p| p.native_rows.as_option())
    {
        let mut seen: HashSet<String> = objects.iter().map(|o| o.name.clone()).collect();
        for o in &rows.objects {
            if seen.insert(o.name.clone()) {
                objects.push(o.clone());
            }
        }
    }
    objects
}

fn avoid_nonempty(avoid: &mut BTreeSet<String>, ident: &str) {
    if !ident.is_empty() {
        avoid.insert(ident.to_string());
    }
}

/// Collects every identifier present in `request` (routing names, absent
/// references, native pins, anchors, rows, frames, and stated references) so
/// generated `n<digits>` aliases never capture absent references or collide
/// with kept identifiers.
fn collect_avoid(request: &Request) -> BTreeSet<String> {
    let mut avoid: BTreeSet<String> = BTreeSet::new();
    avoid.insert(UNHELD.to_string());

    for pin in &request.pins {
        avoid_nonempty(&mut avoid, &pin.name);
    }
    if let Some(objects) = request.objects.as_option() {
        for o in &objects.objects {
            avoid_nonempty(&mut avoid, &o.name);
            avoid_nonempty(&mut avoid, &o.row);
        }
    }
    if let Some(rows) = request
        .placed
        .as_option()
        .and_then(|p| p.native_rows.as_option())
    {
        for row in &rows.rows {
            avoid_nonempty(&mut avoid, &row.name);
            avoid_nonempty(&mut avoid, &row.frame);
        }
        for frame in &rows.frames {
            avoid_nonempty(&mut avoid, &frame.name);
            for row_name in &frame.rows {
                avoid_nonempty(&mut avoid, row_name);
            }
        }
        for pin in &rows.pins {
            avoid_nonempty(&mut avoid, &pin.name);
        }
        for obj in &rows.objects {
            avoid_nonempty(&mut avoid, &obj.name);
            avoid_nonempty(&mut avoid, &obj.row);
        }
        for anchor in &rows.anchors {
            avoid_nonempty(&mut avoid, &anchor.name);
            avoid_nonempty(&mut avoid, &anchor.row);
        }
    }
    if let Some(placed) = request.placed.as_option() {
        let avoid_term = |avoid: &mut BTreeSet<String>, term: &lowering::LineTerm| {
            use lowering::__buffa::oneof::line_term::Kind as K;
            match &term.kind {
                Some(K::Segment(s)) => avoid_nonempty(avoid, s),
                Some(K::Node(n)) => avoid_nonempty(avoid, n),
                Some(K::RailRow(r)) => avoid_nonempty(avoid, r),
                Some(K::Placed(p)) => {
                    avoid_nonempty(avoid, &p.row);
                    avoid_nonempty(avoid, &p.frame);
                    avoid_nonempty(avoid, &p.source_id);
                }
                None => {}
            }
        };
        if let Some(axis) = placed.grid_axis.as_option() {
            avoid_nonempty(&mut avoid, &axis.name);
        }
        for line in &placed.bound_lines {
            use lowering::__buffa::oneof::bound_line::Source as S;
            use lowering::__buffa::oneof::mirror_source::Kind as M;
            avoid_nonempty(&mut avoid, &line.label);
            match &line.source {
                Some(S::Single(term)) => avoid_term(&mut avoid, term),
                Some(S::Midpoint(mid)) => {
                    if let Some(first) = mid.first.as_option() {
                        avoid_term(&mut avoid, first);
                    }
                    if let Some(second) = mid.second.as_option() {
                        avoid_term(&mut avoid, second);
                    }
                }
                Some(S::Mirror(mirror)) => {
                    avoid_nonempty(&mut avoid, &mirror.name);
                    for src in &mirror.sources {
                        match &src.kind {
                            Some(M::FrameOrigin(f)) => avoid_nonempty(&mut avoid, f),
                            Some(M::RailRow(r)) => avoid_nonempty(&mut avoid, r),
                            Some(M::PassiveRows(p)) => {
                                avoid_nonempty(&mut avoid, &p.upper);
                                avoid_nonempty(&mut avoid, &p.lower);
                            }
                            Some(M::Placed(p)) => {
                                avoid_nonempty(&mut avoid, &p.row);
                                avoid_nonempty(&mut avoid, &p.frame);
                                avoid_nonempty(&mut avoid, &p.source_id);
                            }
                            Some(M::Correspondence(c)) => avoid_nonempty(&mut avoid, c),
                            None => {}
                        }
                    }
                }
                None => {}
            }
        }
    }

    if let Some(graph) = request.graph.as_option() {
        let avoid_node = |avoid: &mut BTreeSet<String>,
                          n: &graph_rust_proto::ledare::routing::Node| {
            match &n.kind {
                Some(node::Kind::Pin(p)) => {
                    avoid_nonempty(avoid, &p.name);
                    avoid_nonempty(avoid, &p.source);
                }
                Some(node::Kind::Junction(j)) => {
                    avoid_nonempty(avoid, &j.name);
                }
                Some(node::Kind::Boundary(b)) => {
                    avoid_nonempty(avoid, &b.name);
                }
                Some(node::Kind::Via(v)) => {
                    avoid_nonempty(avoid, &v.name);
                    if let Some(at) = &v.at {
                        avoid_nonempty(avoid, at);
                    }
                    if let Some(on) = v.on.as_option() {
                        avoid_nonempty(avoid, &on.first);
                        avoid_nonempty(avoid, &on.second);
                    }
                }
                None => {}
            }
        };
        let avoid_segment =
            |avoid: &mut BTreeSet<String>, s: &graph_rust_proto::ledare::routing::Segment| {
                avoid_nonempty(avoid, &s.name);
                avoid_nonempty(avoid, &s.start);
                avoid_nonempty(avoid, &s.end);
            };
        let avoid_access =
            |avoid: &mut BTreeSet<String>, a: &graph_rust_proto::ledare::routing::NativeAccess| {
                avoid_nonempty(avoid, &a.name);
                avoid_nonempty(avoid, &a.pin);
                avoid_nonempty(avoid, &a.landing);
                for e in &a.envelope {
                    avoid_nonempty(avoid, e);
                }
            };
        let avoid_copper_group =
            |avoid: &mut BTreeSet<String>, g: &graph_rust_proto::ledare::routing::CopperGroup| {
                avoid_nonempty(avoid, &g.name);
                for m in &g.members {
                    avoid_nonempty(avoid, m);
                }
                for w in &g.area_waived {
                    avoid_nonempty(avoid, w);
                }
                for c in &g.covers {
                    avoid_nonempty(avoid, &c.owner);
                    for edge in [&c.left, &c.bottom, &c.right, &c.top] {
                        if let Some(e) = edge.as_option() {
                            avoid_nonempty(avoid, &e.member);
                        }
                    }
                }
            };
        for n in &graph.nodes {
            avoid_node(&mut avoid, n);
        }
        for s in &graph.segments {
            avoid_segment(&mut avoid, s);
        }
        for o in &graph.orders {
            for item in &o.items {
                avoid_nonempty(&mut avoid, item);
            }
            avoid_nonempty(&mut avoid, &o.name);
        }
        for e in &graph.exports {
            avoid_nonempty(&mut avoid, &e.segment);
            for part in &e.parts {
                avoid_nonempty(&mut avoid, part);
            }
        }
        for c in &graph.correspondences {
            avoid_nonempty(&mut avoid, &c.name);
            for pair in &c.pairs {
                avoid_nonempty(&mut avoid, &pair.first);
                avoid_nonempty(&mut avoid, &pair.second);
            }
            if let Some(about) = c.about.as_option() {
                avoid_nonempty(&mut avoid, &about.first);
                avoid_nonempty(&mut avoid, &about.second);
            }
        }
        for a in &graph.accesses {
            avoid_access(&mut avoid, a);
        }
        for s in &graph.spacings {
            avoid_nonempty(&mut avoid, &s.name);
        }
        for w in &graph.widths {
            avoid_nonempty(&mut avoid, &w.name);
        }
        for m in &graph.same_metals {
            avoid_nonempty(&mut avoid, &m.name);
            for member in &m.members {
                avoid_nonempty(&mut avoid, member);
            }
        }
        for h in &graph.head_pairs {
            avoid_nonempty(&mut avoid, &h.name);
            for p in &h.heads {
                avoid_nonempty(&mut avoid, &p.first);
                avoid_nonempty(&mut avoid, &p.second);
            }
        }
        for g in &graph.copper_groups {
            avoid_copper_group(&mut avoid, g);
        }
        for site in &graph.sites {
            avoid_nonempty(&mut avoid, &site.name);
            for slot in &site.slots {
                avoid_nonempty(&mut avoid, slot);
            }
            for alt in &site.alternatives {
                for n in &alt.nodes {
                    avoid_node(&mut avoid, n);
                }
                for s in &alt.segments {
                    avoid_segment(&mut avoid, s);
                }
                for a in &alt.accesses {
                    avoid_access(&mut avoid, a);
                }
                for g in &alt.copper_groups {
                    avoid_copper_group(&mut avoid, g);
                }
                for b in &alt.bindings {
                    avoid_nonempty(&mut avoid, &b.slot);
                    avoid_nonempty(&mut avoid, &b.node);
                }
            }
            for image in &site.images {
                avoid_nonempty(&mut avoid, &image.correspondence);
                avoid_nonempty(&mut avoid, &image.site);
                for mapped in &image.alternatives {
                    for p in &mapped.nodes {
                        avoid_nonempty(&mut avoid, &p.first);
                        avoid_nonempty(&mut avoid, &p.second);
                    }
                }
            }
        }
        for w in &graph.withins {
            avoid_nonempty(&mut avoid, &w.name);
            avoid_nonempty(&mut avoid, &w.item);
            avoid_nonempty(&mut avoid, &w.object);
        }
        for d in &graph.distances {
            avoid_nonempty(&mut avoid, &d.name);
            avoid_nonempty(&mut avoid, &d.first);
            avoid_nonempty(&mut avoid, &d.second);
        }
    }

    for statement in &request.stated {
        match &statement.kind {
            Some(Stated::SingleCuts(single)) => {
                for at in &single.at {
                    avoid_nonempty(&mut avoid, at);
                }
            }
            Some(Stated::TwoCuts(two)) => {
                for at in &two.at {
                    avoid_nonempty(&mut avoid, at);
                }
            }
            Some(Stated::NoEndPads(relaxed)) => {
                for at in &relaxed.at {
                    avoid_nonempty(&mut avoid, at);
                }
            }
            Some(Stated::Ordered(order)) => {
                avoid_nonempty(&mut avoid, &order.first);
                avoid_nonempty(&mut avoid, &order.second);
            }
            Some(Stated::Sided(sided)) => {
                avoid_nonempty(&mut avoid, &sided.via);
                avoid_nonempty(&mut avoid, &sided.other);
            }
            _ => {}
        }
    }

    avoid
}

/// Captures kind-specific alias sets, kept row/frame metadata, and any
/// `Drawing.decision` choice keys/winners prior to renaming so `unmap_drawn`
/// can validate `draw`'s consumed fields strictly.
fn build_unmap_context(
    original_first: &Request,
    extra_rows: Option<&placed::Rows>,
    decision: Option<&lowering::Decision>,
    names: BTreeMap<String, String>,
) -> UnmapContext {
    let mut node_aliases = HashSet::new();
    let mut via_aliases = HashSet::new();
    let mut segment_aliases = HashSet::new();
    let mut shape_owner_aliases = HashSet::new();
    let mut order_item_aliases = HashSet::new();
    let mut site_aliases = HashSet::new();

    if let Some(graph) = original_first.graph.as_option() {
        for n in &graph.nodes {
            let orig = renaming::node_name(n);
            if let Some(alias) = names.get(orig) {
                node_aliases.insert(alias.clone());
                shape_owner_aliases.insert(alias.clone());
                order_item_aliases.insert(alias.clone());
                if matches!(n.kind, Some(node::Kind::Via(_))) {
                    via_aliases.insert(alias.clone());
                }
            }
        }
        for s in &graph.segments {
            if let Some(alias) = names.get(&s.name) {
                segment_aliases.insert(alias.clone());
                shape_owner_aliases.insert(alias.clone());
                order_item_aliases.insert(alias.clone());
            }
        }
        // A site's alternatives' nodes and segments are the graph's where the
        // lowering chooses them, which a drawing reports as it reports the
        // graph's own.
        for alternative in graph.sites.iter().flat_map(|s| &s.alternatives) {
            for n in &alternative.nodes {
                let orig = renaming::node_name(n);
                if let Some(alias) = names.get(orig) {
                    node_aliases.insert(alias.clone());
                    shape_owner_aliases.insert(alias.clone());
                    order_item_aliases.insert(alias.clone());
                    if matches!(n.kind, Some(node::Kind::Via(_))) {
                        via_aliases.insert(alias.clone());
                    }
                }
            }
            for s in &alternative.segments {
                if let Some(alias) = names.get(&s.name) {
                    segment_aliases.insert(alias.clone());
                    shape_owner_aliases.insert(alias.clone());
                    order_item_aliases.insert(alias.clone());
                }
            }
        }
        for site in &graph.sites {
            if let Some(alias) = names.get(&site.name) {
                site_aliases.insert(alias.clone());
            }
        }
    }
    for obj in all_objects(original_first) {
        if let Some(alias) = names.get(&obj.name) {
            order_item_aliases.insert(alias.clone());
        }
    }
    if let Some(rows) = extra_rows {
        for obj in &rows.objects {
            if let Some(alias) = names.get(&obj.name) {
                order_item_aliases.insert(alias.clone());
            }
        }
    }

    let mut kept_rows = HashSet::new();
    let mut kept_declared_frames = HashSet::new();
    let mut kept_gap_frames = HashSet::new();

    let mut add_rows_meta = |rows: &placed::Rows| {
        for row in &rows.rows {
            if !row.name.is_empty() {
                kept_rows.insert(row.name.clone());
            }
            if !row.frame.is_empty() {
                kept_gap_frames.insert(row.frame.clone());
            }
        }
        for frame in &rows.frames {
            if !frame.name.is_empty() {
                kept_declared_frames.insert(frame.name.clone());
                kept_gap_frames.insert(frame.name.clone());
            }
        }
    };
    if let Some(rows) = original_first
        .placed
        .as_option()
        .and_then(|p| p.native_rows.as_option())
    {
        add_rows_meta(rows);
    }
    if let Some(rows) = extra_rows {
        add_rows_meta(rows);
    }

    let decision_choices = decision.map(|dec| {
        let mut choice_order: Vec<String> = Vec::with_capacity(dec.choices.len());
        let mut by_name: HashMap<String, (HashSet<String>, String)> = HashMap::new();
        let mut winner_by_via: HashMap<String, String> = HashMap::new();
        for c in &dec.choices {
            choice_order.push(c.name.clone());
            let mut members: HashSet<String> = HashSet::with_capacity(c.members.len());
            for m in &c.members {
                members.insert(m.via.clone());
                winner_by_via.insert(m.via.clone(), c.name.clone());
            }
            by_name.insert(c.name.clone(), (members, c.free.clone()));
        }
        DecisionChoices {
            choice_order,
            by_name,
            winner_by_via,
        }
    });

    UnmapContext {
        names,
        node_aliases,
        via_aliases,
        segment_aliases,
        shape_owner_aliases,
        order_item_aliases,
        site_aliases,
        kept_rows,
        kept_declared_frames,
        kept_gap_frames,
        decision_choices,
    }
}

/// Renames `rows.objects` and the object entries of `rows.anchors` through
/// `names`, keeping `rows.pins`, pin anchors, and reserved/refused object
/// names untouched. Fails loudly if any non-reserved object lacks an alias or
/// if any generated alias collides with a native pin name.
fn rename_rows(rows: &mut placed::Rows, names: &BTreeMap<String, String>) -> Result<(), String> {
    let pin_names: HashSet<String> = rows.pins.iter().map(|p| p.name.clone()).collect();
    let mut renamed_objects: HashSet<String> = HashSet::new();
    for o in &mut rows.objects {
        if is_reserved_or_refused_name(&o.name) {
            continue;
        }
        let new_name = names
            .get(&o.name)
            .ok_or_else(|| format!("missing alias for native_rows object {:?}", o.name))?;
        if pin_names.contains(new_name) {
            return Err(format!(
                "generated alias {new_name:?} for object {:?} collides with a native pin",
                o.name
            ));
        }
        renamed_objects.insert(o.name.clone());
        o.name = new_name.clone();
    }
    for a in &mut rows.anchors {
        if renamed_objects.contains(&a.name) && !pin_names.contains(&a.name) {
            let new_name = names
                .get(&a.name)
                .ok_or_else(|| format!("missing alias for object anchor {:?}", a.name))?;
            if pin_names.contains(new_name) {
                return Err(format!(
                    "generated alias {new_name:?} for anchor {:?} collides with a native pin",
                    a.name
                ));
            }
            a.name = new_name.clone();
        }
    }
    Ok(())
}

type RenamedFirst = (Request, BTreeMap<String, String>);

/// Reverses every non-reserved routing object name in `request` (`graph`,
/// `objects`, `stated`, and `placed.native_rows.{objects, anchors}`), keeping
/// diagnostic labels and reserved/refused names intact and avoiding every
/// identifier in `request`, returning `(original_request, forward_map)`.
fn rename_first_request(request: &mut Request) -> Result<Option<RenamedFirst>, String> {
    let Some(graph) = request.graph.as_option() else {
        return Ok(None);
    };
    let original = request.clone();
    let every_object = all_objects(request);
    let avoid = collect_avoid(request);
    let mut names = renaming::reversed_names_avoiding(graph, &every_object, &avoid, &[]);
    // Never rename names the lowering treats as reserved or refuses, so a
    // name-refused request stays refused after renaming.
    names.retain(|orig, _| !is_reserved_or_refused_name(orig));
    let given_objects: Vec<placed::Object> = request
        .objects
        .as_option()
        .map(|o| o.objects.clone())
        .unwrap_or_default();
    let (renamed_graph, renamed_objects) =
        renaming::reversing_keeping_labels(graph, &given_objects, &names);
    request.graph = MessageField::some(renamed_graph);
    if let Some(given) = request.objects.as_option_mut() {
        given.objects = renamed_objects;
    }
    request.stated = renaming::renamed_statements(&request.stated, |old| {
        names.get(old).cloned().unwrap_or_else(|| old.to_string())
    });
    if let Some(placed) = request.placed.as_option_mut() {
        rename_bound_lines(&mut placed.bound_lines, &names);
        if let Some(rows) = placed.native_rows.as_option_mut() {
            rename_rows(rows, &names)?;
        }
    }
    Ok(Some((original, names)))
}

/// Renames graph segment, node, and correspondence references inside
/// `Placed.bound_lines` through `names`, keeping diagnostic labels, mirror
/// names, and native row/frame identifiers intact.
fn rename_bound_lines(bound_lines: &mut [lowering::BoundLine], names: &BTreeMap<String, String>) {
    let map = |name: &mut String| {
        if let Some(renamed) = names.get(name.as_str()) {
            *name = renamed.clone();
        }
    };
    let rename_term = |term: &mut lowering::LineTerm| {
        use lowering::__buffa::oneof::line_term::Kind as K;
        match &mut term.kind {
            Some(K::Segment(s)) => map(s),
            Some(K::Node(n)) => map(n),
            Some(K::RailRow(_) | K::Placed(_)) | None => {}
        }
    };
    for line in bound_lines {
        use lowering::__buffa::oneof::bound_line::Source as S;
        use lowering::__buffa::oneof::mirror_source::Kind as M;
        match &mut line.source {
            Some(S::Single(term)) => rename_term(term),
            Some(S::Midpoint(mid)) => {
                if let Some(first) = mid.first.as_option_mut() {
                    rename_term(first);
                }
                if let Some(second) = mid.second.as_option_mut() {
                    rename_term(second);
                }
            }
            Some(S::Mirror(mirror)) => {
                for src in &mut mirror.sources {
                    if let Some(M::Correspondence(c)) = &mut src.kind {
                        map(c);
                    }
                }
            }
            None => {}
        }
    }
}

fn rewrite_request(
    bytes: &[u8],
    completion: Option<Completion>,
    rename: Option<RenameMode>,
) -> Result<(Vec<u8>, Option<UnmapContext>), String> {
    if completion.is_none() && rename.is_none() {
        return Ok((bytes.to_vec(), None));
    }
    let mut message = build_decode::decode::<LoweringRequest>(bytes)
        .map_err(|error| format!("can't decode LoweringRequest: {error}"))?;
    if let Some(target) = completion {
        match &mut message.request {
            Some(lowering_request::Request::First(first)) => {
                first.completion = target.into();
            }
            Some(lowering_request::Request::Drawing(drawing)) => {
                if let Some(first) = drawing.first.as_option_mut() {
                    first.completion = target.into();
                }
            }
            Some(lowering_request::Request::Room(room)) => {
                if let Some(request) = room.request.as_option_mut() {
                    request.completion = target.into();
                }
            }
            Some(lowering_request::Request::NeededRoom(needed)) => {
                needed.completion = target.into();
            }
            None => {}
        }
    }
    let unmap_ctx = match rename {
        Some(RenameMode::Reversed) => match &mut message.request {
            Some(lowering_request::Request::First(first)) => rename_first_request(first)?
                .map(|(orig, names)| build_unmap_context(&orig, None, None, names)),
            Some(lowering_request::Request::Drawing(drawing)) => {
                let first_renamed = match drawing.first.as_option_mut() {
                    Some(first) => rename_first_request(first)?,
                    None => None,
                };
                if let Some((orig, names)) = first_renamed {
                    let orig_extra_rows = drawing.native_rows.as_option().cloned();
                    if let Some(rows) = drawing.native_rows.as_option_mut() {
                        rename_rows(rows, &names)?;
                    }
                    Some(build_unmap_context(
                        &orig,
                        orig_extra_rows.as_ref(),
                        drawing.decision.as_option(),
                        names,
                    ))
                } else {
                    None
                }
            }
            Some(lowering_request::Request::Room(room)) => match room.request.as_option_mut() {
                Some(request) => rename_first_request(request)?
                    .map(|(orig, names)| build_unmap_context(&orig, None, None, names)),
                None => None,
            },
            Some(lowering_request::Request::NeededRoom(needed)) => rename_first_request(needed)?
                .map(|(orig, names)| build_unmap_context(&orig, None, None, names)),
            None => None,
        },
        None => None,
    };
    Ok((message.encode_to_vec(), unmap_ctx))
}

/// Strictly unmaps a single routing alias that must exist in `back` and belong
/// to the expected object-kind alias set (`allowed`). Any original name,
/// empty string, unknown spelling, or wrong-kind alias fails loudly.
fn unmap_alias_in_set<'a>(
    back: &HashMap<&str, &'a str>,
    allowed: &HashSet<String>,
    value: &str,
    field: &str,
    expected_kind: &str,
) -> Result<&'a str, String> {
    let old = back
        .get(value)
        .copied()
        .ok_or_else(|| format!("{field}: {value:?} is not a generated alias"))?;
    if !allowed.contains(value) {
        return Err(format!(
            "{field}: alias {value:?} (for {old:?}) is not a {expected_kind}"
        ));
    }
    Ok(old)
}

fn unmap_kinded_alias(
    back: &HashMap<&str, &str>,
    allowed: &HashSet<String>,
    value: &mut String,
    field: &str,
    expected_kind: &str,
) -> Result<(), String> {
    let old = unmap_alias_in_set(back, allowed, value, field, expected_kind)?;
    *value = old.to_string();
    Ok(())
}

/// Strictly unmaps a field that may hold either a generated order-item alias
/// (graph node, segment, or placed object) or `"existing geometry"`
/// (`graph_order::UNHELD`).
fn unmap_order_item_or_existing(
    back: &HashMap<&str, &str>,
    allowed: &HashSet<String>,
    value: &mut String,
    field: &str,
) -> Result<(), String> {
    if value == UNHELD {
        return Ok(());
    }
    unmap_kinded_alias(
        back,
        allowed,
        value,
        field,
        "graph node, segment, or placed object",
    )
}

fn check_strictly_sorted<'a, T, K: Ord + std::fmt::Debug>(
    items: &'a [T],
    key: impl Fn(&'a T) -> K,
    what: &str,
) -> Result<(), String> {
    for w in items.windows(2) {
        let a = key(&w[0]);
        let b = key(&w[1]);
        if a >= b {
            return Err(format!(
                "{what}: not in strict renamed order ({a:?} >= {b:?})"
            ));
        }
    }
    Ok(())
}

fn check_non_decreasing<'a, T, K: Ord + std::fmt::Debug>(
    items: &'a [T],
    key: impl Fn(&'a T) -> K,
    what: &str,
) -> Result<(), String> {
    for w in items.windows(2) {
        let a = key(&w[0]);
        let b = key(&w[1]);
        if a > b {
            return Err(format!("{what}: not in renamed order ({a:?} > {b:?})"));
        }
    }
    Ok(())
}

/// Exhaustive compile-time guard confirming `Shape` carries no routing names.
fn check_shape_fields(shape: &ProtoShape) {
    let ProtoShape {
        layer: _,
        net: _,
        rect: _,
        source: _,
        relaxed_strip: _,
        scope: _,
        __buffa_unknown_fields: _,
    } = shape;
}

/// Exhaustive compile-time guard confirming `Objective` carries only scalars.
fn check_objective_fields(objective: &lowering::Objective) {
    let lowering::Objective {
        connections_by_one_cut: _,
        line_ends: _,
        box_height: _,
        box_width: _,
        wire_length: _,
        bounded_edges: _,
        choices_not_preferred: _,
        rows_between: _,
        __buffa_unknown_fields: _,
    } = objective;
}

/// Exhaustive compile-time guard confirming `DecidedLevels` carries only scalars.
fn check_decided_levels_fields(decided: &lowering::DecidedLevels) {
    let lowering::DecidedLevels {
        wire_length: _,
        bounded_edges: _,
        __buffa_unknown_fields: _,
    } = decided;
}

/// Unmaps an `Ordered` statement exhaustively: `first` and `second` must be
/// generated aliases of graph nodes, segments, or placed objects; `relation`
/// and `layers` carry no routing names.
fn unmap_ordered_statement(
    back: &HashMap<&str, &str>,
    allowed: &HashSet<String>,
    ordered: &mut OrderedStatement,
    field: &str,
) -> Result<(), String> {
    let OrderedStatement {
        first,
        second,
        relation: _,
        layers: _,
        __buffa_unknown_fields: _,
    } = ordered;
    unmap_kinded_alias(
        back,
        allowed,
        first,
        &format!("{field}.first"),
        "graph node, segment, or placed object",
    )?;
    unmap_kinded_alias(
        back,
        allowed,
        second,
        &format!("{field}.second"),
        "graph node, segment, or placed object",
    )?;
    Ok(())
}

/// Maps a validated room or free key bijectively through the proxy's own
/// renaming: generated aliases map via `back`, and non-alias decision keys
/// carried by a `Drawing` request stay verbatim.
fn map_room_key(back: &HashMap<&str, &str>, raw: &str) -> String {
    back.get(raw)
        .map_or_else(|| raw.to_string(), |orig| (*orig).to_string())
}

/// Strictly validates and unmaps `Drawn.choices`, returning the bijective
/// `raw_choice_key -> unmapped_choice_key` map used to unmap `Drawn.cuts_kept`.
fn unmap_choices(
    choices: &mut lowering::Choices,
    ctx: &UnmapContext,
    back: &HashMap<&str, &str>,
) -> Result<HashMap<String, String>, String> {
    let lowering::Choices {
        rooms,
        orders,
        sides,
        gaps,
        frame_gaps,
        sites,
        __buffa_unknown_fields: _,
    } = choices;

    let mut seen_raw_choices: HashSet<String> = HashSet::new();
    let mut raw_free_vias: HashMap<String, HashSet<String>> = HashMap::new();
    let mut choice_map: HashMap<String, String> = HashMap::new();
    let mut unmapped_choice_sources: HashMap<String, String> = HashMap::new();
    let mut free_map: HashMap<String, String> = HashMap::new();
    let mut unmapped_free_sources: HashMap<String, String> = HashMap::new();

    // 1. Validate raw room keys and memberships (no least-via rule):
    //    - On a `Drawing` request carrying a `Decision`, each room's `choice`
    //      must name a `Decision.choices` entry, every reported via must be a
    //      graph via alias drawn by that choice (i.e. it belongs to that
    //      choice's members AND that choice is the last `decision.choices`
    //      entry naming it, matching `realization::rooms_taken`), and `free`
    //      must match that choice's `free` key.
    //    - Otherwise (`First` / `Room` / `NeededRoom`), `choice` must be a
    //      generated alias for a via in that room's renamed membership, and
    //      each non-empty `free` must be a generated alias for a via in that
    //      free group's renamed membership.
    for (i, room) in rooms.iter().enumerate() {
        let lowering::RoomTaken {
            choice,
            vias,
            way: _,
            mode: _,
            free,
            stated: _,
            __buffa_unknown_fields: _,
        } = room;
        if vias.is_empty() {
            return Err(format!("choices.rooms[{i}]: empty vias"));
        }
        if !seen_raw_choices.insert(choice.clone()) {
            return Err(format!("choices.rooms[{i}]: duplicate choice {choice:?}"));
        }
        let mut room_vias: HashSet<&str> = HashSet::with_capacity(vias.len());
        for (j, via) in vias.iter().enumerate() {
            let lowering::RoomVia {
                via: via_name,
                net: _,
                cuts: _,
                __buffa_unknown_fields: _,
            } = via;
            unmap_alias_in_set(
                back,
                &ctx.via_aliases,
                via_name,
                &format!("choices.rooms[{i}].vias[{j}].via"),
                "via",
            )?;
            room_vias.insert(via_name.as_str());
        }

        if let Some(dec) = &ctx.decision_choices {
            let Some((dec_members, dec_free)) = dec.by_name.get(choice.as_str()) else {
                return Err(format!(
                    "choices.rooms[{i}].choice {choice:?} is not a choice key carried by \
                     drawing.decision"
                ));
            };
            for via_name in &room_vias {
                if !dec_members.contains(*via_name) {
                    return Err(format!(
                        "choices.rooms[{i}]: via {via_name:?} is not a member of decision \
                         choice {choice:?}"
                    ));
                }
                if let Some(winner) = dec.winner_by_via.get(*via_name)
                    && winner != choice
                {
                    return Err(format!(
                        "choices.rooms[{i}]: via {via_name:?} is drawn by later decision choice \
                         {winner:?}, not {choice:?}"
                    ));
                }
            }
            if free != dec_free {
                return Err(format!(
                    "choices.rooms[{i}].free {free:?} does not match decision choice \
                     {choice:?}'s free key {dec_free:?}"
                ));
            }
        } else {
            if !back.contains_key(choice.as_str()) || !room_vias.contains(choice.as_str()) {
                return Err(format!(
                    "choices.rooms[{i}].choice {choice:?} is not a generated alias for a via in \
                     its room's renamed membership"
                ));
            }
            if !free.is_empty() {
                raw_free_vias
                    .entry(free.clone())
                    .or_default()
                    .extend(room_vias.iter().map(|v| (*v).to_string()));
            }
        }

        let mapped_choice = map_room_key(back, choice);
        if let Some(prev_raw) = unmapped_choice_sources.get(&mapped_choice) {
            return Err(format!(
                "choices.rooms[{i}].choice {choice:?} maps to {mapped_choice:?}, colliding with \
                 {prev_raw:?} (custom decision keys must not reuse original routing names that \
                 generated aliases map back into)"
            ));
        }
        unmapped_choice_sources.insert(mapped_choice.clone(), choice.clone());
        choice_map.insert(choice.clone(), mapped_choice);

        if !free.is_empty() && !free_map.contains_key(free.as_str()) {
            let mapped_free = map_room_key(back, free);
            if let Some(prev_raw) = unmapped_free_sources.get(&mapped_free) {
                return Err(format!(
                    "choices.rooms[{i}].free {free:?} maps to {mapped_free:?}, colliding with \
                     {prev_raw:?} (custom decision keys must not reuse original routing names \
                     that generated aliases map back into)"
                ));
            }
            unmapped_free_sources.insert(mapped_free.clone(), free.clone());
            free_map.insert(free.clone(), mapped_free);
        }
    }

    if ctx.decision_choices.is_none() {
        for (raw_free, member_vias) in &raw_free_vias {
            if !back.contains_key(raw_free.as_str()) || !member_vias.contains(raw_free) {
                return Err(format!(
                    "choices.rooms free key {raw_free:?} is not a generated alias for a via in \
                     its free group's renamed membership"
                ));
            }
        }
    } else if let Some(dec) = &ctx.decision_choices {
        // Also register any `decision.choices` key whose vias were all drawn by
        // a later overlapping choice so `cuts_kept` referencing it still maps
        // bijectively.
        for key in &dec.choice_order {
            if !choice_map.contains_key(key.as_str()) {
                let mapped = map_room_key(back, key);
                if let Some(prev_raw) = unmapped_choice_sources.get(&mapped) {
                    return Err(format!(
                        "decision choice key {key:?} maps to {mapped:?}, colliding with \
                         {prev_raw:?} (custom decision keys must not reuse original routing \
                         names that generated aliases map back into)"
                    ));
                }
                unmapped_choice_sources.insert(mapped.clone(), key.clone());
                choice_map.insert(key.clone(), mapped);
            }
        }
    }

    // 2. Trailing stated `ONE_CUT` singleton rooms: `passes::choices_of`
    //    appends stated `single_cuts` choices in `BTreeSet` (via-name) order.
    //    For `First` requests, verify the trailing stated `ONE_CUT` suffix is
    //    contiguous singletons in strict renamed via order and restore original
    //    via order; for `Drawing` requests carrying a `Decision`, restore
    //    original via order only when the trailing suffix is already strictly
    //    ordered alias singletons (preserving any custom-ordered `Decision`).
    let is_stated_one = |r: &lowering::RoomTaken| r.stated && r.way == cut_choice::Way::ONE_CUT;
    let ones_start = rooms.iter().position(is_stated_one).unwrap_or(rooms.len());
    let restore_ones_order = if ctx.decision_choices.is_none() {
        for (i, room) in rooms[ones_start..].iter().enumerate() {
            if !is_stated_one(room) || room.vias.len() != 1 {
                return Err(format!(
                    "choices.rooms[{}]: non-singleton or non-single_cuts room after stated \
                     single_cuts suffix",
                    ones_start + i
                ));
            }
        }
        check_strictly_sorted(
            &rooms[ones_start..],
            |r| r.vias[0].via.as_str(),
            "choices.rooms trailing single_cuts",
        )?;
        ones_start < rooms.len()
    } else {
        ones_start < rooms.len()
            && rooms[ones_start..]
                .iter()
                .all(|r| is_stated_one(r) && r.vias.len() == 1 && r.choice == r.vias[0].via)
            && check_strictly_sorted(
                &rooms[ones_start..],
                |r| r.vias[0].via.as_str(),
                "choices.rooms trailing single_cuts",
            )
            .is_ok()
    };

    // 3. Apply the bijective renaming to `rooms`.
    for (i, room) in rooms.iter_mut().enumerate() {
        let lowering::RoomTaken {
            choice,
            vias,
            way: _,
            mode: _,
            free,
            stated: _,
            __buffa_unknown_fields: _,
        } = room;
        for (j, via) in vias.iter_mut().enumerate() {
            let lowering::RoomVia {
                via: via_name,
                net: _,
                cuts: _,
                __buffa_unknown_fields: _,
            } = via;
            unmap_kinded_alias(
                back,
                &ctx.via_aliases,
                via_name,
                &format!("choices.rooms[{i}].vias[{j}].via"),
                "via",
            )?;
        }
        *choice = choice_map
            .get(choice.as_str())
            .cloned()
            .expect("validated room choice");
        if !free.is_empty() {
            *free = free_map
                .get(free.as_str())
                .cloned()
                .expect("validated room free key");
        }
    }
    if restore_ones_order {
        rooms[ones_start..].sort_by(|a, b| a.vias[0].via.cmp(&b.vias[0].via));
    }

    // 4. Unmap `orders`.
    for (i, order_taken) in orders.iter_mut().enumerate() {
        let lowering::OrderTaken {
            order,
            open: _,
            stated: _,
            __buffa_unknown_fields: _,
        } = order_taken;
        if let Some(ordered) = order.as_option_mut() {
            unmap_ordered_statement(
                back,
                &ctx.order_item_aliases,
                ordered,
                &format!("choices.orders[{i}].order"),
            )?;
        }
    }

    // 5. Unmap `sides` and canonicalize by original names so `draw --choices`
    //    and `Drawn.choices.sides` do not depend on alias ordering.
    for (i, side) in sides.iter_mut().enumerate() {
        let lowering::SideTaken {
            via,
            layer: _,
            other,
            relation: _,
            shape: _,
            __buffa_unknown_fields: _,
        } = side;
        unmap_kinded_alias(
            back,
            &ctx.via_aliases,
            via,
            &format!("choices.sides[{i}].via"),
            "via",
        )?;
        unmap_order_item_or_existing(
            back,
            &ctx.order_item_aliases,
            other,
            &format!("choices.sides[{i}].other"),
        )?;
    }
    sides.sort_by(|a, b| {
        (
            a.via.as_str(),
            a.layer.as_str(),
            a.other.as_str(),
            a.shape,
            a.relation.to_i32(),
        )
            .cmp(&(
                b.via.as_str(),
                b.layer.as_str(),
                b.other.as_str(),
                b.shape,
                b.relation.to_i32(),
            ))
    });

    // 6. Validate `gaps` (accepting every frame label permitted by the proto,
    //    including undeclared `row.frame` labels like `"implicit-frame"` when
    //    `rows.frames` is empty) and `frame_gaps`.
    for (i, gap) in gaps.iter().enumerate() {
        let lowering::GapTaken {
            upper,
            lower,
            frame,
            nm: _,
            stated: _,
            __buffa_unknown_fields: _,
        } = gap;
        if !ctx.kept_rows.contains(upper) {
            return Err(format!(
                "choices.gaps[{i}].upper: {upper:?} is not a kept row"
            ));
        }
        if !ctx.kept_rows.contains(lower) {
            return Err(format!(
                "choices.gaps[{i}].lower: {lower:?} is not a kept row"
            ));
        }
        if !frame.is_empty() && !ctx.kept_gap_frames.contains(frame) {
            return Err(format!(
                "choices.gaps[{i}].frame: {frame:?} is not a frame label of the request"
            ));
        }
    }
    for (i, gap) in frame_gaps.iter().enumerate() {
        let lowering::FrameGapTaken {
            left,
            right,
            nm: _,
            stated: _,
            __buffa_unknown_fields: _,
        } = gap;
        if !ctx.kept_declared_frames.contains(left) {
            return Err(format!(
                "choices.frame_gaps[{i}].left: {left:?} is not a declared frame"
            ));
        }
        if !ctx.kept_declared_frames.contains(right) {
            return Err(format!(
                "choices.frame_gaps[{i}].right: {right:?} is not a declared frame"
            ));
        }
    }

    // 7. Unmap each site's name; an alternative's name is the site's own,
    //    which the renaming keeps.
    for (i, choice) in sites.iter_mut().enumerate() {
        let lowering::SiteChoice {
            site,
            alternative: _,
            __buffa_unknown_fields: _,
        } = choice;
        unmap_kinded_alias(
            back,
            &ctx.site_aliases,
            site,
            &format!("choices.sites[{i}].site"),
            "site",
        )?;
    }

    Ok(choice_map)
}

/// Exhaustively classifies every field of `Drawn` into mapped (`draw`'s cell,
/// `finish`, `--placed`, `--choices`, authored physical interfaces, and
/// provenance contract), passed through (geometry, nets, layers, devices, or
/// scalars carrying no routing names), or cleared (diagnostic trace and
/// synthetic owner strings never read by `draw`).
fn unmap_drawn(drawn: &mut lowering::Drawn, ctx: &UnmapContext) -> Result<(), String> {
    let back: HashMap<&str, &str> = ctx
        .names
        .iter()
        .map(|(old, new)| (new.as_str(), old.as_str()))
        .collect();

    let lowering::Drawn {
        // Cleared diagnostic trace fields never read by `draw`:
        decided_points,
        access_bounds,
        orders,
        discovery,
        // Geometry kept for `draw`, `.owner` cleared:
        end_rooms,
        // Strictly validated and unmapped (`draw` / `finish` / `--choices` /
        // `--placed` / authored interfaces / provenance):
        points,
        runs,
        shapes,
        to_edges,
        cuts_kept,
        vias_found,
        named_cuts,
        single_vias,
        orders_found,
        choices,
        // Passed through (no routing names):
        pins,
        meeting,
        kept,
        constraints: _,
        objective,
        decided,
        work: _,
        __buffa_unknown_fields: _,
    } = drawn;

    // 1. Validate and unmap `choices` first to obtain the bijective choice-key
    //    map for `cuts_kept`.
    let choice_map = match choices.as_option_mut() {
        Some(choices_msg) => unmap_choices(choices_msg, ctx, &back)?,
        None => HashMap::new(),
    };

    // 2. Unmap the remaining `draw`-consumed fields strictly.
    check_strictly_sorted(points, |p| p.name.as_str(), "drawn.points")?;
    for (i, point) in points.iter_mut().enumerate() {
        let lowering::DrawnPoint {
            name,
            x: _,
            y: _,
            __buffa_unknown_fields: _,
        } = point;
        unmap_kinded_alias(
            &back,
            &ctx.node_aliases,
            name,
            &format!("drawn.points[{i}].name"),
            "node",
        )?;
    }
    points.sort_by(|a, b| a.name.cmp(&b.name));

    for (i, run) in runs.iter_mut().enumerate() {
        let lowering::Run {
            name,
            segments,
            __buffa_unknown_fields: _,
        } = run;
        unmap_kinded_alias(
            &back,
            &ctx.segment_aliases,
            name,
            &format!("drawn.runs[{i}].name"),
            "segment",
        )?;
        for (j, segment) in segments.iter_mut().enumerate() {
            unmap_kinded_alias(
                &back,
                &ctx.segment_aliases,
                segment,
                &format!("drawn.runs[{i}].segments[{j}]"),
                "segment",
            )?;
        }
    }

    for (i, owned) in shapes.iter_mut().enumerate() {
        let lowering::Owned {
            owner,
            shape,
            __buffa_unknown_fields: _,
        } = owned;
        if owner.starts_with('$') {
            owner.clear();
        } else {
            unmap_kinded_alias(
                &back,
                &ctx.shape_owner_aliases,
                owner,
                &format!("drawn.shapes[{i}].owner"),
                "graph node or segment",
            )?;
        }
        if let Some(s) = shape.as_option() {
            check_shape_fields(s);
        }
    }

    for (i, to_edge) in to_edges.iter_mut().enumerate() {
        let lowering::ToEdge {
            segment,
            side: _,
            shape,
            __buffa_unknown_fields: _,
        } = to_edge;
        unmap_kinded_alias(
            &back,
            &ctx.segment_aliases,
            segment,
            &format!("drawn.to_edges[{i}].segment"),
            "segment",
        )?;
        if let Some(s) = shape.as_option() {
            check_shape_fields(s);
        }
    }

    for (i, cut_kept) in cuts_kept.iter_mut().enumerate() {
        let lowering::CutKept {
            choice,
            why: _,
            __buffa_unknown_fields: _,
        } = cut_kept;
        *choice = choice_map.get(choice.as_str()).cloned().ok_or_else(|| {
            format!("drawn.cuts_kept[{i}].choice {choice:?} does not match any room choice")
        })?;
    }

    check_strictly_sorted(vias_found, |v| v.as_str(), "drawn.vias_found")?;
    for (i, via) in vias_found.iter_mut().enumerate() {
        unmap_kinded_alias(
            &back,
            &ctx.via_aliases,
            via,
            &format!("drawn.vias_found[{i}]"),
            "via",
        )?;
    }
    vias_found.sort();

    check_non_decreasing(
        named_cuts,
        |c| {
            let layer = c.cut.as_option().map_or("", |s| s.layer.as_str());
            (c.via.as_str(), layer)
        },
        "drawn.named_cuts",
    )?;
    for (i, named_cut) in named_cuts.iter_mut().enumerate() {
        // The lowering's cuts are its vias' alone, never a row's head's.
        let NamedCut {
            via,
            cut,
            head: _,
            __buffa_unknown_fields: _,
        } = named_cut;
        unmap_kinded_alias(
            &back,
            &ctx.via_aliases,
            via,
            &format!("drawn.named_cuts[{i}].via"),
            "via",
        )?;
        if let Some(s) = cut.as_option() {
            check_shape_fields(s);
        }
    }
    named_cuts.sort_by(|a, b| {
        let a_layer = a.cut.as_option().map_or("", |s| s.layer.as_str());
        let b_layer = b.cut.as_option().map_or("", |s| s.layer.as_str());
        (&a.via, a_layer).cmp(&(&b.via, b_layer))
    });

    check_non_decreasing(
        single_vias,
        |c| {
            let layer = c.cut.as_option().map_or("", |s| s.layer.as_str());
            (c.via.as_str(), layer)
        },
        "drawn.single_vias",
    )?;
    for (i, single) in single_vias.iter_mut().enumerate() {
        // The lowering's cuts are its vias' alone, never a row's head's.
        let NamedCut {
            via,
            cut,
            head: _,
            __buffa_unknown_fields: _,
        } = single;
        unmap_kinded_alias(
            &back,
            &ctx.via_aliases,
            via,
            &format!("drawn.single_vias[{i}].via"),
            "via",
        )?;
        if let Some(s) = cut.as_option() {
            check_shape_fields(s);
        }
    }
    single_vias.sort_by(|a, b| {
        let a_layer = a.cut.as_option().map_or("", |s| s.layer.as_str());
        let b_layer = b.cut.as_option().map_or("", |s| s.layer.as_str());
        (&a.via, a_layer).cmp(&(&b.via, b_layer))
    });

    for (i, statement) in orders_found.iter_mut().enumerate() {
        let Statement {
            kind,
            __buffa_unknown_fields: _,
        } = statement;
        let Some(Stated::Ordered(ordered)) = kind.as_mut() else {
            return Err(format!(
                "drawn.orders_found[{i}]: expected Ordered statement"
            ));
        };
        unmap_ordered_statement(
            &back,
            &ctx.order_item_aliases,
            ordered,
            &format!("drawn.orders_found[{i}]"),
        )?;
    }

    // 3. Verify pass-through fields contain no unexpected routing-name carriers.
    for pin in pins.iter() {
        let lowering::NetShape {
            net: _,
            shape,
            __buffa_unknown_fields: _,
        } = pin;
        if let Some(s) = shape.as_option() {
            check_shape_fields(s);
        }
    }
    for m in meeting.iter() {
        let lowering::Meeting {
            side: _,
            shape,
            unexported: _,
            __buffa_unknown_fields: _,
        } = m;
        if let Some(s) = shape.as_option() {
            check_shape_fields(s);
        }
    }
    for (i, statement) in kept.iter().enumerate() {
        let Statement {
            kind,
            __buffa_unknown_fields: _,
        } = statement;
        match kind {
            Some(Stated::Spaced(_) | Stated::Widened(_) | Stated::SameMetal(_)) => {}
            other => {
                return Err(format!(
                    "drawn.kept[{i}]: unexpected statement kind {other:?}"
                ));
            }
        }
    }
    if let Some(obj) = objective.as_option() {
        check_objective_fields(obj);
    }
    if let Some(dec) = decided.as_option() {
        check_decided_levels_fields(dec);
    }

    // 4. Clear owner metadata and diagnostic trace fields never read by `draw`.
    for owned in end_rooms.iter_mut() {
        let lowering::Owned {
            owner,
            shape,
            __buffa_unknown_fields: _,
        } = owned;
        owner.clear();
        if let Some(s) = shape.as_option() {
            check_shape_fields(s);
        }
    }
    decided_points.clear();
    access_bounds.clear();
    orders.clear();
    if let Some(d) = discovery.as_option_mut() {
        *d = lowering::Discovery::default();
    }

    Ok(())
}

fn unmap_result(bytes: &[u8], ctx: &UnmapContext) -> Result<Vec<u8>, String> {
    let mut outcome = build_decode::decode::<lowering::Result>(bytes)
        .map_err(|error| format!("can't decode Result: {error}"))?;
    let lowering::Result {
        result,
        limits: _,
        __buffa_unknown_fields: _,
    } = &mut outcome;
    match result {
        Some(result::Result::Drawn(drawn)) => {
            unmap_drawn(drawn, ctx)?;
            Ok(outcome.encode_to_vec())
        }
        Some(
            result::Result::Decision(_)
            | result::Result::Room(_)
            | result::Result::NoRoom(_)
            | result::Result::Failure(_),
        )
        | None => Ok(bytes.to_vec()),
    }
}

fn record_call(
    dir: &Path,
    request: &[u8],
    flags: &[OsString],
    result: Option<&[u8]>,
) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut n: usize = 0;
    loop {
        let req_path = dir.join(format!("{n}.request.binpb"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&req_path)
        {
            Ok(mut file) => {
                file.write_all(request)?;
                file.flush()?;
                let mut flag_bytes = Vec::new();
                for flag in flags {
                    flag_bytes.extend_from_slice(flag.as_bytes());
                    flag_bytes.push(b'\n');
                }
                std::fs::write(dir.join(format!("{n}.flags.txt")), flag_bytes)?;
                if let Some(bytes) = result {
                    std::fs::write(dir.join(format!("{n}.result.binpb")), bytes)?;
                }
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                n += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let config = match parse_args(&argv) {
        Ok(config) => config,
        Err(words) => {
            eprintln!("lower_proxy: {words}");
            return ExitCode::from(2);
        }
    };

    let mut input = Vec::new();
    if let Err(error) = io::stdin().read_to_end(&mut input) {
        eprintln!("lower_proxy: can't read stdin: {error}");
        return ExitCode::from(4);
    }

    let (forwarded, unmap_ctx) = match rewrite_request(&input, config.completion, config.rename) {
        Ok(pair) => pair,
        Err(words) => {
            eprintln!("lower_proxy: {words}");
            return ExitCode::from(1);
        }
    };

    let mut child = match Command::new(&config.real_lower)
        .args(&config.lower_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            eprintln!("lower_proxy: can't spawn {:?}: {error}", config.real_lower);
            return ExitCode::from(4);
        }
    };

    let stdin_writer = {
        let mut child_stdin = child.stdin.take().expect("piped stdin");
        let payload = forwarded.clone();
        std::thread::spawn(move || -> io::Result<()> {
            match child_stdin.write_all(&payload) {
                Ok(()) => child_stdin.flush(),
                Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
                Err(error) => Err(error),
            }
        })
    };

    let output = match child.wait_with_output() {
        Ok(output) => output,
        Err(error) => {
            eprintln!("lower_proxy: can't wait for real lower: {error}");
            return ExitCode::from(4);
        }
    };
    if let Ok(Err(error)) = stdin_writer.join() {
        eprintln!("lower_proxy: can't write request to real lower: {error}");
        return ExitCode::from(4);
    }

    let recorded_result = output.status.success().then_some(output.stdout.as_slice());
    let recorded_flags = &config.lower_args[..config.lower_args.len() - 2];
    if let Err(error) = record_call(
        &config.record_dir,
        &forwarded,
        recorded_flags,
        recorded_result,
    ) {
        eprintln!(
            "lower_proxy: can't record call into {}: {error}",
            config.record_dir.display()
        );
        return ExitCode::from(4);
    }

    let stdout_bytes = if output.status.success()
        && let Some(ctx) = unmap_ctx.as_ref()
    {
        match unmap_result(&output.stdout, ctx) {
            Ok(unmapped) => unmapped,
            Err(words) => {
                eprintln!("lower_proxy: can't unmap Result: {words}");
                return ExitCode::from(1);
            }
        }
    } else {
        output.stdout
    };

    if let Err(error) = io::stderr().write_all(&output.stderr) {
        eprintln!("lower_proxy: can't write stderr: {error}");
        return ExitCode::from(4);
    }
    if let Err(error) = io::stdout().write_all(&stdout_bytes) {
        eprintln!("lower_proxy: can't write stdout: {error}");
        return ExitCode::from(4);
    }

    if let Some(code) = output.status.code() {
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    if let Some(sig) = output.status.signal() {
        // SAFETY: restoring the default handler and re-raising the child's
        // terminating signal preserves exact wait-status semantics for the
        // parent (`draw` / test).
        unsafe {
            signal(sig, SIG_DFL);
            kill(std::process::id() as c_int, sig);
        }
    }
    ExitCode::from(1)
}
