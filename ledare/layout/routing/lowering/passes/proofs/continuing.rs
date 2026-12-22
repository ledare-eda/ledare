// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The segments that continue a rail or a checked strip (`continuing`):
//! what each continues, how wide it is so, and where the continuations
//! start and meet (`ContinuationAnchor`).

use std::collections::{BTreeSet, HashMap, HashSet};

use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Graph, Node, Pin, Segment};
use lowered_rows::EndSide;
use placing::um;
use request::Request;
use routing_ir::horizontal;
use shapes::Shape;
use tech::Tech;

use super::{Error, direction};

/// Per-segment contributing continuation sources, preserving every origin where
/// opposing continuation traces meet on a shared straight path.
pub type Continued = Ordered<String, Vec<String>>;

/// Returns whether any continuation source recorded in `continued` for
/// `segment` matches a resolved exported source identity in `exported_sources`.
pub fn continues_exported_source(
    continued: &Continued,
    segment: &str,
    exported_sources: &BTreeSet<&str>,
) -> bool {
    continued.get(segment).is_some_and(|sources| {
        sources
            .iter()
            .any(|source| exported_sources.contains(source.as_str()))
    })
}

/// One resolved continuation anchor at a requesting terminal (`Pin.continues`)
/// or legacy rail-continuing start (`Segment.continues`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContinuationAnchor {
    /// Pin node name in `Graph.nodes` that anchors this end.
    pub pin: String,
    /// Contact source name in `Rows` (e.g. `"cells.X1.vdd"` or `"tap.rail"`).
    pub source: String,
    /// Human-readable offer label for diagnostics.
    pub offer_label: String,
    /// Transformed strip rectangle in placed layout coordinates.
    pub strip: Rect,
    /// True when the strip runs vertically (`"up"`/`"down"`); false when horizontal.
    pub upright: bool,
    /// Layer of the strip and continued segments.
    pub layer: String,
    /// Outward direction leaving `pin` into the continued straight path.
    pub outward: &'static str,
    /// First segment leaving `pin` along `outward`.
    pub first_segment: String,
    /// Width across the strip in integer nm.
    pub width: i64,
    /// Full-width depth along the strip in integer nm.
    pub depth: i128,
    /// True when requested via `Pin.continues`; false for legacy `Segment.continues`.
    pub from_pin: bool,
    /// Ordered segment names along the traced straight path starting from `pin`.
    pub path_segments: Vec<String>,
    /// Opposing anchor pin met by this trace, with the number of segments between them.
    pub meets_pin: Option<(String, usize)>,
}

/// Where a segment that continues a rail ends: the rail that it continues,
/// which way, how far across its length the rail is and its layer.
/// Direction enum as a lowercase word, as refusals write it.
fn dir_word(dir: Direction) -> &'static str {
    match dir {
        Direction::RIGHT => "right",
        Direction::LEFT => "left",
        Direction::UP => "up",
        Direction::DOWN => "down",
        Direction::DIRECTION_UNSPECIFIED => panic!("a segment of no direction"),
    }
}

/// Opposite cardinal direction of `dir`.
fn opposite_dir(dir: &'static str) -> &'static str {
    match dir {
        "right" => "left",
        "left" => "right",
        "up" => "down",
        _ => "up",
    }
}

fn dir_to_end_side(dir: &'static str) -> EndSide {
    match dir {
        "left" => EndSide::Left,
        "right" => EndSide::Right,
        "up" => EndSide::Top,
        _ => EndSide::Bottom,
    }
}

/// Records a continuation request on `(source, out_end)` by `pin_name`, refusing
/// duplicate requests on the same offered end across both `Pin.continues` and
/// legacy `Segment.continues` syntax.
fn register_continuation_end(
    seen: &mut HashMap<(String, EndSide), String>,
    source: &str,
    out_end: EndSide,
    pin_name: &str,
    offer_label: &str,
) -> Result<(), Error> {
    if let Some(prev_pin) = seen.get(&(source.to_string(), out_end)) {
        if prev_pin != pin_name {
            let mut pair = [prev_pin.clone(), pin_name.to_string()];
            pair.sort();
            return Err(Error::Layout(format!(
                "{} and {} both request a continuation from the {} end of {offer_label}; each \
                 offered end takes at most one continuation request",
                pair[0],
                pair[1],
                out_end.name(),
            )));
        }
    } else {
        seen.insert((source.to_string(), out_end), pin_name.to_string());
    }
    Ok(())
}

/// Resolved strip offer for a requesting terminal (`Pin.continues == true`).
struct ResolvedOffer {
    strip: Rect,
    upright: bool,
    layer: String,
    offered_ends: BTreeSet<EndSide>,
    offer_label: String,
    checked_site: bool,
}

impl ResolvedOffer {
    /// How far the strip is across its length, in nm, which the wire takes as
    /// its width.
    fn across(&self) -> i128 {
        lowered_rows::across(&self.strip, self.upright)
    }

    /// How far the strip is along its length, in nm.
    fn depth(&self) -> i128 {
        lowered_rows::across(&self.strip, !self.upright)
    }

    /// The width of a wire that continues the strip from `pin_name`, on a grid
    /// of `step` for a width: refused where no wire is as wide, or where the
    /// strip is too short to anchor one.
    fn wire_width(&self, pin_name: &str, step: i128) -> Result<i64, Error> {
        let (across, depth) = (self.across(), self.depth());
        if !in_steps(across, step) {
            return Err(Error::Layout(format!(
                "{pin_name}: continues {}, which is {} um across, an odd number of grid steps, \
                 which a wire centred on grid points cannot match",
                self.offer_label,
                um(across)
            )));
        }
        let Ok(width) = i64::try_from(across) else {
            return Err(Error::Layout(format!(
                "{pin_name}: continues {}, which is {} um across, past the 64 bits of a wire's \
                 width",
                self.offer_label,
                um(across)
            )));
        };
        if 2 * depth < across {
            return Err(Error::Layout(format!(
                "{pin_name}: continues {}, which is {} um deep, under half its width ({} um): \
                 continuation anchoring requires full-width depth of at least half the width",
                self.offer_label,
                um(depth),
                um(across)
            )));
        }
        Ok(width)
    }
}

/// Whether `across` is a whole number of `step`s.
fn in_steps(across: i128, step: i128) -> bool {
    -floor_div_wide(-across, step) * step == across
}

/// One traced origin applied to a segment on a continued straight path.
#[derive(Clone, Debug)]
struct TracedOrigin {
    pin: String,
    source: String,
    offer_label: String,
    across: i128,
    layer: String,
    from_pin: bool,
    legacy_along: Option<i128>,
}

/// Propagated legacy `Segment.continues` origin along a chain.
#[derive(Clone, Debug)]
struct LegacyOrigin {
    pin: String,
    source: String,
    dir: &'static str,
    across: i128,
    layer: String,
    along: Option<i128>,
    from_explicit_pin: bool,
}

/// `graph` with each segment that continues a checked offered strip
/// (`Pin.continues`) or a legacy rail (`Segment.continues`) sized to the
/// strip's transverse width, every contributing origin recorded per segment,
/// and one [`ContinuationAnchor`] per requesting terminal / rail start.
pub(super) fn continuing(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    terminals: &mut Ordered<String, Shape>,
    alias: &Ordered<String, String>,
    tech: &Tech,
) -> Result<(Graph, Continued, Vec<ContinuationAnchor>), Error> {
    let given = Given::of(request, graph, nodes, alias, tech);
    given.rail_pins_checked(terminals)?;
    let mut traced = Traced::default();
    let pins = given.pins_continued(terminals, &mut traced)?;
    let legacy = given.segments_continued(terminals, &pins)?;
    traced.take_legacy(&legacy)?;
    let (segments, continued) = given.widened(terminals, &legacy, &mut traced)?;
    Ok((
        Graph {
            segments,
            ..graph.clone()
        },
        continued,
        traced.met(),
    ))
}

/// What the requests to continue have found, of both forms alike
/// (`Pin.continues` and legacy `Segment.continues`), so that mixed syntax
/// feeds the exact same duplicate-end, layer/width conflict, and anchor checks.
#[derive(Default)]
struct Traced {
    /// The origins that reach each segment, in the order of their requests.
    origins: HashMap<String, Vec<TracedOrigin>>,
    /// The pin that asks for each offered end, by its source.
    asked: HashMap<(String, EndSide), String>,
    /// Each anchor, with the pin at which its path stops, if one does.
    anchors: Vec<(ContinuationAnchor, Option<String>)>,
}

impl Traced {
    /// Check duplicate offered-end requests for legacy starts against all
    /// previously registered ends (both `Pin.continues` and legacy), and merge
    /// every legacy segment's origin into the unified `origins` map.
    fn take_legacy(&mut self, legacy: &Legacy) -> Result<(), Error> {
        let mut registered: HashSet<&str> = HashSet::new();
        for (seg_name, origin) in legacy.found.iter() {
            if origin.from_explicit_pin {
                continue;
            }
            if registered.insert(&origin.pin) {
                register_continuation_end(
                    &mut self.asked,
                    &origin.source,
                    dir_to_end_side(origin.dir),
                    &origin.pin,
                    &origin.source,
                )?;
            }
            self.origins
                .entry(seg_name.clone())
                .or_default()
                .push(TracedOrigin {
                    pin: origin.pin.clone(),
                    source: origin.source.clone(),
                    offer_label: origin.source.clone(),
                    across: origin.across,
                    layer: origin.layer.clone(),
                    from_pin: false,
                    legacy_along: origin.along,
                });
        }
        Ok(())
    }

    /// The anchors, opposing ones met along traced continuation paths linked
    /// (both explicit `Pin.continues` and mixed explicit/legacy bridges).
    fn met(self) -> Vec<ContinuationAnchor> {
        let outward: HashMap<String, &'static str> = self
            .anchors
            .iter()
            .map(|(a, _)| (a.pin.clone(), a.outward))
            .collect();
        self.anchors
            .into_iter()
            .map(|(mut anchor, stopped)| {
                if let Some(dest_pin) = stopped
                    && outward.get(&dest_pin) == Some(&opposite_dir(anchor.outward))
                {
                    anchor.meets_pin = Some((dest_pin, anchor.path_segments.len()));
                }
                anchor
            })
            .collect()
    }
}

/// The legacy `Segment.continues == true` requests, each marked segment with
/// the rail that it continues.
#[derive(Default)]
struct Legacy {
    /// Each marked segment's origin, a chain's after the segment before it.
    found: Ordered<String, LegacyOrigin>,
    /// The origins of the segments that end at each node.
    ends: HashMap<String, Vec<LegacyOrigin>>,
    /// The segments of the chain from each legacy start, by its pin.
    chains: HashMap<String, Vec<String>>,
}

impl Legacy {
    /// Takes that `s` continues `origin`.
    fn take(&mut self, s: &Segment, origin: LegacyOrigin) {
        if !origin.from_explicit_pin {
            self.chains
                .entry(origin.pin.clone())
                .or_default()
                .push(s.name.clone());
        }
        self.found.insert(s.name.clone(), origin.clone());
        self.ends.entry(s.end.clone()).or_default().push(origin);
    }

    /// Gives each other segment of `marked` the origin of the one that ends
    /// where it starts, once every marked segment that ends there has its own;
    /// refused where none does, or more than one, or where it turns off or
    /// changes the layer.
    fn propagate(&mut self, marked: &[&Segment]) -> Result<(), Error> {
        let mut incoming_count: HashMap<&str, usize> = HashMap::new();
        for s in marked {
            *incoming_count.entry(s.end.as_str()).or_default() += 1;
        }
        let mut pending: Vec<&Segment> = marked
            .iter()
            .copied()
            .filter(|s| !self.found.contains_key(s.name.as_str()))
            .collect();
        while let Some(&s) = pending.first() {
            let following: Vec<&Segment> = pending
                .iter()
                .copied()
                .filter(|s| {
                    self.ends.get(&s.start).is_some_and(|inc| {
                        inc.len() == incoming_count.get(s.start.as_str()).copied().unwrap_or(0)
                    })
                })
                .collect();
            if following.is_empty() {
                if let Some(orphan) = pending
                    .iter()
                    .copied()
                    .find(|s| !self.ends.contains_key(&s.start))
                {
                    return Err(Error::Layout(format!(
                        "{}: continues a rail, but its start, {}, is no terminal's pin, nor the \
                         end of a segment that continues one",
                        orphan.name, orphan.start
                    )));
                }
                return Err(Error::Layout(format!(
                    "{}: continues a rail from {}, where {} rail continuations already meet",
                    s.name,
                    s.start,
                    incoming_count.get(s.start.as_str()).copied().unwrap_or(0)
                )));
            }
            for s in following {
                let origin = self.followed(s)?;
                self.take(s, origin);
            }
            pending.retain(|s| !self.found.contains_key(s.name.as_str()));
        }
        Ok(())
    }

    /// The origin that `s` takes on from the segments that end where it starts.
    fn followed(&self, s: &Segment) -> Result<LegacyOrigin, Error> {
        let incoming = &self.ends[&s.start];
        if incoming.len() > 1 {
            return Err(Error::Layout(format!(
                "{}: continues a rail from {}, where {} rail continuations already meet",
                s.name,
                s.start,
                incoming.len()
            )));
        }
        let prev = incoming[0].clone();
        if direction(s) != prev.dir {
            return Err(Error::Layout(format!(
                "{}: continues {} {}, from the end of a segment that continues it {}: a rail \
                 is continued along it, one way",
                s.name,
                prev.source,
                direction(s),
                prev.dir
            )));
        }
        if s.layer != prev.layer {
            return Err(Error::Layout(format!(
                "{}: continues {}, a rail on {}, on {}: a rail is continued on its own layer",
                s.name, prev.source, prev.layer, s.layer
            )));
        }
        Ok(LegacyOrigin {
            along: None,
            ..prev
        })
    }
}

/// What the requests to continue are read of, the graph and its request.
struct Given<'a> {
    graph: &'a Graph,
    nodes: &'a Ordered<String, Node>,
    alias: &'a Ordered<String, String>,
    /// Each rail's source, its contact, and whether it stands upright.
    rails: HashMap<&'a str, (&'a lowered_rows::Contact, bool)>,
    /// Every contact of the rows, by its source.
    contacts: HashMap<&'a str, &'a lowered_rows::Contact>,
    /// The first via standing at each node, so that one at a requesting
    /// continuation pin is refused.
    vias_at: HashMap<&'a str, &'a str>,
    /// Two grid steps, in which a wire centred on grid points is wide.
    step: i128,
}

impl<'a> Given<'a> {
    fn of(
        request: &'a Request,
        graph: &'a Graph,
        nodes: &'a Ordered<String, Node>,
        alias: &'a Ordered<String, String>,
        tech: &Tech,
    ) -> Given<'a> {
        let native = request.placed.native_rows.as_ref();
        let mut vias_at: HashMap<&str, &str> = HashMap::new();
        for n in &graph.nodes {
            if let Some(Kind::Via(v)) = &n.kind
                && let Some(at) = v.at.as_deref()
            {
                vias_at.entry(at).or_insert(v.name.as_str());
            }
        }
        Given {
            graph,
            nodes,
            alias,
            rails: native
                .iter()
                .flat_map(|native| native.rails())
                .map(|(c, upright)| (c.name.as_str(), (c, upright)))
                .collect(),
            contacts: native
                .iter()
                .flat_map(|native| native.rows.iter())
                .flat_map(|r| r.contacts.iter().chain(r.rail.iter()))
                .map(|c| (c.name.as_str(), c))
                .collect(),
            vias_at,
            step: 2 * i128::from(tech.grid()),
        }
    }

    /// The point at which node `n` stands, as the graph's alias names it.
    fn root<'n>(&self, n: &'n str) -> &'n str
    where
        'a: 'n,
    {
        self.alias.get(n).map_or(n, String::as_str)
    }

    /// A pin of a rail lands on the rail's metal, which everything that
    /// takes a rail's pin as the rail reads: its terminal is the rail's.
    fn rail_pins_checked(&self, terminals: &Ordered<String, Shape>) -> Result<(), Error> {
        for (name, n) in self.nodes.iter() {
            let Some(Kind::Pin(pin)) = &n.kind else {
                continue;
            };
            let (Some((rail, _)), Some(terminal)) =
                (self.rails.get(pin.source.as_str()), terminals.get(name))
            else {
                continue;
            };
            let (own, theirs) = (&rail.shape, terminal);
            if (&own.layer, &own.net, own.rect) != (&theirs.layer, &theirs.net, theirs.rect) {
                return Err(Error::Layout(format!(
                    "{name}: a pin of {}, a rail of {} on {} at {}, but its pin is of {} on {} at \
                     {}: a rail's pin is the rail's metal",
                    pin.source, own.net, own.layer, own.rect, theirs.net, theirs.layer, theirs.rect
                )));
            }
        }
        Ok(())
    }

    /// Validate every requesting terminal (`Pin.continues == true`) and trace
    /// its straight path before `straight_runs` width grouping; and give each
    /// checked site's terminal the strip as its metal, once every request is
    /// read. Each request's origin by its pin, for the segments that are
    /// marked from there too.
    fn pins_continued(
        &self,
        terminals: &mut Ordered<String, Shape>,
        traced: &mut Traced,
    ) -> Result<HashMap<String, LegacyOrigin>, Error> {
        let mut origins: HashMap<String, LegacyOrigin> = HashMap::new();
        let mut checked_strip_updates: Vec<(String, Rect)> = Vec::new();
        for (pin_name, n) in self.nodes.iter() {
            let Some(Kind::Pin(pin)) = &n.kind else {
                continue;
            };
            if !pin.continues {
                continue;
            }
            let Some(terminal) = terminals.get(pin_name.as_str()) else {
                continue;
            };
            let offer = self.offered(pin_name, pin, terminal)?;
            if offer.checked_site {
                checked_strip_updates.push((pin_name.clone(), offer.strip));
            }
            let origin = self.pin_continued(terminals, pin_name, pin, offer, traced)?;
            origins.insert(pin_name.clone(), origin);
        }
        for (pin_name, strip) in checked_strip_updates {
            if let Some(t) = terminals.get_mut(pin_name.as_str()) {
                t.rect = strip;
            }
        }
        Ok(origins)
    }

    /// The strip that the source of `pin` offers to continue: a checked site's
    /// as its interface states it, or a rail's metal, by both of its ends;
    /// refused where it offers none.
    fn offered(&self, pin_name: &str, pin: &Pin, terminal: &Shape) -> Result<ResolvedOffer, Error> {
        if let Some(&contact) = self.contacts.get(pin.source.as_str()) {
            if contact.checked_site.is_some() {
                let Some(offer) = contact.continuable.as_ref() else {
                    let label = if contact.name.is_empty() {
                        pin.source.clone()
                    } else {
                        contact.name.clone()
                    };
                    return Err(Error::Layout(format!(
                        "{pin_name}: requests a continuation of {label}, which does not offer \
                         `continuable(...)` on its physical interface"
                    )));
                };
                if contact.shape.layer != terminal.layer || contact.shape.net != terminal.net {
                    return Err(Error::Layout(format!(
                        "{pin_name}: continuation of {} on {} disagrees with terminal on {}",
                        offer.label(&pin.source),
                        contact.shape.layer,
                        terminal.layer
                    )));
                }
                Ok(ResolvedOffer {
                    strip: offer.strip,
                    upright: offer.upright,
                    layer: contact.shape.layer.clone(),
                    offered_ends: offer.ends.clone(),
                    offer_label: offer.label(&pin.source),
                    checked_site: true,
                })
            } else if let Some(&(rail, upright)) = self.rails.get(pin.source.as_str()) {
                let offered_ends = if upright {
                    BTreeSet::from([EndSide::Top, EndSide::Bottom])
                } else {
                    BTreeSet::from([EndSide::Left, EndSide::Right])
                };
                Ok(ResolvedOffer {
                    strip: rail.shape.rect,
                    upright,
                    layer: rail.shape.layer.clone(),
                    offered_ends,
                    offer_label: pin.source.clone(),
                    checked_site: false,
                })
            } else {
                Err(Error::Layout(format!(
                    "{pin_name}: requests a continuation of {}, which offers no continuation \
                     (neither a checked `continuable(...)` site nor a rail)",
                    pin.source
                )))
            }
        } else {
            Err(Error::Layout(format!(
                "{pin_name}: requests a continuation of {}, which offers no continuation",
                pin.source
            )))
        }
    }

    /// Traces what the requesting terminal `pin_name` continues of `offer`: its
    /// origin on each segment of the path and its anchor, taken in `traced`;
    /// refused where no single segment leaves it by an offered end along the
    /// strip, another pin asks for the end, no wire is as wide, or the path
    /// meets others or itself.
    fn pin_continued(
        &self,
        terminals: &Ordered<String, Shape>,
        pin_name: &str,
        pin: &Pin,
        offer: ResolvedOffer,
        traced: &mut Traced,
    ) -> Result<LegacyOrigin, Error> {
        let first_seg = self.leaving(pin_name, &offer)?;
        let direction = self.departing(pin_name, &offer, first_seg)?;
        let out_dir = dir_word(direction);
        register_continuation_end(
            &mut traced.asked,
            &pin.source,
            dir_to_end_side(out_dir),
            pin_name,
            &offer.offer_label,
        )?;
        let width = offer.wire_width(pin_name, self.step)?;
        let trace = self.path(terminals, pin_name, &offer, first_seg, direction)?;
        let (across, depth) = (offer.across(), offer.depth());
        let origin = TracedOrigin {
            pin: pin_name.to_string(),
            source: pin.source.clone(),
            offer_label: offer.offer_label.clone(),
            across,
            layer: offer.layer.clone(),
            from_pin: true,
            legacy_along: None,
        };
        for seg_name in &trace.segments {
            traced
                .origins
                .entry(seg_name.clone())
                .or_default()
                .push(origin.clone());
        }
        let explicit = LegacyOrigin {
            pin: pin_name.to_string(),
            source: pin.source.clone(),
            dir: out_dir,
            across,
            layer: offer.layer.clone(),
            along: None,
            from_explicit_pin: true,
        };
        let anchor = ContinuationAnchor {
            pin: pin_name.to_string(),
            source: pin.source.clone(),
            offer_label: offer.offer_label,
            strip: offer.strip,
            upright: offer.upright,
            layer: offer.layer,
            outward: out_dir,
            first_segment: first_seg.name.clone(),
            width,
            depth,
            from_pin: true,
            path_segments: trace.segments,
            meets_pin: None,
        };
        traced.anchors.push((anchor, trace.stopped_at_pin));
        Ok(explicit)
    }

    /// The one segment that leaves the requesting terminal `pin_name`, on the
    /// layer of the strip `offer`, with no via standing there.
    fn leaving(&self, pin_name: &str, offer: &ResolvedOffer) -> Result<&'a Segment, Error> {
        if let Some(&via_name) = self.vias_at.get(pin_name) {
            return Err(Error::Layout(format!(
                "{pin_name}: requests a continuation of {}, but via {via_name} stands at it; \
                 a continuation must leave directly on {} along the strip without a via at the \
                 requesting terminal",
                offer.offer_label, offer.layer
            )));
        }

        let incident: Vec<&Segment> = self
            .graph
            .segments
            .iter()
            .filter(|s| s.start == pin_name || s.end == pin_name)
            .collect();
        if incident.is_empty() {
            return Err(Error::Layout(format!(
                "{pin_name}: requests a continuation of {}, but has no segment leaving it; \
                 a continuation needs a single outward segment on {} along the strip",
                offer.offer_label, offer.layer
            )));
        }
        if incident.len() > 1 {
            let names_list: Vec<&str> = incident.iter().map(|s| s.name.as_str()).collect();
            return Err(Error::Layout(format!(
                "{pin_name}: requests a continuation of {}, but has {} incident segments ({}); \
                 each requesting terminal must have a single outward segment (use two terminals \
                 on the same site to continue in both directions)",
                offer.offer_label,
                incident.len(),
                names_list.join(", ")
            )));
        }
        let first_seg = incident[0];
        if first_seg.start == first_seg.end {
            return Err(Error::Layout(format!(
                "{pin_name}: continuation segment {} starts and ends at {pin_name}",
                first_seg.name
            )));
        }
        if first_seg.layer != offer.layer {
            return Err(Error::Layout(format!(
                "{pin_name}: segment {} requests a continuation of {} on {}, but runs on {}",
                first_seg.name, offer.offer_label, offer.layer, first_seg.layer
            )));
        }
        Ok(first_seg)
    }

    /// The direction in which `first_seg` leaves `pin_name`, along the strip
    /// `offer` and by an end that it offers.
    fn departing(
        &self,
        pin_name: &str,
        offer: &ResolvedOffer,
        first_seg: &Segment,
    ) -> Result<Direction, Error> {
        let (out_dir_enum, _) = straight_runs::depart_from(first_seg, pin_name, |n| self.root(n))
            .ok_or_else(|| {
            Error::Layout(format!(
                "{pin_name}: continuation segment {} has an ambiguous departure at \
                 {pin_name}",
                first_seg.name
            ))
        })?;
        let out_dir = dir_word(out_dir_enum);
        let seg_upright = matches!(out_dir, "up" | "down");
        if seg_upright != offer.upright {
            return Err(Error::Layout(format!(
                "{pin_name}: segment {} continues {} {out_dir}, across its strip; the strip \
                 runs {}",
                first_seg.name,
                offer.offer_label,
                if offer.upright {
                    "vertically (up or down)"
                } else {
                    "horizontally (left or right)"
                }
            )));
        }
        let out_end = dir_to_end_side(out_dir);
        if !offer.offered_ends.contains(&out_end) {
            let offered_list: Vec<&str> = offer.offered_ends.iter().map(|e| e.name()).collect();
            return Err(Error::Layout(format!(
                "{pin_name}: segment {} leaves {} by its {} end, which is not offered for \
                 continuation (offered: {})",
                first_seg.name,
                offer.offer_label,
                out_end.name(),
                offered_list.join(", ")
            )));
        }
        Ok(out_dir_enum)
    }

    /// The straight path from `pin_name` in `direction` on the strip's layer,
    /// `first_seg` its first segment.
    fn path(
        &self,
        terminals: &Ordered<String, Shape>,
        pin_name: &str,
        offer: &ResolvedOffer,
        first_seg: &Segment,
        direction: Direction,
    ) -> Result<straight_runs::CollinearTrace, Error> {
        let out_dir = dir_word(direction);
        straight_runs::trace_collinear_continuation(
            &self.graph.segments,
            first_seg,
            direction,
            pin_name,
            &offer.layer,
            |n| self.nodes.get(n),
            |n| self.root(n),
            |n| terminals.get(n).is_some_and(|t| t.layer == offer.layer),
        )
        .map_err(|err| match err {
            straight_runs::TraceError::Competing { at, segments } => Error::Layout(format!(
                "{pin_name}: continuation of {} going {out_dir} meets competing collinear \
                 segments ({}) at {at}",
                offer.offer_label,
                segments.join(", ")
            )),
            straight_runs::TraceError::Cycle { segment } => Error::Layout(format!(
                "{pin_name}: continuation of {} going {out_dir} cycles back onto {segment}",
                offer.offer_label
            )),
        })
    }

    /// Collect legacy `Segment.continues == true` requests without skipping
    /// segments already reached by `Pin.continues == true` (`pins`, by the
    /// pin), so mixed syntax meets the same checks ([`Traced`]).
    fn segments_continued(
        &self,
        terminals: &Ordered<String, Shape>,
        pins: &HashMap<String, LegacyOrigin>,
    ) -> Result<Legacy, Error> {
        let mut legacy = Legacy::default();
        let marked: Vec<&Segment> = self.graph.segments.iter().filter(|s| s.continues).collect();
        for &s in &marked {
            if let Some(origin) = self.rail_start(terminals, pins, s)? {
                legacy.take(s, origin);
            }
        }
        legacy.propagate(&marked)?;
        let mut starts: HashMap<&str, usize> = HashMap::new();
        for s in &marked {
            *starts.entry(s.start.as_str()).or_default() += 1;
        }
        if let Some(twice) = starts
            .iter()
            .filter(|&(_, &n)| n > 1)
            .map(|(&point, _)| point)
            .min()
        {
            return Err(Error::Layout(format!(
                "{twice}: starts two segments that continue a rail; a rail is continued one way \
                 from each point"
            )));
        }
        Ok(legacy)
    }

    /// What the marked segment `s` continues from the pin that it starts at:
    /// what the pin itself asks to continue (`pins`), or its rail; none where
    /// it starts at no pin. Refused where the pin is of no rail, or `s` runs
    /// across it or on another layer.
    fn rail_start(
        &self,
        terminals: &Ordered<String, Shape>,
        pins: &HashMap<String, LegacyOrigin>,
        s: &Segment,
    ) -> Result<Option<LegacyOrigin>, Error> {
        let Some(Kind::Pin(pin)) = self.nodes.get(&s.start).and_then(|n| n.kind.as_ref()) else {
            return Ok(None);
        };
        if let Some(origin) = pins.get(&s.start) {
            return Ok(Some(origin.clone()));
        }
        let Some(rail) = terminals.get(&s.start) else {
            return Ok(None);
        };
        let Some(&(_, upright)) = self.rails.get(pin.source.as_str()) else {
            return Err(Error::Layout(format!(
                "{}: continues {}, which is no rail, a tap row's or a cell's pin that spans the \
                 cell: only a rail is continued, on to the cell's edge",
                s.name, pin.source
            )));
        };
        if horizontal(s) == upright {
            return Err(Error::Layout(format!(
                "{}: continues {} {}, across it: a rail is continued along it, {}",
                s.name,
                pin.source,
                direction(s),
                if upright {
                    "up or down"
                } else {
                    "left or right"
                }
            )));
        }
        if s.layer != rail.layer {
            return Err(Error::Layout(format!(
                "{}: continues {}, a rail on {}, on {}: a rail is continued on its own layer",
                s.name, pin.source, rail.layer, s.layer
            )));
        }
        let across = lowered_rows::across(&rail.rect, upright);
        let along = lowered_rows::across(&rail.rect, !upright);
        Ok(Some(LegacyOrigin {
            pin: s.start.clone(),
            source: pin.source.clone(),
            dir: direction(s),
            across,
            layer: rail.layer.clone(),
            along: Some(along),
            from_explicit_pin: false,
        }))
    }

    /// The graph's segments, each that continues a strip or a rail as wide as
    /// it, and the sources that each such segment continues; each legacy
    /// start's anchor is taken in `traced`.
    fn widened(
        &self,
        terminals: &Ordered<String, Shape>,
        legacy: &Legacy,
        traced: &mut Traced,
    ) -> Result<(Vec<Segment>, Continued), Error> {
        let mut found: Continued = Ordered::new();
        let mut segments = Vec::with_capacity(self.graph.segments.len());
        for s in &self.graph.segments {
            let Some(origins) = traced.origins.get(&s.name) else {
                segments.push(s.clone());
                continue;
            };
            let width = self.agreed_width(s, origins)?;
            traced
                .anchors
                .extend(self.legacy_anchor(terminals, legacy, s, width));
            let mut sources: Vec<String> = Vec::new();
            for o in origins {
                if !sources.contains(&o.source) {
                    sources.push(o.source.clone());
                }
            }
            found.insert(s.name.clone(), sources);
            segments.push(Segment { width, ..s.clone() });
        }
        Ok((segments, found))
    }

    /// The width of `s` by its `origins`, explicit and legacy: refused where
    /// they don't agree on it and on the layer, `s` states another, or a legacy
    /// one gives no wire's.
    fn agreed_width(&self, s: &Segment, origins: &[TracedOrigin]) -> Result<i64, Error> {
        // Require equal layer & width across all origins reaching `s`, in order-independent form.
        let first = &origins[0];
        for other in &origins[1..] {
            if other.layer != first.layer || other.across != first.across {
                let mut pair = [first, other];
                pair.sort_by(|a, b| (&a.offer_label, &a.pin).cmp(&(&b.offer_label, &b.pin)));
                return Err(Error::Layout(format!(
                    "{}: shared continuation path cannot reconcile {} (terminal {}, {} on \
                     {} um) with {} (terminal {}, {} on {} um): continued strips meeting on \
                     one straight path must have equal layer and width",
                    s.name,
                    pair[0].offer_label,
                    pair[0].pin,
                    pair[0].layer,
                    um(pair[0].across),
                    pair[1].offer_label,
                    pair[1].pin,
                    pair[1].layer,
                    um(pair[1].across)
                )));
            }
        }
        let across = first.across;
        if s.width != 0 && i128::from(s.width) != across {
            return Err(Error::Layout(format!(
                "{}: continues {}, which is {} um across it, but is {} um wide",
                s.name,
                first.offer_label,
                um(across),
                um(i128::from(s.width))
            )));
        }
        for origin in origins.iter().filter(|o| !o.from_pin) {
            self.legacy_width_checked(s, origin)?;
        }
        Ok(i64::try_from(across).expect("checked 64-bit continuation width"))
    }

    /// Refuse the legacy `origin` of `s` where no wire is as wide as its rail,
    /// or the rail is too short to start one, as [`ResolvedOffer::wire_width`]
    /// refuses a requesting pin's in its own words.
    fn legacy_width_checked(&self, s: &Segment, origin: &TracedOrigin) -> Result<(), Error> {
        if !in_steps(origin.across, self.step) {
            return Err(Error::Layout(format!(
                "{}: continues {}, which is {} um across it, an odd number of grid \
                 steps, which a wire centred on its points can't be",
                s.name,
                origin.source,
                um(origin.across)
            )));
        }
        if i64::try_from(origin.across).is_err() {
            return Err(Error::Layout(format!(
                "{}: continues {}, which is {} um across it, past the 64 bits of a \
                 wire's width",
                s.name,
                origin.source,
                um(origin.across)
            )));
        }
        if let Some(along) = origin.legacy_along
            && 2 * along < origin.across
        {
            return Err(Error::Layout(format!(
                "{}: continues {}, which is {} um long, under half as far as it is \
                 across, {} um: a wire as wide would start past its other end",
                s.name,
                origin.source,
                um(along),
                um(origin.across)
            )));
        }
        Ok(())
    }

    /// The anchor of `s`, `width` wide, where it is a legacy start, with the
    /// pin at which its chain stops, if one does.
    fn legacy_anchor(
        &self,
        terminals: &Ordered<String, Shape>,
        legacy: &Legacy,
        s: &Segment,
        width: i64,
    ) -> Option<(ContinuationAnchor, Option<String>)> {
        let leg = legacy
            .found
            .get(s.name.as_str())
            .filter(|leg| !leg.from_explicit_pin && leg.pin == s.start)?;
        let terminal = terminals.get(s.start.as_str())?;
        let upright = self.rails.get(leg.source.as_str()).is_some_and(|&(_, u)| u);
        let path_segments = legacy
            .chains
            .get(&leg.pin)
            .cloned()
            .unwrap_or_else(|| vec![s.name.clone()]);
        let stopped = path_segments
            .last()
            .and_then(|last| self.graph.segments.iter().find(|seg| seg.name == *last))
            .map(|last| self.root(last.end.as_str()))
            .filter(|end| {
                matches!(
                    self.nodes.get(*end).and_then(|n| n.kind.as_ref()),
                    Some(Kind::Pin(_))
                )
            })
            .map(String::from);
        let anchor = ContinuationAnchor {
            pin: s.start.clone(),
            source: leg.source.clone(),
            offer_label: leg.source.clone(),
            strip: terminal.rect,
            upright,
            layer: s.layer.clone(),
            outward: leg.dir,
            first_segment: s.name.clone(),
            width,
            depth: lowered_rows::across(&terminal.rect, !upright),
            from_pin: false,
            path_segments,
            meets_pin: None,
        };
        Some((anchor, stopped))
    }
}

#[cfg(test)]
#[path = "continuing_tests.rs"]
mod tests;
