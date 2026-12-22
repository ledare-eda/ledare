// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The native rows as the lowering reads them: their records, `Rows`,
//! `Row`, `Frame` and `Contact`, and the objects that the routing keeps its
//! shapes from (`Object`), as rows.py holds them on the caller's side, with
//! what the rows say of their pins, gaps and frames, from the placement's
//! own crate `placed` (`free`, `aligned`) and model/'s `row_gaps`
//! (`adjacent`), which rows.py reads through rows/placed.py. Its mappings keep their order of insertion
//! (`exact::Ordered`), which their messages keep. A shape is the lowering's
//! own (`shapes::Shape`), which keeps its source and compares as cell.py's
//! `Shape` does, without it. The crate is named for the lowering's reading,
//! as the rows' own crate is `rows`.

use std::collections::BTreeSet;

use exact::Ordered;
use geometry::Rect;
use ledare_literals::quoted;
use placed::{Align, Apart, Gap, MatchedGroup, PlacedChannels, Reach, Stepped};
use shapes::Shape;

/// What a native row's object is of its row (`Role`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Bound,
    Rail,
    Metal,
    Support,
}

/// An object that a lowering keeps the routing's shapes from (`Object`):
/// its rectangle, the layers that it stands for (every layer where none,
/// but none at all where `no_layers`: an object that stands for no layer,
/// from which an order keeps nothing), its spaces by layer, of a native
/// row's its row, role and net, of a cell's shape on a routing metal the
/// less that shapes of its own net
/// keep from it, and of a row of cells' bound the seam's spaces between
/// layers.
#[derive(Clone, Debug)]
pub struct Object {
    pub rect: Rect,
    pub layers: Vec<String>,
    pub spaces: Ordered<String, i64>,
    pub row: String,
    pub role: Option<Role>,
    pub net: String,
    pub no_layers: bool,
    /// Of a row of cells' bound, the seam's spaces between a layer that its
    /// cells draw and a layer of the routing, `(layer, other, nm)`, where
    /// more than the rules' (placed.proto's `Object.crosses`).
    pub crosses: Vec<(String, String, i64)>,
    /// Of a cell's shape on a routing metal, its space from the
    /// routing's shapes of its own net, by layer, where less than its own
    /// (placed.proto's `Object.net_spaces`): what the decks ask whatever the
    /// nets, without Ledare's relaxed space ([`Object::space_from`]).
    pub net_spaces: Ordered<String, i64>,
}

impl Object {
    /// An object that no row holds, standing for every layer.
    pub fn of(rect: Rect) -> Object {
        Object {
            rect,
            layers: Vec::new(),
            spaces: Ordered::new(),
            row: String::new(),
            role: None,
            net: String::new(),
            no_layers: false,
            crosses: Vec::new(),
            net_spaces: Ordered::new(),
        }
    }

    /// Its space of its own from a shape of the routing's on `layer` of
    /// `net` (`space_from`): of a shape of its own net, the less that its
    /// own net keeps where it gives one (`net_spaces`), as the lowering keeps
    /// two of its own shapes of one net the least space and the wide
    /// metal's (`proofs::check_separation`), which the decks check whatever
    /// the nets, and not Ledare's relaxed space, which it keeps between two
    /// nets (`spacings::Asked::between`); else its space (`spaces`). None
    /// where it keeps none of its own on `layer`.
    pub fn space_from(&self, layer: &str, net: &str) -> Option<i64> {
        self.space_on(layer).from(net)
    }

    /// Its spaces of its own from the routing's shapes on `layer`
    /// (`space_on`), read once for the layer and then asked of each
    /// shape's net ([`SpaceOn::from`]), as [`Object::space_from`] asks
    /// them: a proof reads an object against every shape of the routing,
    /// and a lookup by the layer's name for each would cost more than the
    /// rest of what most of them ask.
    pub fn space_on(&self, layer: &str) -> SpaceOn<'_> {
        SpaceOn {
            net: &self.net,
            own: if self.net.is_empty() {
                None
            } else {
                self.net_spaces.get(layer).copied()
            },
            other: self.spaces.get(layer).copied(),
        }
    }
}

/// An object's spaces of its own on a layer ([`Object::space_on`]): of a
/// shape of its net, `net`, the less that its own net keeps where it gives
/// one (`own`), else its space (`other`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpaceOn<'a> {
    net: &'a str,
    own: Option<i64>,
    other: Option<i64>,
}

impl SpaceOn<'_> {
    /// Its space from a shape of `net` ([`Object::space_from`]).
    pub fn from(&self, net: &str) -> Option<i64> {
        match self.own {
            Some(nm) if self.net == net => Some(nm),
            _ => self.other,
        }
    }

    /// Whether it keeps a space above 0 from a shape of some net, which
    /// one of no net that it gives none from asks nothing of.
    pub fn any(&self) -> bool {
        self.own.is_some_and(|nm| nm > 0) || self.other.is_some_and(|nm| nm > 0)
    }
}

/// A contact's kind (`Contact.kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Gate,
    Sd,
    Rail,
    Terminal,
}

/// An outward edge side of a placed continuable strip (`EndSide`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EndSide {
    Left,
    Right,
    Top,
    Bottom,
}

impl EndSide {
    /// Human-readable lowercase name of the edge side.
    pub fn name(self) -> &'static str {
        match self {
            EndSide::Left => "left",
            EndSide::Right => "right",
            EndSide::Top => "top",
            EndSide::Bottom => "bottom",
        }
    }
}

/// Checked continuation offer carried by a placed child site (`Contact.continuable`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContinuableOffer {
    /// Designated straight conductor strip in placed layout coordinates.
    pub strip: Rect,
    /// True when the strip runs vertically (bottom-to-top); false when horizontal.
    pub upright: bool,
    /// Offered outward ends in placed layout coordinates.
    pub ends: BTreeSet<EndSide>,
    /// Placed instance name (`Contact.device`), for diagnostics.
    pub device: String,
    /// Child port name (`Contact.terminal`), for diagnostics.
    pub terminal: String,
    /// Child site key (`Contact.site_key`), empty for an unnamed sole site.
    pub site_key: String,
}

impl ContinuableOffer {
    /// Human-readable label naming the child port and optional site key.
    pub fn label(&self, contact_name: &str) -> String {
        if self.device.is_empty() || self.terminal.is_empty() {
            return quoted(contact_name);
        }
        if self.site_key.is_empty() {
            format!("{}.{}", self.device, self.terminal)
        } else {
            format!(
                "{}.{} site {}",
                self.device,
                self.terminal,
                quoted(&self.site_key)
            )
        }
    }
}

/// Exact placed site metadata and canonical region for a checked child site
/// contact (`Contact::checked_site`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteInfo {
    pub instance: String,
    pub port: String,
    pub site_key: String,
    pub region: physical_interface::Region,
}

impl SiteInfo {
    /// Human-readable site identifier naming instance, port, site key (or
    /// unnamed site), pin name, and layer for routing diagnostics.
    pub fn describe(&self, pin_name: &str, layer: &str) -> String {
        if !self.instance.is_empty() || !self.port.is_empty() {
            let site_part = if self.site_key.is_empty() {
                "unnamed site".to_string()
            } else {
                format!("site {}", quoted(&self.site_key))
            };
            format!(
                "instance {} port {} ({site_part}, pin {pin_name}) on {layer}",
                self.instance, self.port
            )
        } else if !self.site_key.is_empty() {
            format!(
                "pin {pin_name} (site {}) on {layer}",
                quoted(&self.site_key)
            )
        } else {
            format!("pin {pin_name} on {layer}")
        }
    }
}

/// A row's named landing on its metal (`Contact`): its name, its metal's
/// shape, its region, its kind, its native escape's direction (None for a
/// rail or a terminal), whether its metal is a matched device's, whether
/// it is a rail that runs bottom to top, a cell's rail pin after a quarter
/// turn, as the placement knows from the cell's transform, the cuts
/// that no via of the routing may draw on its metal or on the routing's
/// metal of its layer joined to it, each with why (placed.proto's
/// `Contact.no_cuts`, a cell's pin's), which the reading refuses
/// (`proofs::no_cuts_checked`), whether it is projected from a checked
/// physical interface (`checked_site`), and any checked continuation offer
/// carried by its designated strip (`continuable`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    pub name: String,
    pub shape: Shape,
    pub region: Rect,
    pub kind: Kind,
    pub up: Option<bool>,
    pub matched: bool,
    pub upright: bool,
    pub no_cuts: Vec<(String, String)>,
    pub checked_site: Option<SiteInfo>,
    pub continuable: Option<ContinuableOffer>,
}

impl Contact {
    /// The name of its supporting rectangle among the rows' objects.
    pub fn obstacle(&self) -> String {
        format!("native.{}", self.name)
    }
}

/// How far across its length a rail whose metal is `rect` is (`across`):
/// its width where it stands `upright`, else its height; exact past 64
/// bits, as a rectangle's side may pass them.
pub fn across(rect: &Rect, upright: bool) -> i128 {
    if upright {
        i128::from(rect.x1) - i128::from(rect.x0)
    } else {
        i128::from(rect.y1) - i128::from(rect.y0)
    }
}

/// A row as placed (`Row`): its name, its offset, its envelope, its frame
/// by name ("" where placement placed one frame; a request that gives no
/// frames may name any one, which names no frame of its), its tap's rail,
/// its contacts left to right, and a passive row's clearance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub offset: i64,
    pub envelope: Rect,
    pub frame: String,
    pub rail: Option<Contact>,
    pub contacts: Vec<Contact>,
    pub clearance: i64,
    /// The MOSFET markers over the row, in a frame whose rows stand under
    /// two sets of markers or more (`Row.markers`); none in any other frame.
    pub markers: Vec<String>,
}

impl Row {
    /// The name of its bound among the rows' objects.
    pub fn obstacle(&self) -> String {
        format!("row.{}", self.name)
    }
}

/// A frame of rows as placed beside the others (`Frame`): its shapes, its
/// rows of cells' cells' among them, its rows of cells by name, the fill
/// markers of their cells of an `exclude_fill` group, each its layer, its
/// rectangle and its group, and the fill exclusions over its groups' stated
/// areas that it holds (`Frame.bridges`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub name: String,
    pub rows: Vec<String>,
    pub offset: i64,
    pub envelope: Rect,
    pub extent: Rect,
    pub shapes: Vec<Shape>,
    pub cells: Vec<String>,
    pub fill_markers: Vec<(String, Rect, u32)>,
    pub bridges: Vec<Bridge>,
    pub device_class: String,
}

/// A fill exclusion that an `exclude_fill` group's statement draws over the
/// box of its cells' stated areas (`FillBridge`): the PDK's fill exclusion,
/// the box, the group, and the row of cells with which it moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bridge {
    pub layer: String,
    pub rect: Rect,
    pub group: u32,
    pub row: String,
}

/// The edges of an implant, a well or a ring's tap that no row owns: below
/// and above, each a row and how far above its offset (rows/facing.py's
/// `Edges`).
pub type Edges = ((String, i64), (String, i64));

/// The native rows as the lowering reads them (`Rows`), with the records of
/// the blocks that the rows of cells place, their matched groups with their
/// members' gates and their channels by provenance (`matched_groups`,
/// `placed_channels`, placed.proto's); and the fingers of the layout's own
/// rows and subcells, each its channel and its device (`fingers`).
#[derive(Clone, Debug)]
pub struct Rows {
    pub rows: Vec<Row>,
    pub frames: Vec<Frame>,
    pub pins: Ordered<String, Shape>,
    pub objects: Ordered<String, Object>,
    pub anchors: Ordered<String, String>,
    pub owners: Ordered<Shape, String>,
    pub edges: Ordered<Shape, Edges>,
    pub reaches: Vec<Reach>,
    pub stepped: Vec<Stepped>,
    pub least: Vec<i64>,
    /// The bounds that passive rows keep beyond their neighbours, which the
    /// gaps' leasts don't hold, each a least between two rows' offsets
    /// (placed.proto's `Rows.beyond`).
    pub beyond: Vec<Apart>,
    /// The bounds that keep every contributor of a MOSFET marker band inside
    /// the band's outer-row edges (placed.proto's `Rows.marker_bounds`).
    pub marker_bounds: Vec<Apart>,
    /// Of each shape that no row owns in a frame whose rows stand under two
    /// sets of MOSFET markers or more, the rows whose views it is read by
    /// (placed.proto's `Rows.viewed`).
    pub viewed: Ordered<Shape, Vec<String>>,
    pub stated: Vec<Gap>,
    pub frame_gaps: Vec<Gap>,
    pub align: Option<Align>,
    pub shapes: Vec<Shape>,
    pub matched_groups: Vec<MatchedGroup>,
    pub placed_channels: Vec<PlacedChannels>,
    pub fingers: Vec<(Rect, String)>,
}

fn free(gaps: &[Gap]) -> Vec<bool> {
    gaps.iter().map(|g| matches!(g, Gap::AtLeast(_))).collect()
}

impl Rows {
    /// The rails, in the rows' order, each with whether it stands upright
    /// (`rails`): each tap row's (`Row::rail`), which lies across, left to
    /// right; and each of a row of cells' pins that spans its cell edge to
    /// edge, a contact of kind [`Kind::Rail`] among its contacts, which
    /// stands upright, bottom to top, where the placement says so
    /// (`Contact::upright`), after a quarter turn, and else lies across,
    /// whatever its metal's shape.
    pub fn rails(&self) -> impl Iterator<Item = (&Contact, bool)> {
        self.rows.iter().flat_map(|r| {
            r.rail.iter().map(|c| (c, false)).chain(
                r.contacts
                    .iter()
                    .filter(|c| c.kind == Kind::Rail)
                    .map(|c| (c, c.upright)),
            )
        })
    }

    /// The contacts among the rows' whose metal a via at one of their pins
    /// stands within, its cuts and their enclosure below, whatever cuts it
    /// draws (`within`): a passive row's or a cell's terminal, and a row of
    /// cells' rail pin, a child's metal, past which a cut on its net's other
    /// metal would stand on the child beside its pin.
    pub fn within(&self) -> BTreeSet<String> {
        self.rows
            .iter()
            .flat_map(|r| &r.contacts)
            .filter(|c| matches!(c.kind, Kind::Terminal | Kind::Rail))
            .map(|c| c.name.clone())
            .collect()
    }

    /// The contacts among the rows' that are unmatched terminals
    /// (`unmatched_terminals`): a cell's non-rail pin or an unmatched passive
    /// row's terminal (`Kind::Terminal` with `!matched`), whose metal holds a
    /// via's cut array within its rectangle where at least two cuts fit.
    /// Matched terminals stay out so a matched resistor's terminal keeps its
    /// single-cut / two-cut `within` enclosure below (`cuts::matched_vias`).
    pub fn unmatched_terminals(&self) -> BTreeSet<String> {
        self.rows
            .iter()
            .flat_map(|r| &r.contacts)
            .filter(|c| c.kind == Kind::Terminal && !c.matched)
            .map(|c| c.name.clone())
            .collect()
    }

    /// The pins whose metal is a matched device's (`matched`).
    pub fn matched(&self) -> BTreeSet<String> {
        self.rows
            .iter()
            .flat_map(|r| &r.contacts)
            .filter(|c| c.matched)
            .map(|c| c.name.clone())
            .collect()
    }

    /// Which gaps between the rows, top to bottom, a lowering may widen
    /// (`free`).
    pub fn free(&self) -> Vec<bool> {
        free(&self.stated)
    }

    /// Which gaps between the frames, left to right, a lowering may widen
    /// (`frames_free`).
    pub fn frames_free(&self) -> Vec<bool> {
        free(&self.frame_gaps)
    }

    /// Whether a lowering may widen any gap (`any_free`).
    pub fn any_free(&self) -> bool {
        self.free().into_iter().chain(self.frames_free()).any(|f| f)
    }

    /// Each frame's row that the alignment holds where it stands, by its
    /// index in `rows`, left to right (`aligned`). Refused, in rows.py's
    /// words (`Rows.aligned`), frame by frame as `placed::aligned` reads
    /// them, where it can't be read: a frame that holds no row, and, but
    /// for frames aligned at their tops or bottoms, a frame of which the
    /// alignment names no row, or names one that isn't of it.
    pub fn aligned(&self) -> Result<Vec<usize>, String> {
        let frames: Vec<&str> = self.frames.iter().map(|f| f.name.as_str()).collect();
        let row_frames: Vec<&str> = self.rows.iter().map(|r| r.frame.as_str()).collect();
        let row_names: Vec<&str> = self.rows.iter().map(|r| r.name.as_str()).collect();
        if matches!(&self.align, Some(Align::Links(_))) {
            return placed::aligned(&frames, &row_frames, &row_names, self.align.as_ref())
                .map_err(|err| err.to_string());
        }
        let named: &[String] = match &self.align {
            Some(Align::Named(names)) => names,
            _ => &[],
        };
        let why = "where each frame's rows are aligned with the first frame's";
        for (k, frame) in frames.iter().enumerate() {
            let own: Vec<&str> = row_frames
                .iter()
                .zip(&row_names)
                .filter(|(f, _)| *f == frame)
                .map(|(_, n)| *n)
                .collect();
            if own.is_empty() {
                return Err(format!("frame {frame} holds no row, {why}"));
            }
            if matches!(self.align, Some(Align::Top | Align::Bottom)) {
                continue;
            }
            let Some(name) = named.get(k) else {
                return Err(format!(
                    "frame {frame}: the frames' alignment names no row of it, {why}"
                ));
            };
            if !own.contains(&name.as_str()) {
                return Err(format!(
                    "frame {frame}: the frames' alignment names {name}, which is no row of it, \
                     {why}"
                ));
            }
        }
        Ok(
            placed::aligned(&frames, &row_frames, &row_names, self.align.as_ref())
                .unwrap_or_else(|unaligned| panic!("an alignment that reads: {unaligned:?}")),
        )
    }

    /// The `n - 1` single-row vertical alignment links between frames, each
    /// `(frame, reference, row_idx, ref_row_idx)` forming a spanning tree
    /// rooted at frame `0` in topological order, unifying `Top`, `Bottom`,
    /// `Named`, and `Links`. Empty where one frame is placed.
    pub fn align_links(&self) -> Result<Vec<(usize, usize, usize, usize)>, String> {
        let frames: Vec<&str> = self.frames.iter().map(|f| f.name.as_str()).collect();
        if frames.is_empty() {
            return Ok(Vec::new());
        }
        let row_frames: Vec<&str> = self.rows.iter().map(|r| r.frame.as_str()).collect();
        let row_names: Vec<&str> = self.rows.iter().map(|r| r.name.as_str()).collect();
        if matches!(&self.align, Some(Align::Links(_))) {
            return placed::align_links(&frames, &row_frames, &row_names, self.align.as_ref())
                .map_err(|err| err.to_string());
        }
        let held = self.aligned()?;
        Ok((1..frames.len())
            .map(|k| (k, 0, held[k], held[0]))
            .collect())
    }

    /// The rows as a gap's floor reads them (`row_gaps::Row`), top to
    /// bottom.
    fn gap_rows(&self) -> Vec<row_gaps::Row<'_>> {
        self.rows
            .iter()
            .map(|r| row_gaps::Row {
                name: &r.name,
                offset: r.offset,
                bottom: r.envelope.y0,
                top: r.envelope.y1,
            })
            .collect()
    }

    /// Of each bound of `beyond`, the gaps between its two rows, by their
    /// places in `adjacent`, a range (`spans`): the rows of a frame stand
    /// together, so its gaps do, from the one below the bound's upper row to
    /// the one above its lower row. None of a bound that names a row that
    /// isn't among the rows, or two rows that no gaps of one frame join.
    fn spans(&self, adjacent: &[(usize, usize)]) -> Vec<Option<std::ops::Range<usize>>> {
        let at = |name: &str| self.rows.iter().position(|r| r.name == name);
        let below: std::collections::HashMap<usize, usize> = adjacent
            .iter()
            .enumerate()
            .map(|(k, &(u, _))| (u, k))
            .collect();
        self.beyond
            .iter()
            .map(|b| {
                let (upper, lower) = (at(&b.upper)?, at(&b.lower)?);
                let first = *below.get(&upper)?;
                let last = *below.get(&lower.checked_sub(1)?)?;
                (first <= last && adjacent[last].1 == lower && last - first == lower - upper - 1)
                    .then_some(first..last + 1)
            })
            .collect()
    }

    /// Which gaps of `adjacent` stand between the two rows of a bound of
    /// `beyond` (`bounded`): each gap whose two rows stand from the bound's
    /// upper row down to its lower, which are of one frame, the frame whose
    /// placement gave the bound. None where no bound is given.
    pub fn bounded(&self) -> Vec<bool> {
        let adjacent = self.adjacent();
        let mut found = vec![false; adjacent.len()];
        for span in self.spans(&adjacent).into_iter().flatten() {
            for k in span {
                found[k] = true;
            }
        }
        found
    }

    /// How far above its lower row's offset each gap of `adjacent` holds its
    /// upper row's at least, after a lowering's discovery (`floors`,
    /// `row_gaps::floor`): as placed, which holds its stated least; but a
    /// free gap between the two rows of a bound of `beyond` (`bounded`),
    /// which the placement may have widened to hold the bound, at least its
    /// least and its stated least, as the lowering keeps the bound itself
    /// (decisions/routing.md, "A passive row's bound beyond its neighbour is
    /// the lowering's, ..."). A gap is free where `stated` says so; where it
    /// states none, each is pinned. Computed once for every gap.
    pub fn floors(&self) -> Vec<i128> {
        let adjacent = self.adjacent();
        let rows = self.gap_rows();
        let mut free = self.free();
        if free.is_empty() {
            free = vec![false; adjacent.len()];
        }
        let bounded = self.bounded();
        adjacent
            .iter()
            .enumerate()
            .map(|(k, &(u, v))| {
                let stated = match self.stated.get(k) {
                    Some(Gap::AtLeast(nm)) if free[k] => Some(row_gaps::Stated::AtLeast(*nm)),
                    None if free[k] => Some(row_gaps::Stated::AtLeast(0)),
                    _ => Some(row_gaps::Stated::Pinned),
                };
                row_gaps::floor(
                    &rows[u],
                    &rows[v],
                    stated,
                    self.least.get(k).copied(),
                    bounded[k],
                )
            })
            .collect()
    }

    /// Where a bound of `beyond` is given, whether the rows as placed hold
    /// what the lowering takes of them that the bound changes
    /// (`held_as_placed`): each gap between a bound's two rows at least its
    /// least and its floor, and each bound. What the placement accepted, the
    /// lowering admits, and the placement gives no bound where it wouldn't
    /// (rows/stacking.rs's `least_apart`). Every other gap, of the bound's
    /// frame or of another, is held as it is where no bound is given: a free
    /// one may stand under its least as placed, which the lowering widens.
    /// The words of the first that they don't hold, else nothing.
    pub fn held_as_placed(&self) -> Result<(), String> {
        if self.beyond.is_empty() {
            return Ok(());
        }
        let adjacent = self.adjacent();
        let bounded = self.bounded();
        let floors = self.floors();
        for (k, &(u, v)) in adjacent.iter().enumerate() {
            if !bounded[k] {
                continue;
            }
            let (upper, lower) = (&self.rows[u], &self.rows[v]);
            let apart = i128::from(upper.offset) - i128::from(lower.offset);
            let least = self.least.get(k).map_or(apart, |&l| i128::from(l));
            if apart < least.max(floors[k]) {
                return Err(format!(
                    "rows {} and {} stand {apart} nm apart as placed, under the {} nm that the \
                     lowering keeps of their gap with a passive row's bound beyond its \
                     neighbour, where the placement gives no bound that the rows as placed don't \
                     hold: a fault of Ledare's",
                    upper.name,
                    lower.name,
                    least.max(floors[k])
                ));
            }
        }
        let at = |name: &str| self.rows.iter().find(|r| r.name == name);
        for b in &self.beyond {
            let (Some(upper), Some(lower)) = (at(&b.upper), at(&b.lower)) else {
                continue;
            };
            let apart = i128::from(upper.offset) - i128::from(lower.offset);
            if apart < i128::from(b.least) {
                return Err(format!(
                    "rows {} and {} stand {apart} nm apart as placed, under their bound, {} nm \
                     ({}), where the placement gives no bound that the rows as placed don't \
                     hold: a fault of Ledare's",
                    b.upper, b.lower, b.least, b.reason
                ));
            }
        }
        Ok(())
    }

    /// The bounds of `beyond` that the gaps' floors after the discovery don't
    /// hold (`needed`): each whose two rows, the upper above the lower in one
    /// frame, stand less than its least apart where every gap between them
    /// stands at its floor (`floors`). A bound that they hold, the decide
    /// pass keeps whatever it does with the gaps, which hold their floors
    /// there, so no preference of the solve's moves it
    /// (`row_places::between`); the discovery, which holds the leasts alone,
    /// keeps every bound. Its spans' floors summed by prefix sums.
    pub fn needed(&self) -> Vec<&Apart> {
        if self.beyond.is_empty() {
            return Vec::new();
        }
        let adjacent = self.adjacent();
        let floors = self.floors();
        let mut sums = vec![0i128; floors.len() + 1];
        for (k, f) in floors.iter().enumerate() {
            sums[k + 1] = sums[k] + f;
        }
        self.beyond
            .iter()
            .zip(self.spans(&adjacent))
            .filter(|(b, span)| match span {
                Some(span) => sums[span.end] - sums[span.start] < i128::from(b.least),
                None => true,
            })
            .map(|(b, _)| b)
            .collect()
    }

    /// The rows of each gap of `stated`, above and below, by their index
    /// in `rows` (`adjacent`): each two neighbours of one frame. Where no
    /// frames stand, the solve's span, and a room's, takes every two as a
    /// stack's gap (`row_places::rows_in_solve`, `least_gaps::lowest_room`),
    /// which these are only where the rows' frames are one, which
    /// `one_stack` holds them to.
    pub fn adjacent(&self) -> Vec<(usize, usize)> {
        let frames: Vec<&str> = self.rows.iter().map(|r| r.frame.as_str()).collect();
        row_gaps::adjacent(&frames)
    }

    /// Where no frames stand, whether the rows are one stack, as a solve
    /// that moves them takes them (`one_stack`): every row but the bottom
    /// one moved, each two neighbours a gap, the span the top row's
    /// offset. But the rows' gaps, which `least` and `stated` list, pair
    /// only neighbours of one frame (`adjacent`), so rows of two frames
    /// leave a row that no gap ties to the bottom one. Refused, in words
    /// that name the first two neighbours of two frames and their frames,
    /// where a pass optimizes the span (`row_places::span_held`) and where
    /// a room's solve frees the rows as one stack
    /// (`least_gaps::lowest_room`). Rows of one frame, of any name, are
    /// one stack.
    pub fn one_stack(&self) -> Result<(), String> {
        match self.rows.windows(2).find(|p| p[0].frame != p[1].frame) {
            None => Ok(()),
            Some(pair) => Err(format!(
                "rows {} and {} are in frames {} and {}, where no frames stand: the solve moves \
                 the rows as one stack, whose gaps pair neighbours of one frame",
                pair[0].name,
                pair[1].name,
                quoted(&pair[0].frame),
                quoted(&pair[1].frame)
            )),
        }
    }

    /// Sum of positive row/frame gap and latch-up bound magnitudes in nm,
    /// used to size coordinate reach margins for open-site rooms and solves.
    pub fn reach_margin(&self) -> i128 {
        let mut extra = 0i128;
        let mut add = |nm: i64| {
            if nm > 0 {
                extra = extra.saturating_add(i128::from(nm));
            }
        };
        for gap in self.stated.iter().chain(&self.frame_gaps) {
            let (Gap::AtLeast(nm) | Gap::Pinned(nm)) = *gap;
            add(nm);
        }
        for &nm in &self.least {
            add(nm);
        }
        for apart in self.beyond.iter().chain(&self.marker_bounds) {
            add(apart.least);
        }
        for reach in &self.reaches {
            add(reach.most);
        }
        for stepped in &self.stepped {
            for step in &stepped.steps {
                add(step.limit);
                add(step.reach.most);
                for apart in &step.apart {
                    add(apart.least);
                }
            }
        }
        extra
    }
}

#[cfg(test)]
#[path = "lowered_rows_tests.rs"]
mod tests;
