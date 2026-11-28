//! Names reversed, for the test that the lowering draws a graph the same
//! whatever its objects are called (routing/renaming.py's `reversing`,
//! `renamed_statements` and `fingerprints`, built in Rust): ties in the
//! metric solve's objective were once broken in the names' order, which
//! moved the StrongARM's outputs' steps when a column was renamed.
//! `reversing` renames a graph's objects and keeps its order;
//! `renamed_statements` renames the vias that a block's statements name as
//! the graph does; `lowered_both` lowers a specimen's graph and its
//! renaming on rows placed afresh by the drawing's own placement
//! (rows_cases' `segment_cases`), each applied by the drawing's own
//! `applied`. A crate of its own beside rows_cases, whose helpers it uses:
//! a test's library, which no action's program links.

use std::collections::{BTreeMap, BTreeSet};

use buffa::MessageField;
use cell_rust_proto::ledare::RelaxationStatement;
use circuit_rust_proto::ledare::{device, intent, module};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind as Node;
use lowering_cases::{drawn, first, result_of};
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use rows_cases::segment_cases::Prepared;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;

/// The name of a node.
pub fn node_name(node: &graph::Node) -> &str {
    match &node.kind {
        Some(Node::Pin(p)) => &p.name,
        Some(Node::Junction(j)) => &j.name,
        Some(Node::Via(v)) => &v.name,
        Some(Node::Boundary(b)) => &b.name,
        None => panic!("a node of a kind"),
    }
}

/// The names that `reversing` gives `graph`'s objects and `objects`, by
/// their names, sorting in reverse (`_reversed`): every name of a node, a
/// segment, an object, a correspondence, an access, a spacing, a width, a
/// statement of the same metal, a within (and its item and object), a
/// distance (and its two items) and an order's item, the last in order
/// n000001.
pub fn reversed_names(
    graph: &graph::Graph,
    objects: &[placed::Object],
) -> BTreeMap<String, String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    names.extend(graph.nodes.iter().map(|n| node_name(n).to_string()));
    names.extend(graph.segments.iter().map(|s| s.name.clone()));
    names.extend(objects.iter().map(|o| o.name.clone()));
    names.extend(graph.correspondences.iter().map(|c| c.name.clone()));
    names.extend(graph.accesses.iter().map(|a| a.name.clone()));
    names.extend(graph.spacings.iter().map(|s| s.name.clone()));
    names.extend(graph.widths.iter().map(|w| w.name.clone()));
    names.extend(graph.same_metals.iter().map(|m| m.name.clone()));
    for w in &graph.withins {
        names.extend([w.name.clone(), w.item.clone(), w.object.clone()]);
    }
    for d in &graph.distances {
        names.extend([d.name.clone(), d.first.clone(), d.second.clone()]);
    }
    for o in &graph.orders {
        names.extend(o.items.iter().cloned());
    }
    let count = names.len();
    names
        .into_iter()
        .enumerate()
        .map(|(k, name)| (name, format!("n{:06}", count - k)))
        .collect()
}

/// `graph` and `objects` with every name renamed by `reversed_names` so
/// that the names sort in reverse, each object's record as it was, pins
/// keeping their native sources; a renamed spacing's, width's, within's and
/// distance's label dropped, as their reasons name them by their names
/// (`reversing`).
pub fn reversing(
    graph: &graph::Graph,
    objects: &[placed::Object],
) -> (graph::Graph, Vec<placed::Object>) {
    let new = reversed_names(graph, objects);
    let name = |old: &str| -> String {
        new.get(old)
            .unwrap_or_else(|| panic!("a name for {old}"))
            .clone()
    };
    let mut renamed = graph.clone();
    for node in &mut renamed.nodes {
        match node.kind.as_mut().expect("a node of a kind") {
            Node::Pin(p) => p.name = name(&p.name),
            Node::Junction(j) => j.name = name(&j.name),
            Node::Boundary(b) => b.name = name(&b.name),
            Node::Via(v) => {
                v.name = name(&v.name);
                v.at = v.at.as_deref().map(name);
                if let Some(on) = v.on.as_option_mut() {
                    on.first = name(&on.first);
                    on.second = name(&on.second);
                }
            }
        }
    }
    for s in &mut renamed.segments {
        s.name = name(&s.name);
        s.start = name(&s.start);
        s.end = name(&s.end);
    }
    for o in &mut renamed.orders {
        o.items = o.items.iter().map(|i| name(i)).collect();
    }
    for e in &mut renamed.exports {
        e.segment = name(&e.segment);
        e.parts = e.parts.iter().map(|p| name(p)).collect();
    }
    for c in &mut renamed.correspondences {
        c.name = name(&c.name);
        for pair in &mut c.pairs {
            pair.first = name(&pair.first);
            pair.second = name(&pair.second);
        }
        if let Some(about) = c.about.as_option_mut() {
            about.first = name(&about.first);
            about.second = name(&about.second);
        }
    }
    for a in &mut renamed.accesses {
        a.name = name(&a.name);
        a.pin = name(&a.pin);
        a.landing = name(&a.landing);
        a.envelope = a.envelope.iter().map(|e| name(e)).collect();
    }
    for s in &mut renamed.spacings {
        s.name = name(&s.name);
        s.label.clear();
    }
    for w in &mut renamed.widths {
        w.name = name(&w.name);
        w.label.clear();
    }
    for m in &mut renamed.same_metals {
        m.name = name(&m.name);
    }
    for w in &mut renamed.withins {
        w.name = name(&w.name);
        w.item = name(&w.item);
        w.object = name(&w.object);
        w.label.clear();
    }
    for d in &mut renamed.distances {
        d.name = name(&d.name);
        d.first = name(&d.first);
        d.second = name(&d.second);
        d.label.clear();
    }
    let objects = objects
        .iter()
        .map(|o| placed::Object {
            name: name(&o.name),
            ..o.clone()
        })
        .collect();
    (renamed, objects)
}

/// `statements`, each of the vias that keep one cut (`single_cuts`'s
/// `at`), two (`two_cuts`) or no end pads (`no_end_pads`'s `at`) with its
/// vias renamed by `names`, sorted, as the statements write them; the
/// others as they are (`renamed_statements`).
pub fn renamed_statements(
    statements: &[Statement],
    names: impl Fn(&str) -> String,
) -> Vec<Statement> {
    let renamed = |at: &[String]| -> Vec<String> {
        let mut found: Vec<String> = at.iter().map(|v| names(v)).collect();
        found.sort();
        found
    };
    statements
        .iter()
        .map(|s| {
            let mut s = s.clone();
            match s.kind.as_mut() {
                Some(Stated::SingleCuts(single)) if !single.at.is_empty() => {
                    single.at = renamed(&single.at);
                }
                Some(Stated::TwoCuts(two)) if !two.at.is_empty() => two.at = renamed(&two.at),
                Some(Stated::NoEndPads(relaxed)) if !relaxed.at.is_empty() => {
                    let RelaxationStatement { at, .. } = relaxed.as_mut();
                    *at = renamed(at);
                }
                _ => {}
            }
            s
        })
        .collect()
}

/// A specimen's graph lowered and applied by the drawing's own `applied`:
/// the specimen, the lowering's result, and its cell as the layout holds it
/// (`Cell.fingerprint`'s message, draw_finishing's `cell_message`).
pub struct Lowered {
    pub case: Prepared,
    pub result: lowering::Result,
    pub cell: cell_rust_proto::ledare::Cell,
}

fn lowered(mut case: Prepared, request: lowering::Request) -> Lowered {
    let result = result_of(&first(request));
    case.placed.apply(&result);
    let cell =
        draw_finishing::cell_message(&case.placed.inputs.package.top, &case.placed.drawing.cell);
    Lowered { case, result, cell }
}

/// `graph` lowered on the specimen that `placed` places afresh, with its
/// names, and with their order reversed (`reversing`), `stated` stated
/// after the layout's statements, and, where `restate`, the vias that
/// every statement of the request names, the layout's and `stated`,
/// renamed with them (`renamed_statements`), as `fingerprints` lowered
/// them (`_restated`, of the layout's whole list): the first lowering, the
/// renamed one, and the names that it took.
pub fn lowered_both(
    placed: impl Fn() -> Prepared,
    graph: &graph::Graph,
    stated: &[Statement],
    restate: bool,
) -> (Lowered, Lowered, BTreeMap<String, String>) {
    let case = placed();
    let objects = case.objects.clone();
    let request = case.request(graph, Some(objects.clone()), stated);
    let named = lowered(case, request);
    let new = reversed_names(graph, &objects);
    let (renamed_graph, renamed_objects) = reversing(graph, &objects);
    let case = placed();
    let mut request = case.request(&renamed_graph, Some(renamed_objects), stated);
    if restate {
        request.stated = renamed_statements(&request.stated, |via| {
            new.get(via).cloned().unwrap_or_else(|| via.to_string())
        });
    }
    let renamed = lowered(case, request);
    (named, renamed, new)
}

/// The vias that a lowering found of the statements that name vias
/// (`Layout._vias_found`).
pub fn vias_found(lowered: &Lowered) -> BTreeSet<String> {
    drawn(&lowered.result).vias_found.iter().cloned().collect()
}

/// The names that a request's renaming gives: the graph's and its objects'
/// (`reversed_names`), and the nets', each sorting in reverse of the old.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub graph: BTreeMap<String, String>,
    pub nets: BTreeMap<String, String>,
}

/// The nets of `request`'s circuit, its ports' and its netlist's, renamed
/// so that they sort in reverse, the last q000001.
pub fn reversed_nets(request: &lowering::Request) -> BTreeMap<String, String> {
    let module = request
        .circuit
        .as_option()
        .and_then(|c| c.module.as_option())
        .expect("a circuit's module");
    let mut nets: BTreeSet<String> = module.ports.iter().map(|p| p.name.clone()).collect();
    if let Some(module::Body::Netlist(netlist)) = &module.body {
        nets.extend(netlist.nets.iter().cloned());
    }
    let count = nets.len();
    nets.into_iter()
        .enumerate()
        .map(|(k, net)| (net, format!("q{:06}", count - k)))
        .collect()
}

/// `old`, a net, by its new name; no net as no net, and one that the
/// circuit lacks, which a case names to be refused, as it is written.
fn net_of(nets: &BTreeMap<String, String>, old: &str) -> String {
    nets.get(old).cloned().unwrap_or_else(|| old.to_string())
}

fn rename_shape(shape: &mut cell_rust_proto::ledare::Shape, nets: &BTreeMap<String, String>) {
    shape.net = net_of(nets, &shape.net);
}

/// The nets and names that a statement names, renamed: a statement of
/// single cuts', a relaxation's, a width's and a shield's nets, an order's
/// two items, and a side's via and item, by the graph's names, a name that
/// the graph doesn't give as it is; a statement of two cuts or of
/// the cuts' mode names none; another kind fails the test, as the renaming
/// would miss what it names.
fn rename_statement_nets(statement: &mut Statement, names: &Names) {
    let nets = &names.nets;
    let renamed = |list: &mut Vec<String>| {
        for n in list.iter_mut() {
            *n = net_of(nets, n);
        }
        list.sort();
    };
    match statement.kind.as_mut() {
        Some(Stated::SingleCuts(single)) => renamed(&mut single.nets),
        Some(
            Stated::LeastWidths(r)
            | Stated::NoEndPads(r)
            | Stated::NoNotchFill(r)
            | Stated::LeastEndCaps(r)
            | Stated::LeastEnclosures(r)
            | Stated::LeastSpaces(r),
        ) => renamed(&mut r.nets),
        Some(Stated::Widened(w)) => renamed(&mut w.nets),
        Some(Stated::Shielded(shield)) => {
            shield.net = net_of(nets, &shield.net);
            shield.by = net_of(nets, &shield.by);
        }
        Some(Stated::Ordered(order)) => {
            for item in [&mut order.first, &mut order.second] {
                if let Some(name) = names.graph.get(item.as_str()) {
                    *item = name.clone();
                }
            }
        }
        Some(Stated::Sided(side)) => {
            for item in [&mut side.via, &mut side.other] {
                if let Some(name) = names.graph.get(item.as_str()) {
                    *item = name.clone();
                }
            }
        }
        Some(Stated::TwoCuts(_) | Stated::CutChoices(_)) => {}
        other => panic!("a statement that the renaming doesn't rename: {other:?}"),
    }
}

/// `request` with every name renamed so that the names sort in reverse:
/// its graph's and its objects' (`reversing`), the vias that its
/// statements name, every statement of the layout's and the test's
/// (`renamed_statements`), and its nets throughout, the circuit's ports,
/// netlist (in its order) and devices,
/// the shapes drawn before the routing, the native rows' shapes, pins,
/// objects (their names too, as the objects given) and contacts, the pins
/// that the test gives, the objects, the
/// graph's exports, spacings and widths, and the statements; and the names
/// that it took. A field of nets that the renaming doesn't rename, where a
/// request holds one, fails the test.
pub fn renamed_request(request: &lowering::Request) -> (lowering::Request, Names) {
    let objects: Vec<placed::Object> = request
        .objects
        .as_option()
        .map(|o| o.objects.clone())
        .unwrap_or_default();
    let graph = request.graph.as_option().expect("a graph");
    let names = Names {
        graph: reversed_names(graph, &objects),
        nets: reversed_nets(request),
    };
    let nets = &names.nets;
    let (mut renamed_graph, renamed_objects) = reversing(graph, &objects);
    for e in &mut renamed_graph.exports {
        e.net = net_of(nets, &e.net);
    }
    for s in &mut renamed_graph.spacings {
        s.a = s.a.iter().map(|n| net_of(nets, n)).collect();
        s.b = s.b.iter().map(|n| net_of(nets, n)).collect();
    }
    for w in &mut renamed_graph.widths {
        w.nets = w.nets.iter().map(|n| net_of(nets, n)).collect();
    }
    let mut renamed = request.clone();
    renamed.graph = MessageField::some(renamed_graph);
    if let Some(given) = renamed.objects.as_option_mut() {
        given.objects = renamed_objects
            .into_iter()
            .map(|mut o| {
                o.net = net_of(nets, &o.net);
                o
            })
            .collect();
    }
    renamed.stated = renamed_statements(&request.stated, |via| {
        names
            .graph
            .get(via)
            .cloned()
            .unwrap_or_else(|| via.to_string())
    });
    for s in &mut renamed.stated {
        rename_statement_nets(s, &names);
    }
    let circuit = renamed.circuit.as_option_mut().expect("a circuit");
    for edge in &mut circuit.edges {
        edge.port = net_of(nets, &edge.port);
    }
    let module = circuit.module.as_option_mut().expect("a circuit's module");
    for p in &mut module.ports {
        p.name = net_of(nets, &p.name);
    }
    if let Some(module::Body::Netlist(netlist)) = module.body.as_mut() {
        // In its order, which the lowering keys a net by (graph_order's
        // `net`): the same circuit, its nets spelt otherwise.
        netlist.nets = netlist.nets.iter().map(|n| net_of(nets, n)).collect();
        assert!(netlist.instances.is_empty(), "a netlist of no instance");
        // A matched group names devices, which the renaming keeps; a pair
        // of symmetry devices or nets, a net of which it renames; another
        // intent may name nets that it would miss.
        for intent in &mut netlist.intents {
            match intent.kind.as_mut() {
                Some(intent::Kind::Match(_)) => {}
                Some(intent::Kind::Symmetry(pair)) => {
                    pair.a = net_of(nets, &pair.a);
                    pair.b = net_of(nets, &pair.b);
                }
                other => panic!("an intent that the renaming doesn't rename: {other:?}"),
            }
        }
        for d in &mut netlist.devices {
            match d.kind.as_mut() {
                Some(device::Kind::PdkResistor(r)) => {
                    r.a = net_of(nets, &r.a);
                    r.b = net_of(nets, &r.b);
                    r.body = net_of(nets, &r.body);
                }
                Some(device::Kind::Mosfet(m)) => {
                    m.d = net_of(nets, &m.d);
                    m.g = net_of(nets, &m.g);
                    m.s = net_of(nets, &m.s);
                    m.b = net_of(nets, &m.b);
                }
                other => panic!("a device that the renaming doesn't rename: {other:?}"),
            }
        }
    }
    let placed = renamed.placed.as_option_mut().expect("what is drawn");
    for s in &mut placed.shapes {
        rename_shape(s, nets);
    }
    for s in &mut placed.matched_terminals {
        rename_shape(s, nets);
    }
    for p in &mut placed.pin_positions {
        p.port = net_of(nets, &p.port);
    }
    if let Some(rows) = placed.native_rows.as_option_mut() {
        assert!(rows.matched_groups.is_empty(), "no matched group");
        assert!(rows.placed_channels.is_empty(), "no channel");
        for f in &mut rows.frames {
            for s in &mut f.shapes {
                rename_shape(s, nets);
            }
        }
        for s in &mut rows.shapes {
            rename_shape(s, nets);
        }
        for p in &mut rows.pins {
            if let Some(s) = p.shape.as_option_mut() {
                rename_shape(s, nets);
            }
        }
        // The rows' own objects by the names that the objects given take,
        // as the lowering keys a given object by its rows' record of it.
        for o in &mut rows.objects {
            if let Some(name) = names.graph.get(&o.name) {
                o.name = name.clone();
            }
            o.net = net_of(nets, &o.net);
        }
        for r in &mut rows.rows {
            for c in r
                .rail
                .as_option_mut()
                .into_iter()
                .chain(r.contacts.iter_mut())
            {
                if let Some(s) = c.shape.as_option_mut() {
                    rename_shape(s, nets);
                }
            }
        }
    }
    for p in &mut renamed.pins {
        if let Some(s) = p.shape.as_option_mut() {
            rename_shape(s, nets);
        }
    }
    (renamed, names)
}

/// `text` with each name that `names` gave, a token n<6 digits> or
/// q<6 digits>, by the name that it renamed, where a lowering's words or a
/// derived owner name it.
pub fn named_back(text: &str, names: &Names) -> String {
    let back: BTreeMap<&str, &str> = names
        .graph
        .iter()
        .chain(names.nets.iter())
        .map(|(old, new)| (new.as_str(), old.as_str()))
        .collect();
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut k = 0;
    while k < bytes.len() {
        let token = (bytes[k] == b'n' || bytes[k] == b'q')
            && k + 7 <= bytes.len()
            && bytes[k + 1..k + 7].iter().all(u8::is_ascii_digit)
            && (k == 0 || !bytes[k - 1].is_ascii_alphanumeric())
            && (k + 7 == bytes.len() || !bytes[k + 7].is_ascii_alphanumeric());
        if token {
            let name = &text[k..k + 7];
            if let Some(old) = back.get(name) {
                out.push_str(old);
                k += 7;
                continue;
            }
        }
        out.push(text[k..].chars().next().expect("a char"));
        k += text[k..].chars().next().expect("a char").len_utf8();
    }
    out
}

/// A shape as `summary` holds it: its owner, layer, net, rectangle and
/// whether it is a relaxed strip.
pub type ShapeSeen = (String, String, String, (i64, i64, i64, i64), bool);

/// A room as `summary` holds it: its vias, each with its net and cuts; its
/// way; its mode; the vias of the free group that it joins; and whether
/// stated.
pub type RoomSeen = (
    Vec<(String, String, Vec<String>)>,
    i32,
    i32,
    Vec<String>,
    bool,
);

/// What a lowering gave, its names by `back`: where it drew, each point by
/// its node; each shape, counted, by its owner, layer, net, rectangle and
/// whether it is a relaxed strip, as the raw result holds it; each room
/// that its solve took, by its choice, its vias and their nets and cuts,
/// its way, mode, the free group that it joins and whether stated; the
/// vias found and the cuts kept; the spacings, widths and statements of
/// the same metal that it kept, each list of names sorted and a spacing's
/// sides a pair of no order; or where it failed, the failure's kind and its
/// words as the drawing says them (failure_words' `text`), and the failure
/// itself, each of its fields, a conflict's rows and their terms among
/// them, its names by `back`.
/// A room is held by its vias, and a free group and a cut kept by the
/// vias of the rooms that they name, as the record names a group of vias,
/// a room's or a free group's, by one of them, chosen in the names' order.
#[derive(Debug, PartialEq, Eq)]
pub enum Summary {
    Drawn {
        points: BTreeMap<String, (i64, i64)>,
        shapes: BTreeMap<ShapeSeen, usize>,
        rooms: BTreeSet<RoomSeen>,
        vias_found: BTreeSet<String>,
        cuts_kept: BTreeSet<(Vec<String>, String)>,
        kept: BTreeSet<String>,
    },
    Failed {
        words: String,
        failure: String,
    },
    /// A first request that decides, where the solve moves the rows
    /// (`decided_seen`): its decide pass's point, each coordinate's variable
    /// and value, in their names' order, none merged; and the rest of the
    /// decision whole, its names by `back` field by field.
    Decided {
        point: Vec<(String, i64)>,
        rest: String,
    },
}

/// A statement that a lowering kept, its names by `back`, each list of
/// them sorted: a spacing's, a width's or a statement of the same metal's;
/// another kind fails the test, as the summary would miss what it names.
fn kept_seen(statement: &Statement, back: &impl Fn(&str) -> String) -> String {
    let sorted = |names: &[String]| -> Vec<String> {
        let mut found: Vec<String> = names.iter().map(|n| back(n)).collect();
        found.sort();
        found
    };
    match &statement.kind {
        // Its sides as a pair of no order, as the lowering writes the side
        // whose names sort first first.
        Some(Stated::Spaced(s)) => {
            let mut sides = [sorted(&s.a), sorted(&s.b)];
            sides.sort();
            format!("spaced {:?} {:?} {}", sides[0], sides[1], s.times)
        }
        Some(Stated::Widened(w)) => {
            format!("widened {:?} {} {:?}", sorted(&w.nets), w.nm, w.layers)
        }
        Some(Stated::SameMetal(m)) => {
            format!("same metal {:?} {:?}", sorted(&m.members), m.coverage)
        }
        other => panic!("a kept statement that the summary doesn't read: {other:?}"),
    }
}

/// A failure's kind and its words, as the drawing says them, its names by
/// `back`.
fn failed_seen(result: &lowering::Result, back: &impl Fn(&str) -> String) -> String {
    use lowering::__buffa::oneof::failure::Failure as Kind;
    let Some(lowering_cases::Given::Failure(given)) = &result.result else {
        panic!("a drawing or a failure: {result:?}");
    };
    let kind = match &given.failure {
        Some(Kind::Refused(r)) => format!("refused {:?}", r.kind),
        Some(other) => format!("{other:?}")
            .split('(')
            .next()
            .unwrap_or("")
            .to_string(),
        None => "none".to_string(),
    };
    back(&format!(
        "{kind}: {}",
        failure_words::text(&lowering_cases::failure(result))
    ))
}

/// `order`'s names by `back`: its items, its name and its label.
fn order_back(order: &mut graph::SpatialOrder, back: &impl Fn(&str) -> String) {
    for item in &mut order.items {
        *item = back(item);
    }
    order.name = back(&order.name);
    order.label = back(&order.label);
}

/// `clusters`' vias by `back`: its pairs', its tight ones' and those held
/// apart, with their holders.
fn clusters_back(clusters: &mut lowering::Clusters, back: &impl Fn(&str) -> String) {
    for pair in &mut clusters.pairs {
        for via in &mut pair.vias {
            *via = back(via);
        }
    }
    for tight in &mut clusters.tight {
        tight.via = back(&tight.via);
    }
    for held in &mut clusters.before {
        held.via = back(&held.via);
        for holder in &mut held.holders {
            *holder = back(holder);
        }
    }
}

/// `conflict`'s names by `back`: each row's terms' variables, its names
/// and its source; and the words that name them, each row's reason and why
/// it stopped, the one place where its names stand among words, which
/// `back` reads by its tokens there as a failure's words are read.
fn conflict_back(conflict: &mut lowering::Conflict, back: &impl Fn(&str) -> String) {
    for row in &mut conflict.rows {
        for term in &mut row.terms {
            term.variable = back(&term.variable);
        }
        for name in &mut row.names {
            *name = back(name);
        }
        row.source = back(&row.source);
        row.reason = back(&row.reason);
    }
    conflict.stopped = back(&conflict.stopped);
}

/// `decision`, a first request's, as a renaming's summary holds it
/// (`Summary::Decided`): its decide pass's point, each coordinate's
/// variable by `back`, in their order by name, as the decision writes
/// them in theirs, none merged; and the rest of the decision, each of its
/// fields that names something of the request's by `back`, field by field:
/// a choice, a via, a row, a frame, an order's items, name and label, an
/// owner, a net, a statement, and a conflict's variables, names and words,
/// its layers and cuts as they stand. Its crossings in their owners'
/// order, as it writes them in theirs; but for the solver's work, which the
/// names' order moves, as a drawing's summary holds none.
fn decided_seen(decision: &lowering::Decision, back: &impl Fn(&str) -> String) -> Summary {
    let mut d = decision.clone();
    let mut point: Vec<(String, i64)> = std::mem::take(&mut d.point)
        .into_iter()
        .map(|c| (back(&c.variable), c.value))
        .collect();
    point.sort();
    d.work = MessageField::none();
    for chosen in &mut d.chosen {
        chosen.choice = back(&chosen.choice);
    }
    for offset in &mut d.row_offsets {
        offset.row = back(&offset.row);
    }
    for offset in &mut d.frame_offsets {
        offset.frame = back(&offset.frame);
    }
    for order in &mut d.orders {
        order_back(order, back);
    }
    if let Some(clusters) = d.clusters.as_option_mut() {
        clusters_back(clusters, back);
    }
    for crossing in &mut d.crossings {
        crossing.owner = back(&crossing.owner);
        if let Some(band) = crossing.band.as_option_mut() {
            band.statement = back(&band.statement);
            band.row = back(&band.row);
            band.frame = back(&band.frame);
        }
    }
    d.crossings.sort_by(|a, b| a.owner.cmp(&b.owner));
    for choice in &mut d.choices {
        choice.name = back(&choice.name);
        for member in &mut choice.members {
            member.via = back(&member.via);
        }
        choice.free = back(&choice.free);
    }
    for target in &mut d.targets {
        target.via = back(&target.via);
    }
    for via in &mut d.stated {
        *via = back(via);
    }
    if let Some(discovery) = d.discovery.as_option_mut() {
        for group in &mut discovery.groups {
            for via in &mut group.vias {
                *via = back(via);
            }
        }
        for found in &mut discovery.passes {
            if let Some(clusters) = found.clusters.as_option_mut() {
                clusters_back(clusters, back);
            }
            if let Some(candidates) = found.candidates.as_option_mut() {
                for order in &mut candidates.forced {
                    order_back(order, back);
                }
                for pair in &mut candidates.pairs {
                    for order in &mut pair.relations {
                        order_back(order, back);
                    }
                }
                for ruled_out in &mut candidates.ruled_out {
                    for item in &mut ruled_out.items {
                        *item = back(item);
                    }
                    for ruled in &mut ruled_out.relations {
                        if let Some(order) = ruled.order.as_option_mut() {
                            order_back(order, back);
                        }
                        if let Some(conflict) = ruled.conflict.as_option_mut() {
                            conflict_back(conflict, back);
                        }
                    }
                }
            }
        }
    }
    if let Some(bounds) = d.bounds.as_option_mut() {
        for landing in &mut bounds.landings {
            if let Some(bound) = landing.bound.as_option_mut() {
                bound.access = back(&bound.access);
                if let Some(obstacle) = bound.obstacle.as_option_mut() {
                    obstacle.net = back(&obstacle.net);
                }
            }
            landing.row = back(&landing.row);
            landing.frame = back(&landing.frame);
        }
        for room in &mut bounds.rooms {
            room.owner = back(&room.owner);
            if let Some(shape) = room.shape.as_option_mut() {
                shape.net = back(&shape.net);
            }
        }
    }
    for decided in &mut d.sides {
        if let Some(side) = decided.side.as_option_mut() {
            side.via = back(&side.via);
            side.other = back(&side.other);
        }
    }
    Summary::Decided {
        point,
        rest: format!("{d:?}"),
    }
}

pub fn summary(result: &lowering::Result, back: impl Fn(&str) -> String) -> Summary {
    if let Some(lowering_cases::Given::Decision(decision)) = &result.result {
        return decided_seen(decision, &back);
    }
    let Some(lowering_cases::Given::Drawn(d)) = &result.result else {
        let Some(lowering_cases::Given::Failure(given)) = &result.result else {
            panic!("a drawing or a failure: {result:?}");
        };
        return Summary::Failed {
            words: failed_seen(result, &back),
            failure: back(&format!("{:?}", given.failure)),
        };
    };
    let mut shapes = BTreeMap::new();
    for o in &d.shapes {
        let s = o.shape.as_option().expect("a shape");
        let r = s.rect.as_option().expect("a rect");
        *shapes
            .entry((
                back(&o.owner),
                s.layer.clone(),
                back(&s.net),
                (r.x0, r.y0, r.x1, r.y1),
                s.relaxed_strip,
            ))
            .or_insert(0) += 1;
    }
    let no_rooms = Vec::new();
    let all_rooms = d.choices.as_option().map_or(&no_rooms, |c| &c.rooms);
    // The vias of the rooms that `choice` names, a room's or a free group's.
    let vias_of = |choice: &str, free: bool| -> Vec<String> {
        let mut found: Vec<String> = all_rooms
            .iter()
            .filter(|r| {
                if free {
                    r.free == choice
                } else {
                    r.choice == choice
                }
            })
            .flat_map(|r| r.vias.iter().map(|v| back(&v.via)))
            .collect();
        found.sort();
        found
    };
    let rooms = d
        .choices
        .as_option()
        .map(|c| {
            let group = |free: &str| -> Vec<String> {
                if free.is_empty() {
                    Vec::new()
                } else {
                    vias_of(free, true)
                }
            };
            c.rooms
                .iter()
                .map(|r| {
                    let mut vias: Vec<(String, String, Vec<String>)> = r
                        .vias
                        .iter()
                        .map(|v| {
                            (
                                back(&v.via),
                                back(&v.net),
                                v.cuts.iter().map(|c| back(c)).collect(),
                            )
                        })
                        .collect();
                    vias.sort();
                    (
                        vias,
                        r.way.to_i32(),
                        r.mode.to_i32(),
                        group(&r.free),
                        r.stated,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    Summary::Drawn {
        points: d
            .points
            .iter()
            .map(|p| (back(&p.name), (p.x, p.y)))
            .collect(),
        shapes,
        rooms,
        vias_found: d.vias_found.iter().map(|v| back(v)).collect(),
        cuts_kept: d
            .cuts_kept
            .iter()
            .map(|c| (vias_of(&c.choice, false), c.why.clone()))
            .collect(),
        kept: d.kept.iter().map(|k| kept_seen(k, &back)).collect(),
    }
}

/// `request` and its renaming (`renamed_request`) lowered: what each gave,
/// the renamed one's names by those that it renamed.
pub fn lowered_renamed(request: &lowering::Request) -> (Summary, Summary) {
    let (renamed, names) = renamed_request(request);
    let named = result_of(&first(request.clone()));
    let other = result_of(&first(renamed));
    (
        summary(&named, |s| s.to_string()),
        summary(&other, |s| named_back(s, &names)),
    )
}
