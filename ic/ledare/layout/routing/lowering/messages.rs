//! The lowering's first request, its drawing request and its decision from
//! their messages, in Rust (proposals/lowering_in_rust.md, step 5):
//! messages.py's `request_of_message`, `drawing_of_message` and
//! `decision_of_message`, with the parts that its conversions share
//! (message_parts.py), the native rows', a shape's and an object's decoding
//! (rows_messages.py, the module `rows_messages`) and the graph's refusals
//! (graph_messages.py, the module `graph_messages`). Each refusal is the words of the ValueError that the
//! Python raises, naming the field, and the first that the Python meets,
//! as it reads the message in its order: a message that a record requires
//! left unset; an enum UNSPECIFIED or of a value that its file doesn't
//! know; a key of a mapping, or a member of a set, that comes twice; a
//! rectangle unset or empty; a shape's source that cell.proto doesn't
//! know; after the field that holds it, what the statements', the graph's
//! and the rows' own conversions refuse; native rows whose names of rows
//! and frames, or whose gaps' lists, don't hold together (`rows_of`); a
//! choice of cuts with no option, or an option with no cut or with other
//! cuts than the first's; a chosen option that is none of its choice's
//! every way, or a way that its options leave out, or a choice with none
//! chosen; a layer that the arrays' rule reads without its gaps; and a
//! drawing request whose first request places no native rows, or whose rows
//! and frames aren't its first request's, in their order. The PDK's
//! descriptor, the module, the graph and the orders are copies of their
//! messages.

pub mod graph_messages;
pub mod rows_messages;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use buffa::{EnumValue, Enumeration};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape as ShapeMessage};
use circuit_rust_proto::ledare::port;
use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::SpatialOrder;
use lowered_rows::{Object, Rows};
use lowering_rust_proto::ledare::lowering;
use placed::Align;
use placed_rust_proto::ledare::rows as view;
use python_format::repr;
use request::{Circuit, Drawing, Edge, Placed, Request, Rule};
use results::{
    Band, Before, Candidates, Clusters, Crossing, CutChoice, Decision, Discovery, Found, Way, way,
};
use shapes::Shape;

/// The first request that `message` holds, or the words of the ValueError
/// that messages.py's `request_of_message` refuses it with.
pub fn request_of_message(message: &lowering::Request) -> Result<Request, String> {
    request_of(message, "request")
}

/// The drawing request that `message` holds, or the words of the
/// ValueError that messages.py's `drawing_of_message` refuses it with.
pub fn drawing_of_message(message: &lowering::Drawing) -> Result<Drawing, String> {
    drawing_of(message, "drawing")
}

/// The decision that `message` holds, or the words of the ValueError that
/// messages.py's `decision_of_message` refuses it with.
pub fn decision_of_message(message: &lowering::Decision) -> Result<Decision, String> {
    decision_of(message, "decision")
}

fn request_of(message: &lowering::Request, field: &str) -> Result<Request, String> {
    let rules = required(message.rules.as_option(), "rules", field)?;
    let circuit = required(message.circuit.as_option(), "circuit", field)?;
    let placed = required(message.placed.as_option(), "placed", field)?;
    let graph = required(message.graph.as_option(), "graph", field)?;
    let objects = match message.objects.as_option() {
        Some(objects) => Some(unique(
            &format!("{field}.objects"),
            objects.objects.iter().enumerate().map(|(i, o)| {
                Ok((
                    o.name.clone(),
                    object_of(o, &format!("{field}.objects.objects[{i}]"))?,
                ))
            }),
            |k| repr(k),
        )?),
        None => None,
    };
    let circuit = circuit_of(circuit, &format!("{field}.circuit"))?;
    let stated = message
        .stated
        .iter()
        .enumerate()
        .map(|(i, s)| statements::from_message(s).map_err(|e| format!("{field}.stated[{i}]: {e}")))
        .collect::<Result<Vec<_>, String>>()?;
    let placed = placed_of(placed, &format!("{field}.placed"))?;
    graph_messages::check_graph(graph).map_err(|e| format!("{field}.graph: {e}"))?;
    let pins = unique(
        &format!("{field}.pins"),
        message
            .pins
            .iter()
            .enumerate()
            .map(|(i, p)| Ok((p.name.clone(), pin_shape(p, &format!("{field}.pins[{i}]"))?))),
        |k| repr(k),
    )?;
    let completion = match word(&message.completion, &format!("{field}.completion"))? {
        lowering::request::Completion::RULE => Rule::Rule,
        _ => Rule::Reversed,
    };
    Ok(Request {
        rules: rules.clone(),
        circuit,
        stated,
        placed,
        graph: graph.clone(),
        pins,
        objects,
        widen: message.widen,
        completion,
    })
}

fn circuit_of(message: &lowering::Circuit, field: &str) -> Result<Circuit, String> {
    let module = required(message.module.as_option(), "module", field)?;
    let edges = unique(
        &format!("{field}.edges"),
        message.edges.iter().enumerate().map(|(i, e)| {
            Ok((
                e.port.clone(),
                edge_of(&e.edge, &format!("{field}.edges[{i}].edge"))?,
            ))
        }),
        |k| repr(k),
    )?;
    Ok(Circuit {
        name: message.name.clone(),
        module: module.clone(),
        edges,
    })
}

fn placed_of(message: &lowering::Placed, field: &str) -> Result<Placed, String> {
    let native_rows = match message.native_rows.as_option() {
        Some(rows) => Some(rows_of(rows, &format!("{field}.native_rows"))?),
        None => None,
    };
    let shapes = shapes_of(&message.shapes, &format!("{field}.shapes"))?;
    let extent = extent_of(message.extent.as_option(), field)?;
    let abutting = members(
        &format!("{field}.abutting"),
        message
            .abutting
            .iter()
            .enumerate()
            .map(|(i, e)| edge_of(e, &format!("{field}.abutting[{i}]"))),
        |e| repr(e.name()),
    )?;
    let pin_positions = unique(
        &format!("{field}.pin_positions"),
        message
            .pin_positions
            .iter()
            .map(|p| Ok((p.port.clone(), p.at))),
        |k| repr(k),
    )?;
    // Every shape read, as the Python's tuple is, before a member that
    // comes twice.
    let terminals = shapes_of(
        &message.matched_terminals,
        &format!("{field}.matched_terminals"),
    )?;
    let matched_terminals = members(
        &format!("{field}.matched_terminals"),
        terminals.into_iter().map(Ok),
        shape_repr,
    )?;
    Ok(Placed {
        shapes,
        extent,
        abutting: abutting.into_iter().collect(),
        pin_positions,
        matched_terminals: matched_terminals.into_iter().collect(),
        frozen: message.frozen,
        native_rows,
    })
}

fn drawing_of(message: &lowering::Drawing, field: &str) -> Result<Drawing, String> {
    let first = required(message.first.as_option(), "first", field)?;
    let decision = required(message.decision.as_option(), "decision", field)?;
    let rows = required(message.native_rows.as_option(), "native_rows", field)?;
    let first = request_of(first, &format!("{field}.first"))?;
    // passes.drawing: assert given.placed.native_rows is not None.
    let given = first.placed.native_rows.as_ref().ok_or_else(|| {
        format!(
            "{field}.first.placed.native_rows: unset, where a drawing request's first \
             request places native rows"
        )
    })?;
    let native_rows = rows_of(rows, &format!("{field}.native_rows"))?;
    // row_places._moved: zip(placed.frames, moved.frames, strict=True) and
    // the rows alike, which pairs the drawing's with the first request's by
    // their order and moves what stands on each by the other's offset.
    let rows_of_names =
        |rows: &Rows| -> Vec<String> { rows.rows.iter().map(|r| r.name.clone()).collect() };
    let frames_of =
        |rows: &Rows| -> Vec<String> { rows.frames.iter().map(|f| f.name.clone()).collect() };
    for (what, again, before) in [
        ("rows", rows_of_names(&native_rows), rows_of_names(given)),
        ("frames", frames_of(&native_rows), frames_of(given)),
    ] {
        if again != before {
            return Err(format!(
                "{field}.native_rows.{what}: {}, where the first request's are {}, in their order",
                list(&again),
                list(&before)
            ));
        }
    }
    let decision = decision_of(decision, &format!("{field}.decision"))?;
    let shapes = shapes_of(&message.shapes, &format!("{field}.shapes"))?;
    let extent = extent_of(message.extent.as_option(), field)?;
    Ok(Drawing {
        first,
        decision,
        native_rows,
        shapes,
        extent,
    })
}

fn decision_of(message: &lowering::Decision, field: &str) -> Result<Decision, String> {
    let clusters = required(message.clusters.as_option(), "clusters", field)?;
    let discovery = required(message.discovery.as_option(), "discovery", field)?;
    let choices = message
        .choices
        .iter()
        .enumerate()
        .map(|(i, c)| choice_of(c, &format!("{field}.choices[{i}]")))
        .collect::<Result<Vec<CutChoice>, String>>()?;
    let chosen = unique(
        &format!("{field}.chosen"),
        message
            .chosen
            .iter()
            .map(|c| Ok((c.choice.clone(), c.option))),
        |k| repr(k),
    )?;
    check_chosen(&choices, &chosen, field)?;
    let offsets = unique(
        &format!("{field}.offsets"),
        message
            .offsets
            .iter()
            .map(|o| Ok((o.variable.clone(), o.value))),
        |k| repr(k),
    )?;
    let orders = orders_of(&message.orders, &format!("{field}.orders"))?;
    let clusters = clusters_of(clusters, &format!("{field}.clusters"))?;
    let crossings = members(
        &format!("{field}.crossings"),
        message
            .crossings
            .iter()
            .enumerate()
            .map(|(i, c)| crossing_of(c, &format!("{field}.crossings[{i}]"))),
        crossing_repr,
    )?;
    let targets = unique(
        &format!("{field}.targets"),
        message.targets.iter().enumerate().map(|(i, t)| {
            let cuts = members(
                &format!("{field}.targets[{i}].cuts"),
                t.cuts.iter().cloned().map(Ok),
                |k| repr(k),
            )?;
            Ok((t.via.clone(), cuts.into_iter().collect()))
        }),
        |k| repr(k),
    )?;
    let stated = members(
        &format!("{field}.stated"),
        message.stated.iter().cloned().map(Ok),
        |k| repr(k),
    )?;
    let discovery = discovery_of(discovery, &format!("{field}.discovery"))?;
    Ok(Decision {
        chosen,
        offsets,
        gaps: message.gaps.clone(),
        orders,
        apart: message.apart.clone(),
        clusters,
        crossings: crossings.into_iter().collect(),
        choices,
        targets,
        stated: stated.into_iter().collect(),
        discovery,
    })
}

/// Refuse `chosen` unless it takes, for each of `choices` and no other, an
/// option of its every way, as the draw pass reads it, that the choice
/// doesn't leave out, as the decide pass takes none (`_check_chosen`).
fn check_chosen(
    choices: &[CutChoice],
    chosen: &Ordered<String, i64>,
    field: &str,
) -> Result<(), String> {
    let mut by_name: HashMap<&str, &CutChoice> = HashMap::new();
    for (i, c) in choices.iter().enumerate() {
        // via_rows: st.out[c.name] and the binaries
        // "$binary.cuts.<name>.<k>", keyed by the choice's name.
        if by_name.insert(&c.name, c).is_some() {
            return Err(format!(
                "{field}.choices[{i}].name: {} comes twice",
                repr(&c.name)
            ));
        }
    }
    for (name, &option) in chosen.iter() {
        let Some(choice) = by_name.get(name.as_str()) else {
            continue; // read by no choice
        };
        let every = choice.every_way();
        // passes._draw_pass: c.options[chosen[c.name]] of every_way(c): an
        // index past them fails, and one below 0 takes another option.
        let index = usize::try_from(option)
            .ok()
            .filter(|&k| k < every.options.len());
        let Some(index) = index else {
            return Err(format!(
                "{field}.chosen: {}'s option {option}, where its every way has {}",
                repr(name),
                every.options.len()
            ));
        };
        let taken = way(&every.options[index]);
        // via_rows: an option whose way its choice leaves out gives no
        // room (`keep`), and the draw pass's choice of that one alone none.
        if every.left_out.contains(&taken) {
            let words = match taken {
                Way::X => "x",
                Way::Y => "y",
                Way::One => "one cut",
            };
            return Err(format!(
                "{field}.chosen: {}'s option {option}, {words}, a way that its options leave out",
                repr(name)
            ));
        }
    }
    for c in choices {
        // passes._draw_pass: chosen[c.name] for each choice.
        if chosen.get(&c.name).is_none() {
            return Err(format!("{field}.chosen: none for choice {}", repr(&c.name)));
        }
    }
    Ok(())
}

/// The choice that `message` holds (`_choice_of`): refused also where it has
/// no option, or an option has no cut or other cuts than the first's, which
/// the decide pass reads as every option's, each option's way its first
/// cut's (`every_way`, `way`). Its options' cuts in another order, or ways
/// that differ at an option's cuts, are taken: `every_way` reads them so.
fn choice_of(message: &lowering::CutChoice, field: &str) -> Result<CutChoice, String> {
    // via_choices.every_way: choice.options[0].
    let Some(first) = message.options.first() else {
        return Err(format!(
            "{field}.options: none, where a choice has one or more"
        ));
    };
    let cuts: Vec<String> = first.ways.iter().map(|w| w.cut.clone()).collect();
    // via_choices.way: option[0][1], of every option, which have the first's
    // cuts.
    if cuts.is_empty() {
        return Err(format!(
            "{field}.options[0].ways: none, where an option has one"
        ));
    }
    let mut sorted_cuts = cuts.clone();
    sorted_cuts.sort();
    for (i, o) in message.options.iter().enumerate() {
        let theirs: Vec<String> = o.ways.iter().map(|w| w.cut.clone()).collect();
        let mut sorted_theirs = theirs.clone();
        sorted_theirs.sort();
        if sorted_theirs != sorted_cuts {
            return Err(format!(
                "{field}.options[{i}]: its cuts {}, where the first option's are {}",
                list(&theirs),
                list(&cuts)
            ));
        }
    }
    let members_of = message
        .members
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let cuts = members(
                &format!("{field}.members[{i}].cuts"),
                m.cuts.iter().cloned().map(Ok),
                |k| repr(k),
            )?;
            Ok((m.via.clone(), cuts.into_iter().collect()))
        })
        .collect::<Result<Vec<(String, BTreeSet<String>)>, String>>()?;
    let options = message
        .options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            o.ways
                .iter()
                .enumerate()
                .map(|(j, w)| {
                    Ok((
                        w.cut.clone(),
                        way_of(&w.way, &format!("{field}.options[{i}].ways[{j}].way"))?,
                    ))
                })
                .collect::<Result<Vec<(String, Way)>, String>>()
        })
        .collect::<Result<Vec<Vec<(String, Way)>>, String>>()?;
    let left_out = members(
        &format!("{field}.left_out"),
        message
            .left_out
            .iter()
            .enumerate()
            .map(|(i, w)| way_of(w, &format!("{field}.left_out[{i}]"))),
        |w| w.repr().to_string(),
    )?;
    Ok(CutChoice {
        name: message.name.clone(),
        members: members_of,
        options,
        axis: message.axis.clone(),
        line: message.line.clone(),
        left_out: left_out.into_iter().collect(),
        free: message.free.clone(),
    })
}

/// A way of a via's cuts (`_WAYS`): refused where it is UNSPECIFIED or
/// unknown.
fn way_of(value: &EnumValue<lowering::cut_choice::Way>, field: &str) -> Result<Way, String> {
    use lowering::cut_choice::Way as W;
    Ok(match word(value, field)? {
        W::X => Way::X,
        W::Y => Way::Y,
        _ => Way::One,
    })
}

/// The arrays' rule that `message` holds (`_clusters_of`): refused also
/// where a layer of a pair of two vias, or of a via held apart from some
/// holders' cuts drawn before, has no gaps, which the rule reads there
/// (`Clusters.gap`, `Clusters.before_gap`). A pair of other than two vias
/// holds no two cuts apart, nor a via of no holders, and each is taken.
fn clusters_of(message: &lowering::Clusters, field: &str) -> Result<Clusters, String> {
    let layers: HashSet<&str> = message.gaps.iter().map(|g| g.layer.as_str()).collect();
    let mut read: Vec<(String, &str)> = Vec::new();
    for (i, p) in message.pairs.iter().enumerate() {
        // Clusters.gap: self.gaps[a.layer], for a pair of two vias alone.
        if p.vias.iter().collect::<HashSet<_>>().len() == 2 {
            read.push((format!("pairs[{i}]"), &p.layer));
        }
    }
    for (i, b) in message.before.iter().enumerate() {
        // Clusters.before_gap: self.gaps[a.layer], where the via is held
        // apart from some holder's cuts; from none it reads no gap.
        if !b.holders.is_empty() {
            read.push((format!("before[{i}]"), &b.layer));
        }
    }
    for (at, layer) in read {
        if !layers.contains(layer) {
            return Err(format!(
                "{field}.{at}.layer: {}, of which gaps holds none",
                repr(layer)
            ));
        }
    }
    let pairs = members(
        &format!("{field}.pairs"),
        message.pairs.iter().enumerate().map(|(i, p)| {
            let vias = members(
                &format!("{field}.pairs[{i}].vias"),
                p.vias.iter().cloned().map(Ok),
                |k| repr(k),
            )?;
            Ok((
                p.layer.clone(),
                vias.into_iter().collect::<BTreeSet<String>>(),
            ))
        }),
        |(layer, vias)| {
            let vias: Vec<String> = vias.iter().cloned().collect();
            format!("({}, {})", repr(layer), list(&vias))
        },
    )?;
    let gaps = unique(
        &format!("{field}.gaps"),
        message
            .gaps
            .iter()
            .map(|g| Ok((g.layer.clone(), (g.space, g.past)))),
        |k| repr(k),
    )?;
    let tight = members(
        &format!("{field}.tight"),
        message
            .tight
            .iter()
            .map(|t| Ok((t.via.clone(), t.layer.clone()))),
        |(via, layer)| format!("({}, {})", repr(via), repr(layer)),
    )?;
    let before = unique(
        &format!("{field}.before"),
        message.before.iter().enumerate().map(|(i, b)| {
            let holders = members(
                &format!("{field}.before[{i}].holders"),
                b.holders.iter().cloned().map(Ok),
                |k| repr(k),
            )?;
            Ok((
                (b.via.clone(), b.layer.clone()),
                Before {
                    holders: holders.into_iter().collect(),
                    crowded: b.crowded,
                },
            ))
        }),
        |(via, layer)| format!("({}, {})", repr(via), repr(layer)),
    )?;
    Ok(Clusters {
        pairs: pairs.into_iter().collect(),
        gaps,
        tight: tight.into_iter().collect(),
        before,
    })
}

fn crossing_of(message: &lowering::Crossing, field: &str) -> Result<Crossing, String> {
    let band = required(message.band.as_option(), "band", field)?;
    Ok(Crossing {
        owner: message.owner.clone(),
        layer: message.layer.clone(),
        band: Band {
            statement: band.statement.clone(),
            row: band.row.clone(),
            y0: band.y0,
            y1: band.y1,
            frame: band.frame.clone(),
        },
    })
}

fn discovery_of(message: &lowering::Discovery, field: &str) -> Result<Discovery, String> {
    Ok(Discovery {
        groups: message.groups.iter().map(|g| g.vias.clone()).collect(),
        passes: message
            .passes
            .iter()
            .enumerate()
            .map(|(i, f)| found_of(f, &format!("{field}.passes[{i}]")))
            .collect::<Result<Vec<Found>, String>>()?,
    })
}

fn found_of(message: &lowering::Found, field: &str) -> Result<Found, String> {
    let clusters = match message.clusters.as_option() {
        Some(clusters) => Some(clusters_of(clusters, &format!("{field}.clusters"))?),
        None => None,
    };
    let candidates: Option<Candidates> = match message.candidates.as_option() {
        Some(given) => Some((
            orders_of(&given.forced, &format!("{field}.candidates.forced"))?,
            given
                .pairs
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    orders_of(
                        &p.relations,
                        &format!("{field}.candidates.pairs[{i}].relations"),
                    )
                })
                .collect::<Result<Vec<Vec<SpatialOrder>>, String>>()?,
        )),
        None => None,
    };
    Ok(Found {
        clusters,
        candidates,
    })
}

/// Orders (`_orders_of`): each refused where graph_messages.py's
/// `order_of_message` refuses it.
fn orders_of(orders: &[SpatialOrder], field: &str) -> Result<Vec<SpatialOrder>, String> {
    for (i, o) in orders.iter().enumerate() {
        graph_messages::check_order(o, &format!("{field}[{i}]"))?;
    }
    Ok(orders.to_vec())
}

/// An object of the request's own (`_object_of`): refused where its
/// rectangle is unset or empty, and after `field` where rows_messages.py
/// refuses it.
fn object_of(message: &view::Object, field: &str) -> Result<Object, String> {
    let rect = required(message.rect.as_option(), "rect", field)?;
    rect_of(rect, &format!("{field}.rect"))?;
    rows_messages::object_of_message(message, "object").map_err(|e| format!("{field}: {e}"))
}

/// The native rows that `message` holds (`_rows_of`), refused as
/// rows_messages.py refuses them, after `field`, and where the lowering
/// would read them wrongly or fail on them, each check no stricter than the
/// read that messages.py's comment names: a row's frame, a frame's first and
/// last rows, an anchor's, an owner's, a reach's, a step's and, where frames
/// stand, the alignment's rows, each naming none; and `least`, `stated`
/// unless empty, and, where frames stand, `frame_gaps`, each of another
/// length than the gaps that it lists.
fn rows_of(message: &view::Rows, field: &str) -> Result<Rows, String> {
    let rows = rows_messages::rows_of_message(message).map_err(|e| format!("{field}: {e}"))?;
    let names: HashSet<&str> = rows.rows.iter().map(|r| r.name.as_str()).collect();
    let frames: HashSet<&str> = rows.frames.iter().map(|f| f.name.as_str()).collect();
    for (i, r) in rows.rows.iter().enumerate() {
        if !frames.is_empty() && !frames.contains(r.frame.as_str()) {
            return Err(format!(
                "{field}.rows[{i}].frame: {} names no frame",
                repr(&r.frame)
            ));
        }
    }
    let mut named: Vec<(String, &str)> = Vec::new();
    for (i, f) in message.frames.iter().enumerate() {
        if let (Some(first), Some(last)) = (f.rows.first(), f.rows.last()) {
            named.push((format!("frames[{i}].rows"), first));
            named.push((format!("frames[{i}].rows"), last));
        }
    }
    for (i, a) in message.anchors.iter().enumerate() {
        named.push((format!("anchors[{i}].row"), &a.row));
    }
    for (i, o) in message.owners.iter().enumerate() {
        named.push((format!("owners[{i}].row"), &o.row));
    }
    for (i, r) in message.reaches.iter().enumerate() {
        named.push((format!("reaches[{i}]"), &r.lower));
        named.push((format!("reaches[{i}]"), &r.upper));
    }
    for (i, s) in message.stepped.iter().enumerate() {
        for (j, step) in s.steps.iter().enumerate() {
            let at = format!("stepped[{i}].steps[{j}]");
            named.push((at.clone(), &step.reach.lower));
            named.push((at.clone(), &step.reach.upper));
            for a in &step.apart {
                named.push((at.clone(), &a.lower));
                named.push((at.clone(), &a.upper));
            }
        }
    }
    if let (false, Some(Align::Named(aligned))) = (frames.is_empty(), &rows.align) {
        for (k, n) in aligned.iter().take(rows.frames.len()).enumerate() {
            named.push((format!("align.rows[{k}]"), n));
        }
    }
    for (at, name) in named {
        if !names.contains(name) {
            return Err(format!("{field}.{at}: {} names no row", repr(name)));
        }
    }
    let gaps = rows.adjacent().len();
    for (what, listed, gaps, read) in [
        ("least", rows.least.len(), gaps, true),
        ("stated", rows.stated.len(), gaps, !rows.stated.is_empty()),
        (
            "frame_gaps",
            rows.frame_gaps.len(),
            rows.frames.len().saturating_sub(1),
            !frames.is_empty(),
        ),
    ] {
        if read && listed != gaps {
            return Err(format!(
                "{field}.{what}: holds {listed}, where the rows have {gaps} gaps"
            ));
        }
    }
    Ok(rows)
}

/// A pin's shape (`_pin_shape`): refused where it is unset, and as
/// `shape_of` refuses it.
fn pin_shape(message: &view::Pin, field: &str) -> Result<Shape, String> {
    let shape = required(message.shape.as_option(), "shape", field)?;
    shape_of(shape, &format!("{field}.shape"))
}

/// The shape that `message`, `field`, holds (`shape_of`): refused where its
/// rectangle is unset or empty, or its source is a value that cell.proto
/// doesn't know.
fn shape_of(message: &ShapeMessage, field: &str) -> Result<Shape, String> {
    required(message.rect.as_option(), "rect", field)?;
    rows_messages::shape_of_message(message, field)
}

/// Each of `shapes` (`_shapes_of`), or the first refusal of them.
fn shapes_of(shapes: &[ShapeMessage], field: &str) -> Result<Vec<Shape>, String> {
    shapes
        .iter()
        .enumerate()
        .map(|(i, s)| shape_of(s, &format!("{field}[{i}]")))
        .collect()
}

/// An extent (`_extent_of`): None where it is unset, refused where empty.
fn extent_of(extent: Option<&RectMessage>, field: &str) -> Result<Option<Rect>, String> {
    extent
        .map(|e| rect_of(e, &format!("{field}.extent")))
        .transpose()
}

/// The rectangle that `message`, `field`, holds (`rect_of`): refused where
/// it is empty.
fn rect_of(message: &RectMessage, field: &str) -> Result<Rect, String> {
    rows_messages::rect_of(message, field)
}

/// An edge of a cell (`_EDGES`): refused where it is UNSPECIFIED or
/// unknown.
fn edge_of(value: &EnumValue<port::Edge>, field: &str) -> Result<Edge, String> {
    Ok(match word(value, field)? {
        port::Edge::TOP => Edge::Top,
        port::Edge::BOTTOM => Edge::Bottom,
        port::Edge::LEFT => Edge::Left,
        _ => Edge::Right,
    })
}

/// The value of an enum (`value_of`): refused where it is UNSPECIFIED (0)
/// or unknown. Every value that its file knows but 0 is a word of the
/// Python's mapping, so that the caller's match takes each of them.
fn word<E: Enumeration>(value: &EnumValue<E>, field: &str) -> Result<E, String> {
    match value {
        _ if value.to_i32() == 0 => Err(format!("{field}: unspecified")),
        EnumValue::Known(known) => Ok(*known),
        EnumValue::Unknown(number) => Err(format!("{field}: unknown value {number}")),
    }
}

/// `value`, a message's field of a message that a record requires
/// (`required`): refused, naming `field` and its `name`, where it is unset.
fn required<'a, T>(value: Option<&'a T>, name: &str, field: &str) -> Result<&'a T, String> {
    value.ok_or_else(|| format!("{field}.{name}: unset"))
}

/// `items` as a mapping, in their order, each item read before its key is
/// checked (`unique`): the first refusal of an item, or of a key that comes
/// twice, which `repr` writes as Python's repr does.
pub(crate) fn unique<K: Clone + Eq + Hash, V>(
    field: &str,
    items: impl Iterator<Item = Result<(K, V), String>>,
    repr: impl Fn(&K) -> String,
) -> Result<Ordered<K, V>, String> {
    let mut found = Ordered::new();
    for item in items {
        let (key, value) = item?;
        if found.get(&key).is_some() {
            return Err(format!("{field}: {} comes twice", repr(&key)));
        }
        found.insert(key, value);
    }
    Ok(found)
}

/// `items` as a set, each once, in their order, each item read before it
/// is checked (`members`): the first refusal of an item, or of one that
/// comes twice, which `repr` writes as Python's repr does.
fn members<T: Clone + Eq + Hash>(
    field: &str,
    items: impl Iterator<Item = Result<T, String>>,
    repr: impl Fn(&T) -> String,
) -> Result<Vec<T>, String> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let item = item?;
        if !seen.insert(item.clone()) {
            return Err(format!("{field}: {} comes twice", repr(&item)));
        }
        found.push(item);
    }
    Ok(found)
}

/// A list of strs as Python's repr writes it.
fn list(items: &[String]) -> String {
    let reprs: Vec<String> = items.iter().map(|s| repr(s)).collect();
    format!("[{}]", reprs.join(", "))
}

/// A crossing as Python's repr writes results.py's `Crossing`.
pub(crate) fn crossing_repr(c: &Crossing) -> String {
    let b = &c.band;
    format!(
        "Crossing(owner={}, layer={}, band=Band(statement={}, row={}, y0={}, y1={}, frame={}))",
        repr(&c.owner),
        repr(&c.layer),
        repr(&b.statement),
        repr(&b.row),
        b.y0,
        b.y1,
        repr(&b.frame)
    )
}

/// A shape as Python's repr writes cell.py's `Shape`, its source by its
/// number.
pub(crate) fn shape_repr(s: &Shape) -> String {
    let r = &s.rect;
    format!(
        "Shape(layer={}, rect=Rect(x0={}, y0={}, x1={}, y1={}), net={}, source={}, \
         relaxed_strip={})",
        repr(&s.layer),
        r.x0,
        r.y0,
        r.x1,
        r.y1,
        repr(&s.net),
        s.source,
        if s.relaxed_strip { "True" } else { "False" }
    )
}

#[cfg(test)]
#[path = "messages_tests.rs"]
mod tests;

// The decoding held to the Python's on every case that message_cases.py
// writes in the build, which goes with the Python decoders at the swap
// (proposals/lowering_in_rust.md, step 10).
#[cfg(test)]
#[path = "message_cases_tests.rs"]
mod cases;
