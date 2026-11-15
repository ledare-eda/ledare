//! The keep-off, each answer the Python's: its matched groups that ask for
//! no unrelated conductors and the crossings that it takes
//! (scratch/step7a/probe.py's `keep_off_cases`); and `kept_off`,
//! `propagated` and `check_kept_off` on the cases of `CASES`, each written
//! as lines of words that the Python's probe reads too, and its answer the
//! text that the Python gives of it (scratch/step7d/cases.py): two matched
//! MOSFETs, their gates' channels drawn before the routing in a row, and
//! routed footprints of every kind that the keep-off reads, kept off or
//! crossing the gates, by a statement of either coverage or a group that
//! asks for no unrelated conductors; its refusals; the conflicts that
//! propagating its choices finds; and the drawing's check.

#[path = "request_testing.rs"]
mod request_testing;

use cell_rust_proto::ledare::AllowUnrelatedConductors;
use circuit_rust_proto::ledare::{Device, Intent, MatchGroup, device};
use python_format::repr;
use request_testing::{first, request};
use statements_rust_proto::ledare::{Statement, statement};

use super::*;

fn mosfet(name: &str, d: &str, g: &str, s: &str, b: &str) -> Device {
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn group(members: &[&str], geometry: &[match_group::Geometry]) -> Intent {
    Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            geometry: geometry
                .iter()
                .map(|g| buffa::EnumValue::from(*g))
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The hand-written request with three MOSFETs and five matched groups,
/// one of which the layout allows unrelated conductors over.
fn grouped() -> lowering_rust_proto::ledare::lowering::Request {
    use match_group::Geometry::{EQUAL_METAL_COVERAGE as EQ, NO_UNRELATED_CONDUCTORS as NC};
    let mut m = first("sky130A");
    let module = m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    // As the Python's message makes its netlist where it sets a field of it.
    if !matches!(module.body, Some(module::Body::Netlist(_))) {
        module.body = Some(module::Body::Netlist(Box::default()));
    }
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        unreachable!("a netlist, made above");
    };
    netlist.devices.extend([
        mosfet("M1", "d1", "g", "s", "b"),
        mosfet("M2", "d2", "g", "s", "b"),
        mosfet("M3", "d3", "g3", "s", "b"),
    ]);
    netlist.intents.extend([
        group(&["M1", "M2"], &[NC]),
        group(&["M2", "M3", "R9"], &[EQ, NC]),
        group(&["M1", "R9"], &[NC]),
        group(&["M3", "M1"], &[EQ]),
        group(&["M3", "M2", "M1"], &[NC]),
    ]);
    m.stated.push(Statement {
        kind: Some(statement::Kind::AllowUnrelatedConductors(Box::new(
            AllowUnrelatedConductors {
                members: vec!["M3".into(), "M2".into(), "M1".into()],
                why: "allowed".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    m
}

#[test]
fn the_groups_that_ask_for_no_unrelated_conductors_are_the_pythons() {
    let req = request(&grouped());
    let (groups, own) = intent_groups(&req);
    let groups: Vec<String> = groups
        .iter()
        .map(|(name, members)| {
            let each: Vec<String> = members.iter().map(|m| repr(m)).collect();
            format!("({}, ({}))", repr(name), each.join(", "))
        })
        .collect();
    let own: Vec<String> = own
        .iter()
        .map(|(member, nets)| {
            let each: Vec<String> = nets.iter().map(|n| repr(n)).collect();
            format!("({}, [{}])", repr(member), each.join(", "))
        })
        .collect();
    assert_eq!(
        format!("groups [{}]\nown [{}]", groups.join(", "), own.join(", ")),
        EXPECTED_GROUPS
    );
}

#[test]
fn a_lowering_on_pinned_rows_takes_the_crossings_that_the_discovery_found() {
    use graph_rust_proto::ledare::routing::SameMetal;
    let plain = request(&first("sky130A"));
    let names = vec!["$row.a".to_string(), "$row.b".to_string()];
    let free = vec!["$row.a".to_string()];
    let none: BTreeSet<Crossing> = BTreeSet::new();
    // The crossings given, whatever the rows; none, where the rows are free
    // or there are none, or nothing states equal coverage.
    assert_eq!(
        classifying(&plain.graph, Some(&none), &names, &[]),
        Some(&none)
    );
    assert_eq!(classifying(&plain.graph, None, &names, &free), None);
    assert_eq!(classifying(&plain.graph, None, &[], &[]), None);
    assert_eq!(classifying(&plain.graph, None, &names, &[]), None);
    let mut equal = plain.graph.clone();
    equal.same_metals.push(SameMetal {
        name: "m".into(),
        members: vec!["M1".into(), "M2".into()],
        coverage: buffa::EnumValue::from(Coverage::EQUAL),
        ..Default::default()
    });
    assert_eq!(classifying(&equal, None, &names, &free), None);
    assert_eq!(classifying(&equal, Some(&none), &names, &[]), Some(&none));
    let pinned = std::panic::catch_unwind(|| classifying(&equal, None, &names, &[]).is_none());
    assert!(
        pinned.is_err(),
        "a lowering on pinned rows finds no crossings"
    );
}

/// The cases of `text` (`CASES`), each its name and its lines of words, a
/// line's words after a `#` left out.
fn cases(text: &str) -> Vec<(String, Vec<Vec<String>>)> {
    let mut found: Vec<(String, Vec<Vec<String>>)> = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim_end();
        if line.trim().is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("== ") {
            found.push((name.trim().to_string(), Vec::new()));
        } else {
            let words = line.split_whitespace().map(String::from).collect();
            found.last_mut().expect("a case's name first").1.push(words);
        }
    }
    found
}

/// What the Python gave of each case of `text` (`EXPECTED`), by its name.
fn answers(text: &str) -> Vec<(String, Vec<String>)> {
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("== ") {
            found.push((name.to_string(), Vec::new()));
        } else {
            found
                .last_mut()
                .expect("a case's name first")
                .1
                .push(line.to_string());
        }
    }
    found
}

fn expr_text(e: &Expr) -> String {
    let sign = if e.offset >= 0 { "+" } else { "" };
    format!("{}{sign}{}", e.variable, e.offset)
}

fn rect_text(r: &Rect) -> String {
    format!("({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1)
}

fn row_text(r: &Row) -> String {
    let terms: Vec<String> = r.terms.iter().map(|(n, k)| format!("{n}*{k}")).collect();
    let upper = r.upper.map_or("None".to_string(), |u| u.to_string());
    format!(
        "[{}] [{}, {upper}] {} [{}] unit {} source {}",
        terms.join(" "),
        r.lower,
        repr(&r.reason),
        r.names.join(", "),
        repr(&r.unit),
        repr(&r.source)
    )
}

fn constraints_lines<S: Solver + Clone>(c: &Constraints<S>) -> Vec<String> {
    let pinned: Vec<String> = c.pinned.iter().map(|(n, v)| format!("{n}={v}")).collect();
    let mut out = vec![format!("pinned {}", pinned.join(", "))];
    for e in &c.edges {
        out.push(format!(
            "edge {} -> {} {} {} [{}]",
            e.before,
            e.after,
            e.distance,
            repr(&e.reason),
            e.names.join(", ")
        ));
    }
    for r in c.sums() {
        out.push(format!("sum {}", row_text(r)));
    }
    for choice in &c.choices {
        for (option, binary) in &choice.options {
            let each: Vec<String> = option
                .iter()
                .map(|d| {
                    format!(
                        "{} -> {} {} {} [{}]",
                        d.before,
                        d.after,
                        d.distance,
                        repr(&d.reason),
                        d.names.join(", ")
                    )
                })
                .collect();
            out.push(format!("choice {binary}: {}", each.join("; ")));
        }
    }
    for (by, of) in &c.metric_of().determined {
        out.push(format!("determined {} : {}", by.join(", "), of.join(", ")));
    }
    let auxiliary: Vec<&str> = c.auxiliary.iter().map(String::as_str).collect();
    out.push(format!("auxiliary {}", auxiliary.join(", ")));
    let variables: Vec<&str> = c.variables.iter().map(String::as_str).collect();
    out.push(format!("variables {}", variables.join(", ")));
    out
}

fn conflict_lines(conflict: Option<&Conflict>) -> Vec<String> {
    let Some(conflict) = conflict else {
        return vec!["conflict none".into()];
    };
    let chooses = if conflict.chooses { "True" } else { "False" };
    let mut out = vec![format!(
        "conflict grid {} of {} chooses {chooses}",
        conflict.grid, conflict.of
    )];
    out.extend(conflict.rows.iter().map(|r| format!("row {}", row_text(r))));
    out
}

/// A conflict that propagation found, as `conflict_lines` writes it, each
/// row's bound exact, as the Python's int.
fn explained_lines(explained: Option<&Explained>) -> Vec<String> {
    let Some(explained) = explained else {
        return conflict_lines(None);
    };
    let mut out = vec![format!(
        "conflict grid {} of {} chooses True",
        explained.grid, explained.of
    )];
    for (row, lower) in &explained.rows {
        let mut text = row_text(row);
        // The row's bound as the text writes it, exact.
        let held = format!("] [{}, ", row.lower);
        let exact = format!("] [{lower}, ");
        text = text.replacen(&held, &exact, 1);
        out.push(format!("row {text}"));
    }
    out
}

fn error_lines(error: &Error) -> Vec<String> {
    match error {
        Error::Refused(text) => vec![format!("refused {text}")],
        Error::Constraint {
            held: None,
            reason,
            conflict,
        } => {
            let mut out = vec![format!("constraint error None {}", repr(reason))];
            out.extend(conflict_lines(conflict.as_deref()));
            out
        }
        error => vec![format!("error {error:?}")],
    }
}

fn number(word: &str) -> i64 {
    word.parse().expect("a number")
}

fn wide(word: &str) -> i128 {
    word.parse().expect("a number")
}

fn net(word: &str) -> &str {
    if word == "-" { "" } else { word }
}

fn netlist_of(m: &mut lowering_rust_proto::ledare::lowering::Request) -> &mut Netlist {
    let module = m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    if !matches!(module.body, Some(module::Body::Netlist(_))) {
        module.body = Some(module::Body::Netlist(Box::default()));
    }
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        unreachable!("a netlist, made above");
    };
    netlist
}

/// What `kept_off` reads of a case: the request, the Constraints, the
/// footprints, the shapes drawn before the routing with their rows and
/// frames, the rows' and frames' offsets, and the crossings given.
struct Built {
    request: Request,
    tech: Tech,
    constraints: Constraints<metric::Native>,
    footprints: Vec<Footprint>,
    shapes: Vec<Shape>,
    shape_rows: Ordered<Shape, String>,
    shape_frames: Ordered<Shape, String>,
    rows_at: Ordered<String, i64>,
    crossings: Option<BTreeSet<Crossing>>,
}

/// A case's inputs, as cases.py's `build` makes them.
fn built(lines: &[Vec<String>]) -> Built {
    use graph_rust_proto::ledare::routing::SameMetal as GraphSameMetal;
    use match_group::Geometry;
    let mut pdk = "sky130A";
    let mut fingers: HashMap<&str, (i32, i32)> = HashMap::new();
    let mut devices = Vec::new();
    let mut groups = Vec::new();
    let mut allows = Vec::new();
    let mut sames = Vec::new();
    let mut frozen = false;
    let mut shapes: Vec<Shape> = Vec::new();
    let mut shape_rows: Ordered<Shape, String> = Ordered::new();
    let mut shape_frames: Ordered<Shape, String> = Ordered::new();
    let mut rows_at: Ordered<String, i64> = Ordered::new();
    let mut pinned: Vec<(String, i64)> = Vec::new();
    let mut adds: Vec<(String, String, i64, String)> = Vec::new();
    let mut footprints = Vec::new();
    let mut crossings: Option<BTreeSet<Crossing>> = None;
    let mut native = false;
    for words in lines {
        let rest = &words[1..];
        match words[0].as_str() {
            "pdk" => pdk = &rest[0],
            "rows" => native = true,
            "device" => devices.push(rest),
            "fingers" => {
                fingers.insert(&rest[0], (number(&rest[1]) as i32, number(&rest[2]) as i32));
            }
            "group" => groups.push(rest),
            "allow" => allows.push(rest),
            "same" => sames.push(rest),
            "frozen" => frozen = true,
            "shape" => {
                let r = Rect::new(
                    number(&rest[2]),
                    number(&rest[3]),
                    number(&rest[4]),
                    number(&rest[5]),
                );
                let s = Shape::new(&rest[0], r, net(&rest[1]));
                shapes.push(s.clone());
                if rest.len() > 6 && rest[6] != "-" {
                    shape_rows.insert(s.clone(), rest[6].clone());
                }
                if rest.len() > 7 && rest[7] != "-" {
                    shape_frames.insert(s, rest[7].clone());
                }
            }
            "finger" => {
                let (x, length, y0, y1) = (
                    number(&rest[0]),
                    number(&rest[1]),
                    number(&rest[2]),
                    number(&rest[3]),
                );
                let (s_net, g, d_net) = (&rest[4], &rest[5], &rest[6]);
                let row = rest.get(7).filter(|r| *r != "-");
                let frame = rest.get(8).filter(|f| *f != "-");
                for s in [
                    Shape::new("diff", Rect::new(x, y0, x + length, y1), ""),
                    Shape::new("poly", Rect::new(x, y0 - 100, x + length, y1 + 100), g),
                    Shape::new("diff", Rect::new(x - 200, y0, x, y1), s_net),
                    Shape::new(
                        "diff",
                        Rect::new(x + length, y0, x + length + 200, y1),
                        d_net,
                    ),
                ] {
                    shapes.push(s.clone());
                    if let Some(row) = row {
                        shape_rows.setdefault(s.clone(), || row.clone());
                    }
                    if let Some(frame) = frame {
                        shape_frames.setdefault(s, || frame.clone());
                    }
                }
            }
            "at" => rows_at.insert(rest[0].clone(), number(&rest[1])),
            "pin" => pinned.push((rest[0].clone(), number(&rest[1]))),
            "add" => adds.push((
                rest[0].clone(),
                rest[1].clone(),
                number(&rest[2]),
                rest[3..].join(" "),
            )),
            "fp" => {
                let e = |i: usize| Expr::new(&rest[3 + 2 * i], wide(&rest[4 + 2 * i]));
                footprints.push(Footprint {
                    owner: rest[0].clone(),
                    layer: rest[1].clone(),
                    net: net(&rest[2]).into(),
                    x0: e(0),
                    y0: e(1),
                    x1: e(2),
                    y1: e(3),
                    joins: BTreeSet::new(),
                    of: Vec::new(),
                });
            }
            "crossings" => {
                crossings.get_or_insert_default();
            }
            "crossing" => {
                crossings.get_or_insert_default().insert(Crossing {
                    owner: rest[0].clone(),
                    layer: rest[1].clone(),
                    band: Band {
                        statement: rest[2].clone(),
                        row: rest[3].clone(),
                        y0: wide(&rest[4]),
                        y1: wide(&rest[5]),
                        frame: rest[6].clone(),
                    },
                });
            }
            "call" | "drawn" | "gate" | "option" | "option+" | "framed" | "choice" | "grid" => {}
            other => panic!("no such line: {other}"),
        }
    }
    let mut m = first(pdk);
    m.placed.get_or_insert_default().frozen = frozen;
    if native {
        // The hand-written rows, two frames side by side, of no gaps
        // between rows.
        let mut rows = request_testing::rows();
        rows.least.clear();
        rows.stated.clear();
        m.placed.get_or_insert_default().native_rows = buffa::MessageField::some(rows);
    }
    {
        let netlist = netlist_of(&mut m);
        for d in &devices {
            let mut device = mosfet(&d[0], &d[1], &d[2], &d[3], "b");
            let (f, mult) = fingers.get(d[0].as_str()).copied().unwrap_or((1, 1));
            if let Some(device::Kind::Mosfet(m)) = &mut device.kind {
                m.fingers = f;
                m.multiplier = mult;
            }
            netlist.devices.push(device);
        }
        for g in &groups {
            let kinds: Vec<Geometry> = g[0]
                .split('+')
                .map(|k| match k {
                    "nc" => Geometry::NO_UNRELATED_CONDUCTORS,
                    "eq" => Geometry::EQUAL_METAL_COVERAGE,
                    other => panic!("no such kind: {other}"),
                })
                .collect();
            let members: Vec<&str> = g[1..].iter().map(String::as_str).collect();
            netlist.intents.push(group(&members, &kinds));
        }
    }
    for members in &allows {
        m.stated.push(Statement {
            kind: Some(statement::Kind::AllowUnrelatedConductors(Box::new(
                AllowUnrelatedConductors {
                    members: members.to_vec(),
                    why: "allowed".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
    }
    for same in &sames {
        let coverage = if same[1] == "equal" {
            Coverage::EQUAL
        } else {
            Coverage::NONE
        };
        m.graph
            .get_or_insert_default()
            .same_metals
            .push(GraphSameMetal {
                name: same[0].clone(),
                members: same[2..].to_vec(),
                coverage: buffa::EnumValue::from(coverage),
                ..Default::default()
            });
    }
    let request = request(&m);
    let tech = Tech::new(request.rules.clone()).expect("the rules");
    let pins: Vec<(&str, i64)> = pinned.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let mut constraints = Constraints::new(tech.grid(), &pins, metric::Native);
    for (a, b, d, why) in &adds {
        constraints
            .add(a, b, i128::from(*d), why, &[], "")
            .expect("a difference");
    }
    Built {
        request,
        tech,
        constraints,
        footprints,
        shapes,
        shape_rows,
        shape_frames,
        rows_at,
        crossings,
    }
}

/// What `kept_off` gives of a case, as cases.py's `run_kept_off` writes it.
fn kept_off_lines(lines: &[Vec<String>]) -> Vec<String> {
    let mut b = built(lines);
    let found = kept_off(
        &b.request,
        &b.request.graph,
        &mut b.constraints,
        &b.footprints,
        &b.shapes,
        &b.shape_rows,
        &b.shape_frames,
        &b.rows_at,
        b.crossings.as_ref(),
        &b.tech,
    );
    let found = match found {
        Ok(found) => found,
        Err(error) => return error_lines(&error),
    };
    let mut out = Vec::new();
    for g in &found.gates {
        let a = &g.at;
        out.push(format!(
            "gate {} {} {} {} {} {} {} {} {}",
            repr(&g.statement),
            g.coverage,
            g.member,
            rect_text(&g.channel),
            repr(&a.owner),
            expr_text(&a.x0),
            expr_text(&a.y0),
            expr_text(&a.x1),
            expr_text(&a.y1)
        ));
    }
    out.extend(conflict_lines(found.ruled_out.as_ref()));
    for x in &found.crossed {
        let band = &x.band;
        out.push(format!(
            "crossed {} {} {} {} {} {} {}",
            x.owner,
            x.layer,
            repr(&band.statement),
            band.row,
            band.y0,
            band.y1,
            band.frame
        ));
    }
    out.extend(constraints_lines(&b.constraints));
    out
}

/// What `check_kept_off` gives of a case's gates and shapes.
fn check_lines(lines: &[Vec<String>]) -> Vec<String> {
    let mut gates = Vec::new();
    let mut drawn = Vec::new();
    let mut base = Vec::new();
    let rect = |w: &[String]| Rect::new(number(&w[0]), number(&w[1]), number(&w[2]), number(&w[3]));
    for words in lines {
        match words[0].as_str() {
            "gate" => {
                let r = rect(&words[4..8]);
                let at = |v: i64| Expr::new("$zero", i128::from(v));
                gates.push(Gate {
                    statement: words[1].clone(),
                    coverage: words[2].clone(),
                    member: words[3].clone(),
                    channel: r,
                    at: Footprint {
                        owner: format!("{}'s gate", words[3]),
                        layer: "diff".into(),
                        net: String::new(),
                        x0: at(r.x0),
                        y0: at(r.y0),
                        x1: at(r.x1),
                        y1: at(r.y1),
                        joins: BTreeSet::new(),
                        of: Vec::new(),
                    },
                });
            }
            "drawn" => drawn.push((
                words[1].clone(),
                Shape::new(&words[2], rect(&words[4..8]), net(&words[3])),
            )),
            "shape" => base.push(Shape::new(&words[1], rect(&words[3..7]), net(&words[2]))),
            _ => {}
        }
    }
    match check_kept_off(&gates, &drawn, &base) {
        Ok(()) => vec!["ok".into()],
        Err(error) => error_lines(&error),
    }
}

/// What `propagated` gives of a case's choices, or, where `stated`,
/// `stated_choices` of them with the Constraints that it leaves, as
/// cases.py's `run_propagated` writes it.
fn propagated_lines(lines: &[Vec<String>], stated: bool) -> Vec<String> {
    let mut grid = 5;
    let mut pinned: Vec<(String, i64)> = Vec::new();
    let mut adds = Vec::new();
    let mut framed = false;
    let mut pending: Vec<Pending> = Vec::new();
    let difference = |w: &[String]| Wide::new(&w[1], &w[2], wide(&w[3]), &w[4..].join(" "), &["o"]);
    for words in lines {
        match words[0].as_str() {
            "grid" => grid = number(&words[1]),
            "pin" => pinned.push((words[1].clone(), number(&words[2]))),
            "add" => adds.push((
                words[1].clone(),
                words[2].clone(),
                number(&words[3]),
                words[4..].join(" "),
            )),
            "framed" => framed = true,
            "choice" => pending.push((Vec::new(), words[1..].join(" "), "o".into())),
            "option" => pending
                .last_mut()
                .expect("a choice")
                .0
                .push(vec![difference(words)]),
            "option+" => pending
                .last_mut()
                .expect("a choice")
                .0
                .last_mut()
                .expect("an option")
                .push(difference(words)),
            _ => {}
        }
    }
    let pins: Vec<(&str, i64)> = pinned.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let mut c = Constraints::new(grid, &pins, metric::Native);
    for (a, b, d, why) in &adds {
        c.add(a, b, i128::from(*d), why, &[], "")
            .expect("a difference");
    }
    if stated {
        let request = request(&first("sky130A"));
        return match stated_choices(&mut c, &request, &pending, 100_000) {
            Ok(explained) => {
                let mut out = explained_lines(explained.as_ref());
                let unheld = explained.and_then(|e| e.held().1).unwrap_or_default();
                out.push(format!("unheld {unheld}"));
                out.extend(constraints_lines(&c));
                out
            }
            Err(error) => error_lines(&error),
        };
    }
    match propagated(&c, &pending, framed) {
        Ok((alive, explained)) => {
            let each: Vec<String> = alive
                .iter()
                .map(|a| {
                    let i: Vec<String> = a.iter().map(usize::to_string).collect();
                    format!("[{}]", i.join(", "))
                })
                .collect();
            let mut out = vec![format!("alive [{}]", each.join(", "))];
            out.extend(explained_lines(explained.as_ref()));
            out
        }
        Err(error) => error_lines(&error),
    }
}

#[test]
fn ints_convert_as_pythons_do() {
    // Python 3.12's `float(v)` of ints, by their bits: one rounding, to the
    // nearest, ties to the even, past 53 bits too.
    let big = |text: &str| text.parse::<BigInt>().expect("an int");
    for (v, bits) in [
        ("9007199254740993", 0x4340000000000000_u64),
        ("18014398509481987", 0x4350000000000001),
        ("18014398509481986", 0x4350000000000000),
        ("-18446744073709551617", 0xc3f0000000000000),
        (
            "170141183460469231731687303715884105727",
            0x47e0000000000000,
        ),
        (
            "147808829414345923316083210206383297601",
            0x47dbccbc7be2c629,
        ),
        ("10000000000000000000000", 0x4480f0cf064dd592),
        ("9007199254740992", 0x4340000000000000),
    ] {
        assert_eq!(to_float(&big(v)).to_bits(), bits, "float({v})");
    }
}

#[test]
fn each_case_is_the_pythons() {
    let expected = answers(EXPECTED);
    let found = cases(CASES);
    assert_eq!(
        found.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        expected.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>()
    );
    for ((name, lines), (_, answer)) in found.iter().zip(&expected) {
        let call = lines
            .iter()
            .find(|w| w[0] == "call")
            .map_or("kept_off", |w| w[1].as_str());
        let got = match call {
            "kept_off" => kept_off_lines(lines),
            "check" => check_lines(lines),
            "propagated" => propagated_lines(lines, false),
            "stated" => propagated_lines(lines, true),
            other => panic!("no such call: {other}"),
        };
        assert_eq!(got.join("\n"), answer.join("\n"), "{name}");
    }
}

// The Python's answers (scratch/step7a/probe.py's `keep_off_cases`).
const EXPECTED_GROUPS: &str = r#"groups [('no unrelated conductors over M1/M2', ('M1', 'M2')), ('no unrelated conductors over M2/M3', ('M2', 'M3'))]
own [('M1', ['b', 'd1', 'g', 's']), ('M2', ['b', 'd2', 'g', 's']), ('M3', ['b', 'd3', 'g3', 's'])]"#;

// The cases, as scratch/step7d/cases.txt writes them.
const CASES: &str = r#"# The keep-off's unit cases (cases.py). Two MOSFETs, M1 and M2, a finger
# each, channels 500 wide and 1000 tall, 500 apart, on sky130A.

== none pinned
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500
fp wide m3 a w.x -300 $zero -500 w.x 300 $zero 1500
fp trk m1 b $zero -500 q.y -100 $zero 2000 q.y 100
fp pad m1 c r.x -100 r.y -100 r.x 100 r.y 100
fp far m1 c s.x -100 s.y -100 s.x 100 s.y 100
add s.x $zero 5000 far left of everything
fp low li c u.x -100 u.y -100 u.x 100 u.y 100
add u.y $zero 400 low below the gates
fp poly poly g t.x -50 t.y -50 t.x 50 t.y 50

== none free rows
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 2000
fp col m2 a p.x -100 $row.r -2500 p.x 100 $row.r -500
fp pad m1 c r.x -100 r.y -100 r.x 100 r.y 100

== intent group
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
shape m1 x 0 400 500 405
shape m1 d1 1000 0 1500 10
shape m2 x 1000 0 1500 20
shape m1 d2 1000 500 1500 520
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500
fp own m2 d1 o.x -100 $zero -500 o.x 100 $zero 1500
fp trk m1 b $zero -500 q.y -100 $zero 2000 q.y 100
fp pad m1 c r.x -100 r.y -100 r.x 100 r.y 100

== intent group allowed
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
allow M2 M1
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500

== equal free rows
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
shape m1 x 0 0 200 1000
at $row.r 0
fp col m2 a p.x -100 $row.r -500 p.x 100 $row.r 1500
fp stub m2 a v.x -100 $row.r 300 v.x 100 $row.r 1500
fp trk m1 b $zero -500 q.y -100 $zero 2000 q.y 100
fp pad m1 c r.x -100 r.y -100 r.x 100 r.y 100

== equal crossings given
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500
fp trk m1 b $zero -500 q.y -100 $zero 2000 q.y 100
crossing col m2 e $row.r 0 1000 $zero

== equal bounded
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500
add $zero p.x 200 col right of 200
add p.x $zero -1300 col left of 1300

== equal unequal before
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
shape m2 x 0 0 500 1000
at $row.r 0
pin $row.r 0

== conflict narrow
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -300 $zero -500 p.x 300 $zero 1500
add $zero p.x 300 col right of 300
add p.x $zero -1200 col left of 1200

== propagation takes
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500
add $zero p.x 200 col right of 200
fp pad m2 c r.x -100 r.y -100 r.x 100 r.y 100
add r.x p.x 0 col right of the pad

== refused unnamed
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same $m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r

== refused one member
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1

== refused no group
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
same m none M1 M2

== refused frozen
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1 M2
frozen

== refused fingers
device M1 d1 g s
device M2 d2 g s
fingers M2 2 3
group eq M1 M2
same m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r

== contradiction before
device M1 d1 g s
device M2 d2 g s
group nc+eq M1 M2
same m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500
add a b 10 a below b
add b a 10 b below a

== no gates
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500

== check fill over a gate
call check
gate m none M1 0 0 500 1000
gate m none M2 1000 0 1500 1000
drawn fill m1 a 400 900 600 1100
drawn wire poly a 400 900 600 1100

== check apart
call check
gate m none M1 0 0 500 1000
drawn fill m1 a 500 900 600 1100

== check equal shares
call check
gate e equal M1 0 0 500 1000
gate e equal M2 1000 0 1500 1000
shape m1 x 0 0 500 100
drawn wire m1 a 1000 0 1500 100

== check unequal shares
call check
gate e equal M1 0 0 500 1000
gate e equal M2 1000 0 1500 1000
shape m1 x 0 0 500 100
drawn wire m1 a 1000 0 1500 50
drawn over m2 a 1000 0 1500 50
drawn over2 m2 a 0 0 500 200

== propagated sources
call propagated
add r p -50 r at most 50 nm past p
add s p -50 s at most 50 nm past p
add p q 0 p, q alike
add q p 0 p, q alike
choice r or s past q
option q r 100 r past q
option q s 100 s past q

== propagated cycle
call propagated
add x y 100 y past x
choice A
option a b 100 b past a
option y x 0 x past y
choice B
option b a 0 a past b
option y x 0 x past y, again

== propagated rounds
call propagated
add x y 100 y past x
choice A
option a b 100 b past a
option y x 0 x past y
choice C
option b a 0 a past b
option c d 10 d past c
choice D
option d c 0 c past d
option e f 5 f past e

== propagated stuck after taking
call propagated
add x y 100 y past x
choice A
option a b 100 b past a
option y x 0 x past y
choice E
option b a 0 a past b
option b a 10 a well past b

== propagated across rows
call propagated
add a.y b.y 100 b above a
choice first
option b.y a.y 0 a above b
choice second
option p.x q.x 0 q right of p
add q.x p.x 10 p right of q

== propagated across frames
call propagated
framed
add a.y b.y 100 b above a
choice first
option b.y a.y 0 a above b
choice second
option p.x q.x 0 q right of p
add q.x p.x 10 p right of q

== propagated contradiction
call propagated
add a b 100 a below b
add b a 50 b below a
choice first
option a b 200 b past a

== huge gate area
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
shape diff - -9223372036854775000 -9223372036854775000 9223372036854775000 9223372036854775000
shape poly g -9223372036854775000 -9223372036854775100 9223372036854775000 9223372036854775100
shape diff s -9223372036854775200 -9223372036854775000 -9223372036854775000 9223372036854775000
shape diff d1 9223372036854775000 -9223372036854775000 9223372036854775200 9223372036854775000
shape m1 x -9223372036854775000 0 9223372036854775000 9223372036854775000
shape m1 x -9223372036854775000 -9223372036854775000 9223372036854775000 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500

== huge gate area half covered
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
shape diff - -9223372036854774807 -9223372036854774807 9223372036854774807 9223372036854774807
shape poly g -9223372036854774807 -9223372036854774907 9223372036854774807 9223372036854774907
shape diff s -9223372036854775007 -9223372036854774807 -9223372036854774807 9223372036854774807
shape diff d1 9223372036854774807 -9223372036854774807 9223372036854775007 9223372036854774807
shape m1 x -9223372036854774807 0 9223372036854774807 9223372036854774807
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500

== huge equal area
device M1 d1 g s
device M2 d2 g s
fingers M2 0 1
group eq M1 M2
same e equal M1 M2
shape diff - -9223372036854774807 -9223372036854774807 9223372036854774807 9223372036854774807
shape poly g -9223372036854774807 -9223372036854774907 9223372036854774807 9223372036854774907
shape diff s -9223372036854775007 -9223372036854774807 -9223372036854774807 9223372036854774807
shape diff d1 9223372036854774807 -9223372036854774807 9223372036854775007 9223372036854774807
shape m1 x -9223372036854774807 0 9223372036854774807 9223372036854774807
shape m1 x -9223372036854774807 -9223372036854774807 9223372036854774807 0

== huge equal area half covered
device M1 d1 g s
device M2 d2 g s
fingers M2 0 1
group eq M1 M2
same e equal M1 M2
shape diff - -9223372036854774807 -9223372036854774807 9223372036854774807 9223372036854774807
shape poly g -9223372036854774807 -9223372036854774907 9223372036854774807 9223372036854774907
shape diff s -9223372036854775007 -9223372036854774807 -9223372036854774807 9223372036854774807
shape diff d1 9223372036854774807 -9223372036854774807 9223372036854775007 9223372036854774807
shape m1 x -9223372036854774807 0 9223372036854774807 9223372036854774807

== equal narrow place
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
fp col m2 a p.x -248 $row.r -500 p.x 248 $row.r 1500

== equal place a step wide
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
fp col m2 a p.x -247 $row.r -500 p.x 247 $row.r 1500

== intent group edge off the grid
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
finger 1 501 0 1001 s g d1 $row.r
finger 1000 500 0 1001 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500

== intent group edge off the grid, a whole share
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
finger 1 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500

== intent group edge off the grid, free rows
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
finger 1 501 0 1001 s g d1 $row.r
finger 1000 500 0 1001 s g d2 $row.r
at $row.r 0
fp col m2 a p.x -100 $row.r -500 p.x 100 $row.r 1500

== equal track on a row off the grid
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 1
pin $row.r 1
fp trk m1 b $zero -500 q.y -100 $zero 2000 q.y 100

== equal track on a row on the grid
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 5
pin $row.r 5
fp trk m1 b $zero -500 q.y -100 $zero 2000 q.y 100

== equal gates under a grid square
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 5 0 2 s g d1 $row.r
finger 1000 5 0 2 s g d2 $row.r
at $row.r 0
pin $row.r 0

== equal gates a grid square
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 5 0 5 s g d1 $row.r
finger 1000 5 0 5 s g d2 $row.r
at $row.r 0
pin $row.r 0

== equal band past 64 bits
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r -9223372036854775000
fp col m2 a p.x -100 $row.r 9223372036854774500 p.x 100 $row.r 9223372036854776500

== equal band within 64 bits
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r -9223372036854770000
fp col m2 a p.x -100 $row.r 9223372036854769500 p.x 100 $row.r 9223372036854771500

== check two gates of 2^63 nm2
call check
gate e equal M1 0 0 4294967296 2147483648
gate e equal M2 0 2147484648 4294967296 4294968296

== check two gates of 2^63 nm2, one half covered
call check
gate e equal M1 0 0 4294967296 2147483648
gate e equal M2 0 2147484648 4294967296 4294968296
shape m1 x 0 0 2147483648 2147483648

== check a gate's area under a conductor past 128 bits
call check
gate e equal M1 -9223372036854775806 -9223372036854775806 9223372036854775806 9223372036854775806
gate e equal M2 -1000 -1000 -500 -500
shape m1 x -9223372036854775806 -9223372036854775806 9223372036854775806 0
shape m1 x -9223372036854775806 0 9223372036854775806 9223372036854775806

== check a gate's area under a conductor within 128 bits
call check
gate e equal M1 -9223372036854775806 -9223372036854775806 9223372036854775806 9223372036854775806
gate e equal M2 -1000 -1000 -500 -500
shape m1 x -9223372036854775806 -9223372036854775806 9223372036854775806 0

== stated conflict past 64 bits
call stated
grid 1
pin p 0
pin q 0
add x a 4611686018427387904 a past x
add b y 4611686018427387904 y past b
choice A
option a b -9223372036854775808 b at most 2^63 below a
option p q 1 q past p
choice E
option y x 1 x past y
option y x 2 x well past y

== stated conflict within 64 bits
call stated
grid 1
pin p 0
pin q 0
add x a 4611686018427387904 a past x
add b y 4611686018427387904 y past b
choice A
option a b -9223372036854775807 b at most 2^63 - 1 below a
option p q 1 q past p
choice E
option y x 1 x past y
option y x 2 x well past y

== intent group depth past 64 bits
device M1 d1 g s
device M2 d2 g s
fingers M1 2 1
group nc M1 M2
shape diff - -9223372036854774807 -9223372036854774807 9223372036854774807 9223372036854774807
shape poly g -9223372036854774807 -9223372036854774907 9223372036854774807 9223372036854774907
shape diff s -9223372036854775007 -9223372036854774807 -9223372036854774807 9223372036854774807
shape diff d1 9223372036854774807 -9223372036854774807 9223372036854775007 9223372036854774807
finger 0 500 0 5 s g d1
finger 1000 500 0 5 s g d2
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500

== intent group budget past 64 bits
device M1 d1 g s
device M2 d2 g s
fingers M1 2 1
group nc M1 M2
shape diff - -68719476735 -68719476735 68719476735 68719476735
shape poly g -68719476735 -68719476835 68719476735 68719476835
shape diff s -68719476935 -68719476735 -68719476735 68719476735
shape diff d1 68719476735 -68719476735 68719476935 68719476735
finger 0 500 0 1000 s g d1
finger 1000 500 0 1000 s g d2
fp trk m1 x $zero -500 q.y -100 $zero 2000 q.y 100

== intent group column within a depth of the gap
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
shape m1 x 0 400 500 405
shape m2 x 1000 0 1500 20
at $row.r 0
pin $row.r 0
fp col m2 a p.x -251 $zero -500 p.x 251 $zero 1500

== intent group column a depth wider than the gap
device M1 d1 g s
device M2 d2 g s
group nc M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
shape m2 x 1000 0 1500 20
at $row.r 0
pin $row.r 0
fp col m2 a p.x -251 $zero -500 p.x 252 $zero 1500

== none pinned reversed
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1 M2
finger 1000 500 0 1000 s g d1 $row.r
finger 0 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500

== equal track in the gap
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp trk m1 x $zero 600 q.y -100 $zero 900 q.y 100

== framed conflict
rows
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp trk m1 x $zero -500 q.y -100 $zero 2000 q.y 100
add $zero q.y 0 trk above 0
add q.y $zero -1000 trk below 1000
fp col m2 a p.x -300 $zero -500 p.x 300 $zero 1500
add $zero p.x 300 col right of 300
add p.x $zero -1200 col left of 1200

== stacked conflict
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp trk m1 x $zero -500 q.y -100 $zero 2000 q.y 100
add $zero q.y 0 trk above 0
add q.y $zero -1000 trk below 1000
fp col m2 a p.x -300 $zero -500 p.x 300 $zero 1500
add $zero p.x 300 col right of 300
add p.x $zero -1200 col left of 1200

== an option at its bound
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same m none M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500
add $zero p.x -100 col right of -100

== intent group edges off the grid, one gate's share whole
device M1 d1 g s
device M2 d2 g s
fingers M1 2 1
group nc M1 M2
finger 1 500 0 1000 s g d1 $row.r
finger 2000 501 0 1001 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
pin $row.r 0
fp col m2 a p.x -100 $zero -500 p.x 100 $zero 1500

== equal reach off the grid
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
shape li x 2001 0 2002 1
at $row.r 0
fp col m2 a p.x -100 $row.r -500 p.x 100 $row.r 1500

== equal column clamped at the band's bottom
device M1 d1 g s
device M2 d2 g s
group eq M1 M2
same e equal M1 M2
finger 0 500 0 1000 s g d1 $row.r
finger 1000 500 0 1000 s g d2 $row.r
at $row.r 0
fp col m2 a p.x -100 v.y 0 p.x 100 $row.r 1500
add v.y $row.r 0 col's bottom at most the row
add $row.r v.y -600 col's bottom at least 600 below the row
"#;

// The Python's answers (scratch/step7d/cases.py).
const EXPECTED: &str = r#"== none pinned
gate 'm' none M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'm' none M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
pinned $row.r=0
edge s.x -> $zero 5000 'far left of everything' []
edge u.y -> $zero 400 'low below the gates' []
sum [$zero*1 p.x*-1 $choice.0.0*-21240] [-21220, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.1*-21240] [-21120, None] "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [$zero*1 p.x*-1 $choice.0.1*-21240] [-21420, None] "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.2*-21240] [-20920, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1 $choice.0.2*1] [1, None] 'm: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits' [col] unit '' source ''
sum [$zero*1 w.x*-1 $choice.1.0*-21240] [-21180, None] "wide (m3, a) left of M1's gate at x = 0 to 0.5 um" [wide] unit '' source ''
sum [w.x*1 $zero*-1 $choice.1.1*-21240] [-20880, None] "wide (m3, a) right of M2's gate at x = 1 to 1.5 um" [wide] unit '' source ''
sum [$choice.1.0*1 $choice.1.1*1] [1, None] 'm: wide (m3, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits, 1 of the gaps between them narrower than it' [wide] unit '' source ''
sum [$zero*1 q.y*-1 $choice.2.0*-21240] [-21220, None] "trk (m1, b) below M1 and M2's gates" [trk] unit '' source ''
sum [q.y*1 $zero*-1 $choice.2.1*-21240] [-21020, None] "trk (m1, b) above M1 and M2's gates" [trk] unit '' source ''
sum [$choice.2.0*1 $choice.2.1*1] [1, None] 'm: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um, below or above them' [trk] unit '' source ''
sum [$zero*1 r.x*-1 $choice.3.0*-21240] [-21220, None] "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.x*1 $zero*-1 $choice.3.1*-21240] [-21120, None] "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$zero*1 r.y*-1 $choice.3.2*-21240] [-21220, None] "pad (m1, c) below M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.y*1 $zero*-1 $choice.3.3*-21240] [-21020, None] "pad (m1, c) above M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$choice.3.0*1 $choice.3.1*1 $choice.3.2*1 $choice.3.3*1] [1, None] "m: pad (m1, c) off M1's gate at x = 0 to 0.5 um, on one of its sides" [pad] unit '' source ''
sum [$zero*1 r.x*-1 $choice.4.0*-21240] [-21420, None] "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.x*1 $zero*-1 $choice.4.1*-21240] [-20920, None] "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$zero*1 r.y*-1 $choice.4.2*-21240] [-21220, None] "pad (m1, c) below M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.y*1 $zero*-1 $choice.4.3*-21240] [-21020, None] "pad (m1, c) above M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$choice.4.0*1 $choice.4.1*1 $choice.4.2*1 $choice.4.3*1] [1, None] "m: pad (m1, c) off M2's gate at x = 1 to 1.5 um, on one of its sides" [pad] unit '' source ''
choice $choice.0.0: p.x -> $zero 20 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col]
choice $choice.0.1: $zero -> p.x 120 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col]; p.x -> $zero -180 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.0.2: $zero -> p.x 320 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.1.0: w.x -> $zero 60 "wide (m3, a) left of M1's gate at x = 0 to 0.5 um" [wide]
choice $choice.1.1: $zero -> w.x 360 "wide (m3, a) right of M2's gate at x = 1 to 1.5 um" [wide]
choice $choice.2.0: q.y -> $zero 20 "trk (m1, b) below M1 and M2's gates" [trk]
choice $choice.2.1: $zero -> q.y 220 "trk (m1, b) above M1 and M2's gates" [trk]
choice $choice.3.0: r.x -> $zero 20 "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.3.1: $zero -> r.x 120 "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.3.2: r.y -> $zero 20 "pad (m1, c) below M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.3.3: $zero -> r.y 220 "pad (m1, c) above M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.4.0: r.x -> $zero -180 "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.4.1: $zero -> r.x 320 "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.4.2: r.y -> $zero 20 "pad (m1, c) below M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.4.3: $zero -> r.y 220 "pad (m1, c) above M2's gate at x = 1 to 1.5 um" [pad]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.0.2, $choice.1.0, $choice.1.1, $choice.2.0, $choice.2.1, $choice.3.0, $choice.3.1, $choice.3.2, $choice.3.3, $choice.4.0, $choice.4.1, $choice.4.2, $choice.4.3, $zero, p.x, q.y, r.x, r.y, s.x, u.y, w.x
== none free rows
gate 'm' none M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r-2000 $zero+500 $row.r-1000
gate 'm' none M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r-2000 $zero+1500 $row.r-1000
conflict none
pinned 
sum [$zero*1 p.x*-1 $choice.0.0*-21240] [-21220, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.1*-21240] [-21120, None] "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [$zero*1 p.x*-1 $choice.0.1*-21240] [-21420, None] "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.2*-21240] [-20920, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1 $choice.0.2*1] [1, None] 'm: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits' [col] unit '' source ''
sum [$zero*1 r.x*-1 $choice.1.0*-21240] [-21220, None] "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.x*1 $zero*-1 $choice.1.1*-21240] [-21120, None] "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$row.r*1 r.y*-1 $choice.1.2*-21240] [-20820, None] "pad (m1, c) below M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.y*1 $row.r*-1 $choice.1.3*-21240] [-21420, None] "pad (m1, c) above M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$choice.1.0*1 $choice.1.1*1 $choice.1.2*1 $choice.1.3*1] [1, None] "m: pad (m1, c) off M1's gate at x = 0 to 0.5 um, on one of its sides" [pad] unit '' source ''
sum [$zero*1 r.x*-1 $choice.2.0*-21240] [-21420, None] "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.x*1 $zero*-1 $choice.2.1*-21240] [-20920, None] "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$row.r*1 r.y*-1 $choice.2.2*-21240] [-20820, None] "pad (m1, c) below M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.y*1 $row.r*-1 $choice.2.3*-21240] [-21420, None] "pad (m1, c) above M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$choice.2.0*1 $choice.2.1*1 $choice.2.2*1 $choice.2.3*1] [1, None] "m: pad (m1, c) off M2's gate at x = 1 to 1.5 um, on one of its sides" [pad] unit '' source ''
choice $choice.0.0: p.x -> $zero 20 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col]
choice $choice.0.1: $zero -> p.x 120 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col]; p.x -> $zero -180 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.0.2: $zero -> p.x 320 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.1.0: r.x -> $zero 20 "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.1.1: $zero -> r.x 120 "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.1.2: r.y -> $row.r 420 "pad (m1, c) below M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.1.3: $row.r -> r.y -180 "pad (m1, c) above M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.2.0: r.x -> $zero -180 "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.2.1: $zero -> r.x 320 "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.2.2: r.y -> $row.r 420 "pad (m1, c) below M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.2.3: $row.r -> r.y -180 "pad (m1, c) above M2's gate at x = 1 to 1.5 um" [pad]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.0.2, $choice.1.0, $choice.1.1, $choice.1.2, $choice.1.3, $choice.2.0, $choice.2.1, $choice.2.2, $choice.2.3, $row.r, $zero, p.x, r.x, r.y
== intent group
conflict none
pinned $row.r=0
edge $zero -> $crossing.0 0 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" []
edge $crossing.0 -> $zero 0 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" []
edge $zero -> $crossing.1 500 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" []
edge $crossing.1 -> $zero -500 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" []
edge $zero -> $crossing.2 1000 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" []
edge $crossing.2 -> $zero -1000 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" []
edge $zero -> $crossing.3 1500 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" []
edge $crossing.3 -> $zero -1500 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" []
edge $zero -> $crossing.4 1000 "own (m2, d1) left of M2's gate at x = 1 to 1.5 um" []
edge $crossing.4 -> $zero -1000 "own (m2, d1) left of M2's gate at x = 1 to 1.5 um" []
edge $zero -> $crossing.5 1500 "own (m2, d1) right of M2's gate at x = 1 to 1.5 um" []
edge $crossing.5 -> $zero -1500 "own (m2, d1) right of M2's gate at x = 1 to 1.5 um" []
edge $zero -> $crossing.6 0 "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" []
edge $crossing.6 -> $zero 0 "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" []
edge $zero -> $crossing.7 500 "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" []
edge $crossing.7 -> $zero -500 "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" []
edge $zero -> $crossing.8 0 "pad (m1, c) below M1's gate at x = 0 to 0.5 um" []
edge $crossing.8 -> $zero -5 "pad (m1, c) below M1's gate at x = 0 to 0.5 um" []
edge $zero -> $crossing.9 995 "pad (m1, c) above M1's gate at x = 0 to 0.5 um" []
edge $crossing.9 -> $zero -1000 "pad (m1, c) above M1's gate at x = 0 to 0.5 um" []
edge $zero -> $crossing.10 1000 "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" []
edge $crossing.10 -> $zero -1000 "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" []
edge $zero -> $crossing.11 1500 "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" []
edge $crossing.11 -> $zero -1500 "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" []
edge $zero -> $crossing.12 0 "pad (m1, c) below M2's gate at x = 1 to 1.5 um" []
edge $crossing.12 -> $zero 0 "pad (m1, c) below M2's gate at x = 1 to 1.5 um" []
edge $zero -> $crossing.13 1000 "pad (m1, c) above M2's gate at x = 1 to 1.5 um" []
edge $crossing.13 -> $zero -1000 "pad (m1, c) above M2's gate at x = 1 to 1.5 um" []
sum [$crossing.0*1 p.x*-1 $choice.0.0*-21240] [-21220, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $crossing.1*-1 $choice.0.1*-21240] [-21220, None] "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [$crossing.2*1 p.x*-1 $choice.0.1*-21240] [-21220, None] "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [p.x*1 $crossing.3*-1 $choice.0.2*-21240] [-21220, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1 $choice.0.2*1] [1, None] 'no unrelated conductors over M1/M2: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits' [col] unit '' source ''
sum [$crossing.4*1 o.x*-1 $choice.1.0*-21240] [-21220, None] "own (m2, d1) left of M2's gate at x = 1 to 1.5 um" [own] unit '' source ''
sum [o.x*1 $crossing.5*-1 $choice.1.1*-21240] [-21220, None] "own (m2, d1) right of M2's gate at x = 1 to 1.5 um" [own] unit '' source ''
sum [$choice.1.0*1 $choice.1.1*1] [1, None] 'no unrelated conductors over M1/M2: own (m2, d1), across the gates of M2 from y = 0 to 1 um, beside them or between two where it fits' [own] unit '' source ''
sum [$crossing.6*1 r.x*-1 $choice.2.0*-21240] [-21220, None] "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.x*1 $crossing.7*-1 $choice.2.1*-21240] [-21220, None] "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$crossing.8*1 r.y*-1 $choice.2.2*-21240] [-21220, None] "pad (m1, c) below M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.y*1 $crossing.9*-1 $choice.2.3*-21240] [-21220, None] "pad (m1, c) above M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$choice.2.0*1 $choice.2.1*1 $choice.2.2*1 $choice.2.3*1] [1, None] "no unrelated conductors over M1/M2: pad (m1, c) off M1's gate at x = 0 to 0.5 um, on one of its sides" [pad] unit '' source ''
sum [$crossing.10*1 r.x*-1 $choice.3.0*-21240] [-21220, None] "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.x*1 $crossing.11*-1 $choice.3.1*-21240] [-21220, None] "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$crossing.12*1 r.y*-1 $choice.3.2*-21240] [-21220, None] "pad (m1, c) below M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.y*1 $crossing.13*-1 $choice.3.3*-21240] [-21220, None] "pad (m1, c) above M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$choice.3.0*1 $choice.3.1*1 $choice.3.2*1 $choice.3.3*1] [1, None] "no unrelated conductors over M1/M2: pad (m1, c) off M2's gate at x = 1 to 1.5 um, on one of its sides" [pad] unit '' source ''
sum [$crossing.0*-2 $crossing.1*2 $crossing.6*-2 $crossing.7*2 $crossing.8*-1 $crossing.9*1] [599, None] "no unrelated conductors over M1's gates: the routing's crossings of their edges cover at most 1 % of their 0.5 um2 with what is drawn there before it (0.0025 um2)" [] unit 'in 0.0025 um2' source ''
sum [$crossing.2*-2 $crossing.3*2 $crossing.4*-2 $crossing.5*2 $crossing.10*-2 $crossing.11*2 $crossing.12*-1 $crossing.13*1] [800, None] "no unrelated conductors over M2's gates: the routing's crossings of their edges cover at most 1 % of their 0.5 um2 with what is drawn there before it (0.01 um2)" [] unit 'in 0.0025 um2' source ''
choice $choice.0.0: p.x -> $crossing.0 20 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col]
choice $choice.0.1: $crossing.1 -> p.x 20 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col]; p.x -> $crossing.2 20 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.0.2: $crossing.3 -> p.x 20 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.1.0: o.x -> $crossing.4 20 "own (m2, d1) left of M2's gate at x = 1 to 1.5 um" [own]
choice $choice.1.1: $crossing.5 -> o.x 20 "own (m2, d1) right of M2's gate at x = 1 to 1.5 um" [own]
choice $choice.2.0: r.x -> $crossing.6 20 "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.2.1: $crossing.7 -> r.x 20 "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.2.2: r.y -> $crossing.8 20 "pad (m1, c) below M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.2.3: $crossing.9 -> r.y 20 "pad (m1, c) above M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.3.0: r.x -> $crossing.10 20 "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.3.1: $crossing.11 -> r.x 20 "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.3.2: r.y -> $crossing.12 20 "pad (m1, c) below M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.3.3: $crossing.13 -> r.y 20 "pad (m1, c) above M2's gate at x = 1 to 1.5 um" [pad]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.0.2, $choice.1.0, $choice.1.1, $choice.2.0, $choice.2.1, $choice.2.2, $choice.2.3, $choice.3.0, $choice.3.1, $choice.3.2, $choice.3.3, $crossing.0, $crossing.1, $crossing.10, $crossing.11, $crossing.12, $crossing.13, $crossing.2, $crossing.3, $crossing.4, $crossing.5, $crossing.6, $crossing.7, $crossing.8, $crossing.9, $zero, o.x, p.x, r.x, r.y
== intent group allowed
conflict none
pinned $row.r=0
auxiliary 
variables $zero
== equal free rows
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
crossed col m2 'e' $row.r 0 1000 $zero
crossed stub m2 'e' $row.r 0 1000 $zero
crossed trk m1 'e' $row.r 0 1000 $zero
pinned 
sum [$zero*1 r.x*-1 $choice.0.0*-21240] [-21220, None] "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.x*1 $zero*-1 $choice.0.1*-21240] [-21120, None] "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$row.r*1 r.y*-1 $choice.0.2*-21240] [-21220, None] "pad (m1, c) below M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.y*1 $row.r*-1 $choice.0.3*-21240] [-21020, None] "pad (m1, c) above M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1 $choice.0.2*1 $choice.0.3*1] [1, None] "e: pad (m1, c) off M1's gate at x = 0 to 0.5 um, on one of its sides" [pad] unit '' source ''
sum [$zero*1 r.x*-1 $choice.1.0*-21240] [-21420, None] "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.x*1 $zero*-1 $choice.1.1*-21240] [-20920, None] "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$row.r*1 r.y*-1 $choice.1.2*-21240] [-21220, None] "pad (m1, c) below M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.y*1 $row.r*-1 $choice.1.3*-21240] [-21020, None] "pad (m1, c) above M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$choice.1.0*1 $choice.1.1*1 $choice.1.2*1 $choice.1.3*1] [1, None] "e: pad (m1, c) off M2's gate at x = 1 to 1.5 um, on one of its sides" [pad] unit '' source ''
sum [$past.0.0.0*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -106.2 um' [col] unit '' source ''
sum [$binary.0.0.0*21220 $past.0.0.0*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = -0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.1*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -0.1 um' [col] unit '' source ''
sum [$binary.0.0.1*40 $past.0.0.1*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.2*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.1 um' [col] unit '' source ''
sum [$binary.0.0.2*60 $past.0.0.2*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.3*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.4 um' [col] unit '' source ''
sum [$binary.0.0.3*40 $past.0.0.3*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.4*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.6 um' [col] unit '' source ''
sum [$binary.0.0.4*60 $past.0.0.4*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.9 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.5*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.9 um' [col] unit '' source ''
sum [$binary.0.0.5*40 $past.0.0.5*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.6*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.1 um' [col] unit '' source ''
sum [$binary.0.0.6*60 $past.0.0.6*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.7*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.4 um' [col] unit '' source ''
sum [$binary.0.0.7*40 $past.0.0.7*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.8*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.6 um' [col] unit '' source ''
sum [$binary.0.0.8*20920 $past.0.0.8*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 106.2 um, where it stands between the two' [col] unit '' source ''
sum [$binary.0.0.0*1 $binary.0.0.1*1 $binary.0.0.2*1 $binary.0.0.3*1 $binary.0.0.4*1 $binary.0.0.5*1 $binary.0.0.6*1 $binary.0.0.7*1 $binary.0.0.8*1] [1, 1] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: in one of the places between where its edges meet theirs' [col] unit '' source ''
sum [p.x*1 $past.0.0.0*-1 $past.0.0.1*-1 $past.0.0.2*-1 $past.0.0.3*-1 $past.0.0.4*-1 $past.0.0.5*-1 $past.0.0.6*-1 $past.0.0.7*-1 $past.0.0.8*-1 $binary.0.0.1*-21220 $binary.0.0.2*-21260 $binary.0.0.3*-21320 $binary.0.0.4*-21360 $binary.0.0.5*-21420 $binary.0.0.6*-21460 $binary.0.0.7*-21520 $binary.0.0.8*-21560] [-21240, -21240] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: where it stands, from x = -106.2 um' [col] unit '' source ''
sum [$past.0.1.0*1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -106.2 um' [stub] unit '' source ''
sum [$binary.0.1.0*21220 $past.0.1.0*-1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = -0.1 um, where it stands between the two' [stub] unit '' source ''
sum [$past.0.1.1*1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -0.1 um' [stub] unit '' source ''
sum [$binary.0.1.1*40 $past.0.1.1*-1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.1 um, where it stands between the two' [stub] unit '' source ''
sum [$past.0.1.2*1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.1 um' [stub] unit '' source ''
sum [$binary.0.1.2*60 $past.0.1.2*-1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.4 um, where it stands between the two' [stub] unit '' source ''
sum [$past.0.1.3*1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.4 um' [stub] unit '' source ''
sum [$binary.0.1.3*40 $past.0.1.3*-1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.6 um, where it stands between the two' [stub] unit '' source ''
sum [$past.0.1.4*1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.6 um' [stub] unit '' source ''
sum [$binary.0.1.4*60 $past.0.1.4*-1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.9 um, where it stands between the two' [stub] unit '' source ''
sum [$past.0.1.5*1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.9 um' [stub] unit '' source ''
sum [$binary.0.1.5*40 $past.0.1.5*-1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.1 um, where it stands between the two' [stub] unit '' source ''
sum [$past.0.1.6*1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.1 um' [stub] unit '' source ''
sum [$binary.0.1.6*60 $past.0.1.6*-1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.4 um, where it stands between the two' [stub] unit '' source ''
sum [$past.0.1.7*1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.4 um' [stub] unit '' source ''
sum [$binary.0.1.7*40 $past.0.1.7*-1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.6 um, where it stands between the two' [stub] unit '' source ''
sum [$past.0.1.8*1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.6 um' [stub] unit '' source ''
sum [$binary.0.1.8*20920 $past.0.1.8*-1] [0, None] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 106.2 um, where it stands between the two' [stub] unit '' source ''
sum [$binary.0.1.0*1 $binary.0.1.1*1 $binary.0.1.2*1 $binary.0.1.3*1 $binary.0.1.4*1 $binary.0.1.5*1 $binary.0.1.6*1 $binary.0.1.7*1 $binary.0.1.8*1] [1, 1] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: in one of the places between where its edges meet theirs' [stub] unit '' source ''
sum [v.x*1 $past.0.1.0*-1 $past.0.1.1*-1 $past.0.1.2*-1 $past.0.1.3*-1 $past.0.1.4*-1 $past.0.1.5*-1 $past.0.1.6*-1 $past.0.1.7*-1 $past.0.1.8*-1 $binary.0.1.1*-21220 $binary.0.1.2*-21260 $binary.0.1.3*-21320 $binary.0.1.4*-21360 $binary.0.1.5*-21420 $binary.0.1.6*-21460 $binary.0.1.7*-21520 $binary.0.1.8*-21560] [-21240, -21240] 'e: stub (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: where it stands, from x = -106.2 um' [stub] unit '' source ''
sum [$past.0.2.0*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r - 106.2 um' [trk] unit '' source ''
sum [$binary.0.2.0*21220 $past.0.2.0*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r - 0.1 um, where it stands between the two' [trk] unit '' source ''
sum [$past.0.2.1*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r - 0.1 um' [trk] unit '' source ''
sum [$binary.0.2.1*40 $past.0.2.1*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r + 0.1 um, where it stands between the two' [trk] unit '' source ''
sum [$past.0.2.2*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r + 0.1 um' [trk] unit '' source ''
sum [$binary.0.2.2*160 $past.0.2.2*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r + 0.9 um, where it stands between the two' [trk] unit '' source ''
sum [$past.0.2.3*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r + 0.9 um' [trk] unit '' source ''
sum [$binary.0.2.3*40 $past.0.2.3*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r + 1.1 um, where it stands between the two' [trk] unit '' source ''
sum [$past.0.2.4*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r + 1.1 um' [trk] unit '' source ''
sum [$binary.0.2.4*21020 $past.0.2.4*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r + 106.2 um, where it stands between the two' [trk] unit '' source ''
sum [$binary.0.2.0*1 $binary.0.2.1*1 $binary.0.2.2*1 $binary.0.2.3*1 $binary.0.2.4*1] [1, 1] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: in one of the places between where its edges meet theirs' [trk] unit '' source ''
sum [q.y*1 $row.r*-1 $past.0.2.0*-1 $past.0.2.1*-1 $past.0.2.2*-1 $past.0.2.3*-1 $past.0.2.4*-1 $binary.0.2.1*-21220 $binary.0.2.2*-21260 $binary.0.2.3*-21420 $binary.0.2.4*-21460] [-21240, -21240] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: where it stands, from $row.r - 106.2 um' [trk] unit '' source ''
sum [] [1, None] "e: m1 over M1's and M2's gates, their shares of their gate area within 1 % of each other, wherever the routing stands: M1's 40 %, M2's 0 %" [] unit '' source ''
sum [$past.0.0.1*10 $binary.0.0.2*400 $past.0.0.3*-10 $binary.0.0.3*400 $past.0.1.1*7 $binary.0.1.2*280 $past.0.1.3*-7 $binary.0.1.3*280 $past.0.0.5*-10 $binary.0.0.6*-400 $past.0.0.7*10 $binary.0.0.7*-400 $past.0.1.5*-7 $binary.0.1.6*-280 $past.0.1.7*7 $binary.0.1.7*-280] [-10, 10] "e: m2 over M1's and M2's gates, their shares of their gate area within 1 % of each other, as 1 times M1's area under it less 1 times M2's" [] unit 'in 0.0005 um2, each $past a 5 nm step' source ''
choice $choice.0.0: r.x -> $zero 20 "pad (m1, c) left of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.0.1: $zero -> r.x 120 "pad (m1, c) right of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.0.2: r.y -> $row.r 20 "pad (m1, c) below M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.0.3: $row.r -> r.y 220 "pad (m1, c) above M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.1.0: r.x -> $zero -180 "pad (m1, c) left of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.1.1: $zero -> r.x 320 "pad (m1, c) right of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.1.2: r.y -> $row.r 20 "pad (m1, c) below M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.1.3: $row.r -> r.y 220 "pad (m1, c) above M2's gate at x = 1 to 1.5 um" [pad]
determined p.x : $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8
determined v.x : $past.0.1.0, $past.0.1.1, $past.0.1.2, $past.0.1.3, $past.0.1.4, $past.0.1.5, $past.0.1.6, $past.0.1.7, $past.0.1.8, $binary.0.1.0, $binary.0.1.1, $binary.0.1.2, $binary.0.1.3, $binary.0.1.4, $binary.0.1.5, $binary.0.1.6, $binary.0.1.7, $binary.0.1.8
determined q.y, $row.r : $past.0.2.0, $past.0.2.1, $past.0.2.2, $past.0.2.3, $past.0.2.4, $binary.0.2.0, $binary.0.2.1, $binary.0.2.2, $binary.0.2.3, $binary.0.2.4
auxiliary $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $binary.0.1.0, $binary.0.1.1, $binary.0.1.2, $binary.0.1.3, $binary.0.1.4, $binary.0.1.5, $binary.0.1.6, $binary.0.1.7, $binary.0.1.8, $binary.0.2.0, $binary.0.2.1, $binary.0.2.2, $binary.0.2.3, $binary.0.2.4, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $past.0.1.0, $past.0.1.1, $past.0.1.2, $past.0.1.3, $past.0.1.4, $past.0.1.5, $past.0.1.6, $past.0.1.7, $past.0.1.8, $past.0.2.0, $past.0.2.1, $past.0.2.2, $past.0.2.3, $past.0.2.4
variables $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $binary.0.1.0, $binary.0.1.1, $binary.0.1.2, $binary.0.1.3, $binary.0.1.4, $binary.0.1.5, $binary.0.1.6, $binary.0.1.7, $binary.0.1.8, $binary.0.2.0, $binary.0.2.1, $binary.0.2.2, $binary.0.2.3, $binary.0.2.4, $choice.0.0, $choice.0.1, $choice.0.2, $choice.0.3, $choice.1.0, $choice.1.1, $choice.1.2, $choice.1.3, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $past.0.1.0, $past.0.1.1, $past.0.1.2, $past.0.1.3, $past.0.1.4, $past.0.1.5, $past.0.1.6, $past.0.1.7, $past.0.1.8, $past.0.2.0, $past.0.2.1, $past.0.2.2, $past.0.2.3, $past.0.2.4, $row.r, $zero, p.x, q.y, r.x, r.y, v.x
== equal crossings given
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
crossed col m2 'e' $row.r 0 1000 $zero
pinned $row.r=0
sum [$zero*1 q.y*-1 $choice.0.0*-21240] [-21220, None] "trk (m1, b) below M1 and M2's gates" [trk] unit '' source ''
sum [q.y*1 $zero*-1 $choice.0.1*-21240] [-21020, None] "trk (m1, b) above M1 and M2's gates" [trk] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1] [1, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um, below or above them' [trk] unit '' source ''
sum [$past.0.0.0*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -106.2 um' [col] unit '' source ''
sum [$binary.0.0.0*21220 $past.0.0.0*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = -0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.1*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -0.1 um' [col] unit '' source ''
sum [$binary.0.0.1*40 $past.0.0.1*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.2*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.1 um' [col] unit '' source ''
sum [$binary.0.0.2*60 $past.0.0.2*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.3*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.4 um' [col] unit '' source ''
sum [$binary.0.0.3*40 $past.0.0.3*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.4*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.6 um' [col] unit '' source ''
sum [$binary.0.0.4*60 $past.0.0.4*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.9 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.5*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.9 um' [col] unit '' source ''
sum [$binary.0.0.5*40 $past.0.0.5*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.6*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.1 um' [col] unit '' source ''
sum [$binary.0.0.6*60 $past.0.0.6*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.7*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.4 um' [col] unit '' source ''
sum [$binary.0.0.7*40 $past.0.0.7*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.8*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.6 um' [col] unit '' source ''
sum [$binary.0.0.8*20920 $past.0.0.8*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 106.2 um, where it stands between the two' [col] unit '' source ''
sum [$binary.0.0.0*1 $binary.0.0.1*1 $binary.0.0.2*1 $binary.0.0.3*1 $binary.0.0.4*1 $binary.0.0.5*1 $binary.0.0.6*1 $binary.0.0.7*1 $binary.0.0.8*1] [1, 1] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: in one of the places between where its edges meet theirs' [col] unit '' source ''
sum [p.x*1 $past.0.0.0*-1 $past.0.0.1*-1 $past.0.0.2*-1 $past.0.0.3*-1 $past.0.0.4*-1 $past.0.0.5*-1 $past.0.0.6*-1 $past.0.0.7*-1 $past.0.0.8*-1 $binary.0.0.1*-21220 $binary.0.0.2*-21260 $binary.0.0.3*-21320 $binary.0.0.4*-21360 $binary.0.0.5*-21420 $binary.0.0.6*-21460 $binary.0.0.7*-21520 $binary.0.0.8*-21560] [-21240, -21240] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: where it stands, from x = -106.2 um' [col] unit '' source ''
sum [$past.0.0.1*1 $binary.0.0.2*40 $past.0.0.3*-1 $binary.0.0.3*40 $past.0.0.5*-1 $binary.0.0.6*-40 $past.0.0.7*1 $binary.0.0.7*-40] [-1, 1] "e: m2 over M1's and M2's gates, their shares of their gate area within 1 % of each other, as 1 times M1's area under it less 1 times M2's" [] unit 'in 0.005 um2, each $past a 5 nm step' source ''
choice $choice.0.0: q.y -> $zero 20 "trk (m1, b) below M1 and M2's gates" [trk]
choice $choice.0.1: $zero -> q.y 220 "trk (m1, b) above M1 and M2's gates" [trk]
determined p.x : $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8
auxiliary $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8
variables $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $choice.0.0, $choice.0.1, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $zero, p.x, q.y
== equal bounded
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
crossed col m2 'e' $row.r 0 1000 $zero
pinned $row.r=0
edge $zero -> p.x 200 'col right of 200' []
edge p.x -> $zero -1300 'col left of 1300' []
sum [$past.0.0.0*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.2 um' [col] unit '' source ''
sum [$binary.0.0.0*40 $past.0.0.0*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.1*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.4 um' [col] unit '' source ''
sum [$binary.0.0.1*40 $past.0.0.1*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.2*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.6 um' [col] unit '' source ''
sum [$binary.0.0.2*60 $past.0.0.2*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.9 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.3*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.9 um' [col] unit '' source ''
sum [$binary.0.0.3*40 $past.0.0.3*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.4*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.1 um' [col] unit '' source ''
sum [$binary.0.0.4*40 $past.0.0.4*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.3 um, where it stands between the two' [col] unit '' source ''
sum [$binary.0.0.0*1 $binary.0.0.1*1 $binary.0.0.2*1 $binary.0.0.3*1 $binary.0.0.4*1] [1, 1] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: in one of the places between where its edges meet theirs' [col] unit '' source ''
sum [p.x*1 $past.0.0.0*-1 $past.0.0.1*-1 $past.0.0.2*-1 $past.0.0.3*-1 $past.0.0.4*-1 $binary.0.0.1*-40 $binary.0.0.2*-80 $binary.0.0.3*-140 $binary.0.0.4*-180] [40, 40] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: where it stands, from x = 0.2 um' [col] unit '' source ''
sum [$past.0.0.1*-1 $binary.0.0.2*-40 $binary.0.0.3*-40 $binary.0.0.4*-80 $past.0.0.3*-1] [-41, -39] "e: m2 over M1's and M2's gates, their shares of their gate area within 1 % of each other, as 1 times M1's area under it less 1 times M2's" [] unit 'in 0.005 um2, each $past a 5 nm step' source ''
determined p.x : $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4
auxiliary $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4
variables $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $zero, p.x
== equal unequal before
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
pinned $row.r=0
sum [] [1, None] "e: m2 over M1's and M2's gates, their shares of their gate area within 1 % of each other, wherever the routing stands: M1's 100 %, M2's 0 %" [] unit '' source ''
auxiliary 
variables $zero
== conflict narrow
gate 'm' none M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'm' none M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict grid 5 of 2 chooses True
row [p.x*-1 $choice.0.0*-1] [59, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
row [p.x*1] [60, None] 'col right of 300' [] unit '' source ''
row [p.x*1 $choice.0.1*-1] [359, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
row [p.x*-1] [-240, None] 'col left of 1200' [] unit '' source ''
row [$choice.0.0*1 $choice.0.1*1] [1, None] 'm: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits, 1 of the gaps between them narrower than it' [col] unit '' source ''
pinned $row.r=0
edge $zero -> p.x 300 'col right of 300' []
edge p.x -> $zero -1200 'col left of 1200' []
sum [$zero*1 p.x*-1 $choice.0.0*-21240] [-21180, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.1*-21240] [-20880, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1] [1, None] 'm: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits, 1 of the gaps between them narrower than it' [col] unit '' source ''
choice $choice.0.0: p.x -> $zero 60 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col]
choice $choice.0.1: $zero -> p.x 360 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
auxiliary 
variables $choice.0.0, $choice.0.1, $zero, p.x
== propagation takes
gate 'm' none M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'm' none M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
pinned $row.r=0
edge $zero -> p.x 200 'col right of 200' []
edge r.x -> p.x 0 'col right of the pad' []
sum [p.x*1 $zero*-1 $choice.0.0*-21240] [-21120, None] "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [$zero*1 p.x*-1 $choice.0.0*-21240] [-21420, None] "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.1*-21240] [-20920, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1] [1, None] 'm: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits (1 of its 3 places ruled out by the others as the rows stand)' [col] unit '' source ''
sum [$zero*1 r.x*-1 $choice.1.0*-21240] [-21220, None] "pad (m2, c) left of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.x*1 $zero*-1 $choice.1.1*-21240] [-21120, None] "pad (m2, c) right of M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$zero*1 r.y*-1 $choice.1.2*-21240] [-21220, None] "pad (m2, c) below M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [r.y*1 $zero*-1 $choice.1.3*-21240] [-21020, None] "pad (m2, c) above M1's gate at x = 0 to 0.5 um" [pad] unit '' source ''
sum [$choice.1.0*1 $choice.1.1*1 $choice.1.2*1 $choice.1.3*1] [1, None] "m: pad (m2, c) off M1's gate at x = 0 to 0.5 um, on one of its sides" [pad] unit '' source ''
sum [$zero*1 r.x*-1 $choice.2.0*-21240] [-21420, None] "pad (m2, c) left of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.x*1 $zero*-1 $choice.2.1*-21240] [-20920, None] "pad (m2, c) right of M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$zero*1 r.y*-1 $choice.2.2*-21240] [-21220, None] "pad (m2, c) below M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [r.y*1 $zero*-1 $choice.2.3*-21240] [-21020, None] "pad (m2, c) above M2's gate at x = 1 to 1.5 um" [pad] unit '' source ''
sum [$choice.2.0*1 $choice.2.1*1 $choice.2.2*1 $choice.2.3*1] [1, None] "m: pad (m2, c) off M2's gate at x = 1 to 1.5 um, on one of its sides" [pad] unit '' source ''
choice $choice.0.0: $zero -> p.x 120 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col]; p.x -> $zero -180 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.0.1: $zero -> p.x 320 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.1.0: r.x -> $zero 20 "pad (m2, c) left of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.1.1: $zero -> r.x 120 "pad (m2, c) right of M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.1.2: r.y -> $zero 20 "pad (m2, c) below M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.1.3: $zero -> r.y 220 "pad (m2, c) above M1's gate at x = 0 to 0.5 um" [pad]
choice $choice.2.0: r.x -> $zero -180 "pad (m2, c) left of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.2.1: $zero -> r.x 320 "pad (m2, c) right of M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.2.2: r.y -> $zero 20 "pad (m2, c) below M2's gate at x = 1 to 1.5 um" [pad]
choice $choice.2.3: $zero -> r.y 220 "pad (m2, c) above M2's gate at x = 1 to 1.5 um" [pad]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.1.0, $choice.1.1, $choice.1.2, $choice.1.3, $choice.2.0, $choice.2.1, $choice.2.2, $choice.2.3, $zero, p.x, r.x, r.y
== refused unnamed
refused same_metal '$m': statements of the same metal need unique, nonempty names without a $ prefix
== refused one member
refused same_metal m: same_metal("M1", coverage="none"): name the members of a matched group, at least two devices
== refused no group
refused same_metal m: same_metal("M1", "M2", coverage="none"): the group M1/M2 doesn't ask for the same metal (EqualMetalCoverage, which the moderate and precise presets include), the intent that it serves
== refused frozen
refused same_metal m: same_metal("M1", "M2", coverage="none"): pair is finished
== refused fingers
refused same_metal m: M2 has 1 of its 6 fingers drawn before the routing, whose gates it would keep its metal off
== contradiction before
gate 'm' none M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'm' none M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
pinned 
edge a -> b 10 'a below b' []
edge b -> a 10 'b below a' []
auxiliary 
variables $zero, a, b
== no gates
conflict none
pinned 
auxiliary 
variables $zero
== check fill over a gate
refused m: fill (m1, a) at (0.4, 0.9)-(0.6, 1.1) um stands over M1's gate at (0, 0)-(0.5, 1) um, though the solve kept the routing off it: the lowering draws it after the solve, at the chosen coordinates
== check apart
ok
== check equal shares
ok
== check unequal shares
refused e: m1 over 10 % of M1's, 5 % of M2's gate area, 5 % apart, past 1 %; m2 over 20 % of M1's, 5 % of M2's gate area, 15 % apart, past 1 %, as drawn, though the solve placed the routing that crosses the gates for shares within it: shapes on one conductor overlap over a gate, whose area the solve counts once for each, or the lowering draws a fill over one after the solve
== propagated sources
alive [[]]
conflict grid 5 of 4 chooses True
row [r*1 q*-1 $choice.0.0*-1] [19, None] 'r past q' [o] unit '' source ''
row [p*1 r*-1] [-10, None] 'r at most 50 nm past p' [] unit '' source ''
row [q*1 p*-1] [0, None] 'p, q alike' [] unit '' source ''
row [s*1 q*-1 $choice.0.1*-1] [19, None] 's past q' [o] unit '' source ''
row [p*1 s*-1] [-10, None] 's at most 50 nm past p' [] unit '' source ''
row [$choice.0.0*1 $choice.0.1*1] [1, None] 'r or s past q' [o] unit '' source ''
== propagated cycle
alive [[0], [0]]
conflict grid 5 of 1 chooses True
row [a*1 b*-1 $choice.1.0*-1] [-1, None] 'a past b' [o] unit '' source ''
row [x*1 y*-1 $choice.1.1*-1] [-1, None] 'x past y, again' [o] unit '' source ''
row [y*1 x*-1] [20, None] 'y past x' [] unit '' source ''
row [$choice.1.0*1 $choice.1.1*1] [1, None] 'B' [o] unit '' source ''
row [b*1 a*-1 $choice.0.0*-1] [19, None] 'b past a' [o] unit '' source ''
row [x*1 y*-1 $choice.0.1*-1] [-1, None] 'x past y' [o] unit '' source ''
row [$choice.0.0*1 $choice.0.1*1] [1, None] 'A' [o] unit '' source ''
== propagated rounds
alive [[0], [1], [1]]
conflict none
== propagated stuck after taking
alive [[0], []]
conflict grid 5 of 1 chooses True
row [a*1 b*-1 $choice.1.0*-1] [-1, None] 'a past b' [o] unit '' source ''
row [a*1 b*-1 $choice.1.1*-1] [1, None] 'a well past b' [o] unit '' source ''
row [$choice.1.0*1 $choice.1.1*1] [1, None] 'E' [o] unit '' source ''
row [b*1 a*-1 $choice.0.0*-1] [19, None] 'b past a' [o] unit '' source ''
row [x*1 y*-1 $choice.0.1*-1] [-1, None] 'x past y' [o] unit '' source ''
row [y*1 x*-1] [20, None] 'y past x' [] unit '' source ''
row [$choice.0.0*1 $choice.0.1*1] [1, None] 'A' [o] unit '' source ''
== propagated across rows
alive [[], []]
conflict grid 5 of 2 chooses True
row [q.x*1 p.x*-1 $choice.1.0*-1] [-1, None] 'q right of p' [o] unit '' source ''
row [p.x*1 q.x*-1] [2, None] 'p right of q' [] unit '' source ''
row [$choice.1.0*1] [1, None] 'second' [o] unit '' source ''
== propagated across frames
alive [[], []]
conflict grid 5 of 2 chooses True
row [a.y*1 b.y*-1 $choice.0.0*-1] [-1, None] 'a above b' [o] unit '' source ''
row [b.y*1 a.y*-1] [20, None] 'b above a' [] unit '' source ''
row [$choice.0.0*1] [1, None] 'first' [o] unit '' source ''
== propagated contradiction
constraint error None ''
conflict grid 5 of 2 chooses False
row [a*1 b*-1] [10, None] 'b below a' [] unit '' source ''
row [b*1 a*-1] [20, None] 'a below b' [] unit '' source ''
== huge gate area
refused no unrelated conductors over M1/M2: M1's gate at (-9.22337e+15, -9.22337e+15)-(9.22337e+15, 9.22337e+15) um: its area under other nets' conductors, past the 128 bits in which the rules measure an area
== huge gate area half covered
constraint error None ''
conflict grid 5 of 8 chooses False
row [$crossing.3*1] [1844674407370954962, None] "col (m2, a) above M1's gate at x = -9.22337e+15 to 9.22337e+15 um" [] unit '' source ''
row [$crossing.3*-1] [-1844674407370954961, None] "col (m2, a) above M1's gate at x = -9.22337e+15 to 9.22337e+15 um" [] unit '' source ''
== huge equal area
refused e: M1's gate at (-9.22337e+15, -9.22337e+15)-(9.22337e+15, 9.22337e+15) um: its area under m1, past the 128 bits in which the rules measure an area
== huge equal area half covered
gate 'e' equal M1 (-9223372036854774807, -9223372036854774807, 9223372036854774807, 9223372036854774807) "M1's gate" $zero-9223372036854774807 $zero-9223372036854774807 $zero+9223372036854774807 $zero+9223372036854774807
conflict none
pinned 
auxiliary 
variables $zero
== equal narrow place
refused e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: 4 nm from x = 0.248 um to x = 0.252 um, where its edges meet a gate's, less than the 5 nm grid on which the solve places it
== equal place a step wide
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
crossed col m2 'e' $row.r 0 1000 $zero
pinned 
sum [$past.0.0.0*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -106.2 um' [col] unit '' source ''
sum [$binary.0.0.0*21190 $past.0.0.0*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = -0.247 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.1*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -0.247 um' [col] unit '' source ''
sum [$binary.0.0.1*98 $past.0.0.1*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.247 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.2*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.247 um' [col] unit '' source ''
sum [$binary.0.0.2*1 $past.0.0.2*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.253 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.3*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.253 um' [col] unit '' source ''
sum [$binary.0.0.3*98 $past.0.0.3*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.747 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.4*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.747 um' [col] unit '' source ''
sum [$binary.0.0.4*1 $past.0.0.4*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.753 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.5*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.753 um' [col] unit '' source ''
sum [$binary.0.0.5*98 $past.0.0.5*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.247 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.6*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.247 um' [col] unit '' source ''
sum [$binary.0.0.6*1 $past.0.0.6*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.253 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.7*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.253 um' [col] unit '' source ''
sum [$binary.0.0.7*98 $past.0.0.7*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.747 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.8*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.747 um' [col] unit '' source ''
sum [$binary.0.0.8*20890 $past.0.0.8*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 106.2 um, where it stands between the two' [col] unit '' source ''
sum [$binary.0.0.0*1 $binary.0.0.1*1 $binary.0.0.2*1 $binary.0.0.3*1 $binary.0.0.4*1 $binary.0.0.5*1 $binary.0.0.6*1 $binary.0.0.7*1 $binary.0.0.8*1] [1, 1] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: in one of the places between where its edges meet theirs' [col] unit '' source ''
sum [p.x*1 $past.0.0.0*-1 $past.0.0.1*-1 $past.0.0.2*-1 $past.0.0.3*-1 $past.0.0.4*-1 $past.0.0.5*-1 $past.0.0.6*-1 $past.0.0.7*-1 $past.0.0.8*-1 $binary.0.0.1*-21191 $binary.0.0.2*-21290 $binary.0.0.3*-21291 $binary.0.0.4*-21390 $binary.0.0.5*-21391 $binary.0.0.6*-21490 $binary.0.0.7*-21491 $binary.0.0.8*-21590] [-21240, -21240] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: where it stands, from x = -106.2 um' [col] unit '' source ''
sum [$past.0.0.1*201 $binary.0.0.2*19760 $past.0.0.3*-202 $binary.0.0.3*19760 $past.0.0.5*-201 $binary.0.0.6*-19760 $past.0.0.7*202 $binary.0.0.7*-19760] [-200, 200] "e: m2 over M1's and M2's gates, their shares of their gate area within 1 % of each other, as 1 times M1's area under it less 1 times M2's" [] unit 'in 2.5e-05 um2, each $past a 5 nm step' source ''
determined p.x : $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8
auxiliary $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8
variables $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $zero, p.x
== intent group edge off the grid
refused no unrelated conductors over M1's gates: the routing crosses their edges at x = 0.001 um, x = 0.502 um, off the 5 nm grid on which the solve holds their share of MP.10's 1 %
== intent group edge off the grid, a whole share
conflict none
pinned $row.r=0
edge $zero -> $crossing.0 5 "col (m2, a) left of M1's gate at x = 0.001 to 0.501 um" []
edge $crossing.0 -> $zero -5 "col (m2, a) left of M1's gate at x = 0.001 to 0.501 um" []
edge $zero -> $crossing.1 500 "col (m2, a) right of M1's gate at x = 0.001 to 0.501 um" []
edge $crossing.1 -> $zero -500 "col (m2, a) right of M1's gate at x = 0.001 to 0.501 um" []
edge $zero -> $crossing.2 1000 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" []
edge $crossing.2 -> $zero -1005 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" []
edge $zero -> $crossing.3 1495 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" []
edge $crossing.3 -> $zero -1500 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" []
sum [$crossing.0*1 p.x*-1 $choice.0.0*-21240] [-21220, None] "col (m2, a) left of M1's gate at x = 0.001 to 0.501 um" [col] unit '' source ''
sum [p.x*1 $crossing.1*-1 $choice.0.1*-21240] [-21220, None] "col (m2, a) right of M1's gate at x = 0.001 to 0.501 um" [col] unit '' source ''
sum [$crossing.2*1 p.x*-1 $choice.0.1*-21240] [-21220, None] "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [p.x*1 $crossing.3*-1 $choice.0.2*-21240] [-21220, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1 $choice.0.2*1] [1, None] 'no unrelated conductors over M1/M2: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits' [col] unit '' source ''
sum [$crossing.0*-1 $crossing.1*1] [99, None] "no unrelated conductors over M1's gates: the routing's crossings of their edges cover at most 1 % of their 0.5 um2 with what is drawn there before it (0 um2)" [] unit 'in 0.005 um2' source ''
sum [$crossing.2*-1 $crossing.3*1] [99, None] "no unrelated conductors over M2's gates: the routing's crossings of their edges cover at most 1 % of their 0.5 um2 with what is drawn there before it (0 um2)" [] unit 'in 0.005 um2' source ''
choice $choice.0.0: p.x -> $crossing.0 20 "col (m2, a) left of M1's gate at x = 0.001 to 0.501 um" [col]
choice $choice.0.1: $crossing.1 -> p.x 20 "col (m2, a) right of M1's gate at x = 0.001 to 0.501 um" [col]; p.x -> $crossing.2 20 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.0.2: $crossing.3 -> p.x 20 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.0.2, $crossing.0, $crossing.1, $crossing.2, $crossing.3, $zero, p.x
== intent group edge off the grid, free rows
refused no unrelated conductors over M1's gates: the routing crosses their edges at x = 0.001 um, x = 0.502 um, off the 5 nm grid on which the solve holds their share of MP.10's 1 %
== equal track on a row off the grid
refused e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: $row.r pinned at 0.001 um, off the 5 nm grid on which the solve places it
== equal track on a row on the grid
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r-5 $zero+500 $row.r+995
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r-5 $zero+1500 $row.r+995
conflict none
crossed trk m1 'e' $row.r -5 995 $zero
pinned $row.r=5
sum [$past.0.0.0*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r - 106.2 um' [trk] unit '' source ''
sum [$binary.0.0.0*21219 $past.0.0.0*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r - 0.105 um, where it stands between the two' [trk] unit '' source ''
sum [$past.0.0.1*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r - 0.105 um' [trk] unit '' source ''
sum [$binary.0.0.1*40 $past.0.0.1*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r + 0.095 um, where it stands between the two' [trk] unit '' source ''
sum [$past.0.0.2*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r + 0.095 um' [trk] unit '' source ''
sum [$binary.0.0.2*160 $past.0.0.2*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r + 0.895 um, where it stands between the two' [trk] unit '' source ''
sum [$past.0.0.3*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r + 0.895 um' [trk] unit '' source ''
sum [$binary.0.0.3*40 $past.0.0.3*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r + 1.095 um, where it stands between the two' [trk] unit '' source ''
sum [$past.0.0.4*1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: how far it stands past $row.r + 1.095 um' [trk] unit '' source ''
sum [$binary.0.0.4*21021 $past.0.0.4*-1] [0, None] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: no further than $row.r + 106.2 um, where it stands between the two' [trk] unit '' source ''
sum [$binary.0.0.0*1 $binary.0.0.1*1 $binary.0.0.2*1 $binary.0.0.3*1 $binary.0.0.4*1] [1, 1] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: in one of the places between where its edges meet theirs' [trk] unit '' source ''
sum [q.y*1 $past.0.0.0*-1 $past.0.0.1*-1 $past.0.0.2*-1 $past.0.0.3*-1 $past.0.0.4*-1 $binary.0.0.1*-21219 $binary.0.0.2*-21259 $binary.0.0.3*-21419 $binary.0.0.4*-21459] [-21239, -21239] 'e: trk (m1, b), along the gates of M1 and M2 from x = 0 to 1.5 um: where it stands, from $row.r - 106.2 um' [trk] unit '' source ''
determined q.y : $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4
auxiliary $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4
variables $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $zero, q.y
== equal gates under a grid square
refused e: M1's and M2's gates each less than a 5 nm grid square in area, which the solve's shares count
== equal gates a grid square
gate 'e' equal M1 (0, 0, 5, 5) "M1's gate" $zero+0 $row.r+0 $zero+5 $row.r+5
gate 'e' equal M2 (1000, 0, 1005, 5) "M2's gate" $zero+1000 $row.r+0 $zero+1005 $row.r+5
conflict none
pinned $row.r=0
auxiliary 
variables $zero
== equal band past 64 bits
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+9223372036854775000 $zero+500 $row.r+9223372036854776000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+9223372036854775000 $zero+1500 $row.r+9223372036854776000
conflict none
crossed col m2 'e' $row.r 9223372036854775000 9223372036854776000 $zero
pinned 
sum [$past.0.0.0*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -106.2 um' [col] unit '' source ''
sum [$binary.0.0.0*21220 $past.0.0.0*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = -0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.1*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -0.1 um' [col] unit '' source ''
sum [$binary.0.0.1*40 $past.0.0.1*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.2*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.1 um' [col] unit '' source ''
sum [$binary.0.0.2*60 $past.0.0.2*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.3*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.4 um' [col] unit '' source ''
sum [$binary.0.0.3*40 $past.0.0.3*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.4*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.6 um' [col] unit '' source ''
sum [$binary.0.0.4*60 $past.0.0.4*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.9 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.5*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.9 um' [col] unit '' source ''
sum [$binary.0.0.5*40 $past.0.0.5*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.6*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.1 um' [col] unit '' source ''
sum [$binary.0.0.6*60 $past.0.0.6*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.7*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.4 um' [col] unit '' source ''
sum [$binary.0.0.7*40 $past.0.0.7*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.8*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.6 um' [col] unit '' source ''
sum [$binary.0.0.8*20920 $past.0.0.8*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 106.2 um, where it stands between the two' [col] unit '' source ''
sum [$binary.0.0.0*1 $binary.0.0.1*1 $binary.0.0.2*1 $binary.0.0.3*1 $binary.0.0.4*1 $binary.0.0.5*1 $binary.0.0.6*1 $binary.0.0.7*1 $binary.0.0.8*1] [1, 1] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: in one of the places between where its edges meet theirs' [col] unit '' source ''
sum [p.x*1 $past.0.0.0*-1 $past.0.0.1*-1 $past.0.0.2*-1 $past.0.0.3*-1 $past.0.0.4*-1 $past.0.0.5*-1 $past.0.0.6*-1 $past.0.0.7*-1 $past.0.0.8*-1 $binary.0.0.1*-21220 $binary.0.0.2*-21260 $binary.0.0.3*-21320 $binary.0.0.4*-21360 $binary.0.0.5*-21420 $binary.0.0.6*-21460 $binary.0.0.7*-21520 $binary.0.0.8*-21560] [-21240, -21240] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: where it stands, from x = -106.2 um' [col] unit '' source ''
sum [$past.0.0.1*1 $binary.0.0.2*40 $past.0.0.3*-1 $binary.0.0.3*40 $past.0.0.5*-1 $binary.0.0.6*-40 $past.0.0.7*1 $binary.0.0.7*-40] [-1, 1] "e: m2 over M1's and M2's gates, their shares of their gate area within 1 % of each other, as 1 times M1's area under it less 1 times M2's" [] unit 'in 0.005 um2, each $past a 5 nm step' source ''
determined p.x : $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8
auxiliary $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8
variables $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $zero, p.x
== equal band within 64 bits
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+9223372036854770000 $zero+500 $row.r+9223372036854771000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+9223372036854770000 $zero+1500 $row.r+9223372036854771000
conflict none
crossed col m2 'e' $row.r 9223372036854770000 9223372036854771000 $zero
pinned 
sum [$past.0.0.0*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -106.2 um' [col] unit '' source ''
sum [$binary.0.0.0*21220 $past.0.0.0*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = -0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.1*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -0.1 um' [col] unit '' source ''
sum [$binary.0.0.1*40 $past.0.0.1*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.2*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.1 um' [col] unit '' source ''
sum [$binary.0.0.2*60 $past.0.0.2*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.3*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.4 um' [col] unit '' source ''
sum [$binary.0.0.3*40 $past.0.0.3*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.4*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.6 um' [col] unit '' source ''
sum [$binary.0.0.4*60 $past.0.0.4*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.9 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.5*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.9 um' [col] unit '' source ''
sum [$binary.0.0.5*40 $past.0.0.5*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.6*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.1 um' [col] unit '' source ''
sum [$binary.0.0.6*60 $past.0.0.6*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.7*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.4 um' [col] unit '' source ''
sum [$binary.0.0.7*40 $past.0.0.7*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.8*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.6 um' [col] unit '' source ''
sum [$binary.0.0.8*20920 $past.0.0.8*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 106.2 um, where it stands between the two' [col] unit '' source ''
sum [$binary.0.0.0*1 $binary.0.0.1*1 $binary.0.0.2*1 $binary.0.0.3*1 $binary.0.0.4*1 $binary.0.0.5*1 $binary.0.0.6*1 $binary.0.0.7*1 $binary.0.0.8*1] [1, 1] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: in one of the places between where its edges meet theirs' [col] unit '' source ''
sum [p.x*1 $past.0.0.0*-1 $past.0.0.1*-1 $past.0.0.2*-1 $past.0.0.3*-1 $past.0.0.4*-1 $past.0.0.5*-1 $past.0.0.6*-1 $past.0.0.7*-1 $past.0.0.8*-1 $binary.0.0.1*-21220 $binary.0.0.2*-21260 $binary.0.0.3*-21320 $binary.0.0.4*-21360 $binary.0.0.5*-21420 $binary.0.0.6*-21460 $binary.0.0.7*-21520 $binary.0.0.8*-21560] [-21240, -21240] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: where it stands, from x = -106.2 um' [col] unit '' source ''
sum [$past.0.0.1*1 $binary.0.0.2*40 $past.0.0.3*-1 $binary.0.0.3*40 $past.0.0.5*-1 $binary.0.0.6*-40 $past.0.0.7*1 $binary.0.0.7*-40] [-1, 1] "e: m2 over M1's and M2's gates, their shares of their gate area within 1 % of each other, as 1 times M1's area under it less 1 times M2's" [] unit 'in 0.005 um2, each $past a 5 nm step' source ''
determined p.x : $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8
auxiliary $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8
variables $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $zero, p.x
== check two gates of 2^63 nm2
ok
== check two gates of 2^63 nm2, one half covered
refused e: m1 over 50 % of M1's, 0 % of M2's gate area, 50 % apart, past 1 %, as drawn, though the solve placed the routing that crosses the gates for shares within it: shapes on one conductor overlap over a gate, whose area the solve counts once for each, or the lowering draws a fill over one after the solve
== check a gate's area under a conductor past 128 bits
refused e: M1's gate at (-9.22337e+15, -9.22337e+15)-(9.22337e+15, 9.22337e+15) um: its area under m1, past the 128 bits in which the rules measure an area
== check a gate's area under a conductor within 128 bits
refused e: m1 over 100 % of M2's, 50 % of M1's gate area, 50 % apart, past 1 %, as drawn, though the solve placed the routing that crosses the gates for shares within it: shapes on one conductor overlap over a gate, whose area the solve counts once for each, or the lowering draws a fill over one after the solve
== stated conflict past 64 bits
conflict grid 1 of 2 chooses True
row [x*1 y*-1 $choice.1.0*-1] [0, None] 'x past y' [o] unit '' source ''
row [a*1 x*-1] [4611686018427387904, None] 'a past x' [] unit '' source ''
row [y*1 b*-1] [4611686018427387904, None] 'y past b' [] unit '' source ''
row [x*1 y*-1 $choice.1.1*-1] [1, None] 'x well past y' [o] unit '' source ''
row [$choice.1.0*1 $choice.1.1*1] [1, None] 'E' [o] unit '' source ''
row [b*1 a*-1 $choice.0.0*-1] [-9223372036854775809, None] 'b at most 2^63 below a' [o] unit '' source ''
row [$choice.0.1*-1] [0, None] 'q past p' [o] unit '' source ''
row [$choice.0.0*1 $choice.0.1*1] [1, None] 'A' [o] unit '' source ''
unheld b at most 2^63 below a: a bound of -9223372036854775809 grid steps, past the 64 bits in which a conflict's message holds it
pinned p=0, q=0
edge x -> a 4611686018427387904 'a past x' []
edge b -> y 4611686018427387904 'y past b' []
edge a -> b -9223372036854775808 'b at most 2^63 below a' [o]
sum [x*1 y*-1 $choice.1.0*-100000] [-99999, None] 'x past y' [o] unit '' source ''
sum [x*1 y*-1 $choice.1.1*-100000] [-99998, None] 'x well past y' [o] unit '' source ''
sum [$choice.1.0*1 $choice.1.1*1] [1, None] 'E' [o] unit '' source ''
choice $choice.1.0: y -> x 1 'x past y' [o]
choice $choice.1.1: y -> x 2 'x well past y' [o]
auxiliary 
variables $choice.1.0, $choice.1.1, $zero, a, b, x, y
== stated conflict within 64 bits
conflict grid 1 of 2 chooses True
row [x*1 y*-1 $choice.1.0*-1] [0, None] 'x past y' [o] unit '' source ''
row [a*1 x*-1] [4611686018427387904, None] 'a past x' [] unit '' source ''
row [y*1 b*-1] [4611686018427387904, None] 'y past b' [] unit '' source ''
row [x*1 y*-1 $choice.1.1*-1] [1, None] 'x well past y' [o] unit '' source ''
row [$choice.1.0*1 $choice.1.1*1] [1, None] 'E' [o] unit '' source ''
row [b*1 a*-1 $choice.0.0*-1] [-9223372036854775808, None] 'b at most 2^63 - 1 below a' [o] unit '' source ''
row [$choice.0.1*-1] [0, None] 'q past p' [o] unit '' source ''
row [$choice.0.0*1 $choice.0.1*1] [1, None] 'A' [o] unit '' source ''
unheld 
pinned p=0, q=0
edge x -> a 4611686018427387904 'a past x' []
edge b -> y 4611686018427387904 'y past b' []
edge a -> b -9223372036854775807 'b at most 2^63 - 1 below a' [o]
sum [x*1 y*-1 $choice.1.0*-100000] [-99999, None] 'x past y' [o] unit '' source ''
sum [x*1 y*-1 $choice.1.1*-100000] [-99998, None] 'x well past y' [o] unit '' source ''
sum [$choice.1.0*1 $choice.1.1*1] [1, None] 'E' [o] unit '' source ''
choice $choice.1.0: y -> x 1 'x past y' [o]
choice $choice.1.1: y -> x 2 'x well past y' [o]
auxiliary 
variables $choice.1.0, $choice.1.1, $zero, a, b, x, y
== intent group depth past 64 bits
refused col (m2, a) left of M1's gate at x = 0 to 0.5 um: $zero - $crossing.4 >= -680564733841876779205222672597455100 nm, past the 64 bits in which the solve holds a difference
== intent group budget past 64 bits
refused no unrelated conductors over M1's gates: the routing's crossings of their edges cover at most 1 % of their 1.88895e+16 um2 with what is drawn there before it (0 um2): a bound of 751800744050967246528 grid steps, past the 64 bits in which the solve holds a row
== intent group column within a depth of the gap
conflict none
pinned $row.r=0
edge $zero -> $crossing.0 0 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" []
edge $crossing.0 -> $zero 0 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" []
edge $zero -> $crossing.1 1500 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" []
edge $crossing.1 -> $zero -1500 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" []
sum [$crossing.0*1 p.x*-1 $choice.0.0*-21240] [-21189, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $crossing.1*-1 $choice.0.1*-21240] [-21189, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1] [1, None] 'no unrelated conductors over M1/M2: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits, 1 of the gaps between them narrower than it' [col] unit '' source ''
sum [$crossing.0*-1] [0, None] "no unrelated conductors over M1's gates: the routing's crossings of their edges cover at most 1 % of their 0.5 um2 with what is drawn there before it (0.0025 um2)" [] unit 'in 0.005 um2' source ''
sum [$crossing.1*1] [300, None] "no unrelated conductors over M2's gates: the routing's crossings of their edges cover at most 1 % of their 0.5 um2 with what is drawn there before it (0.01 um2)" [] unit 'in 0.005 um2' source ''
choice $choice.0.0: p.x -> $crossing.0 51 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col]
choice $choice.0.1: $crossing.1 -> p.x 51 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
auxiliary 
variables $choice.0.0, $choice.0.1, $crossing.0, $crossing.1, $zero, p.x
== intent group column a depth wider than the gap
conflict none
pinned $row.r=0
edge $zero -> $crossing.0 0 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" []
edge $crossing.0 -> $zero -5 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" []
edge $zero -> $crossing.1 495 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" []
edge $crossing.1 -> $zero -500 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" []
edge $zero -> $crossing.2 1000 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" []
edge $crossing.2 -> $zero -1000 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" []
edge $zero -> $crossing.3 1500 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" []
edge $crossing.3 -> $zero -1500 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" []
sum [$crossing.0*1 p.x*-1 $choice.0.0*-21240] [-21189, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $crossing.1*-1 $choice.0.1*-21240] [-21189, None] "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [$crossing.2*1 p.x*-1 $choice.0.1*-21240] [-21189, None] "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [p.x*1 $crossing.3*-1 $choice.0.2*-21240] [-21189, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1 $choice.0.2*1] [1, None] 'no unrelated conductors over M1/M2: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits' [col] unit '' source ''
sum [$crossing.0*-1 $crossing.1*1] [99, None] "no unrelated conductors over M1's gates: the routing's crossings of their edges cover at most 1 % of their 0.5 um2 with what is drawn there before it (0 um2)" [] unit 'in 0.005 um2' source ''
sum [$crossing.2*-1 $crossing.3*1] [100, None] "no unrelated conductors over M2's gates: the routing's crossings of their edges cover at most 1 % of their 0.5 um2 with what is drawn there before it (0.01 um2)" [] unit 'in 0.005 um2' source ''
choice $choice.0.0: p.x -> $crossing.0 51 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col]
choice $choice.0.1: $crossing.1 -> p.x 51 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col]; p.x -> $crossing.2 51 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.0.2: $crossing.3 -> p.x 51 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.0.2, $crossing.0, $crossing.1, $crossing.2, $crossing.3, $zero, p.x
== none pinned reversed
gate 'm' none M1 (1000, 0, 1500, 1000) "M1's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
gate 'm' none M2 (0, 0, 500, 1000) "M2's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
conflict none
pinned $row.r=0
sum [$zero*1 p.x*-1 $choice.0.0*-21240] [-21220, None] "col (m2, a) left of M2's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.1*-21240] [-21120, None] "col (m2, a) right of M2's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [$zero*1 p.x*-1 $choice.0.1*-21240] [-21420, None] "col (m2, a) left of M1's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.2*-21240] [-20920, None] "col (m2, a) right of M1's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1 $choice.0.2*1] [1, None] 'm: col (m2, a), across the gates of M2 and M1 from y = 0 to 1 um, beside them or between two where it fits' [col] unit '' source ''
choice $choice.0.0: p.x -> $zero 20 "col (m2, a) left of M2's gate at x = 0 to 0.5 um" [col]
choice $choice.0.1: $zero -> p.x 120 "col (m2, a) right of M2's gate at x = 0 to 0.5 um" [col]; p.x -> $zero -180 "col (m2, a) left of M1's gate at x = 1 to 1.5 um" [col]
choice $choice.0.2: $zero -> p.x 320 "col (m2, a) right of M1's gate at x = 1 to 1.5 um" [col]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.0.2, $zero, p.x
== equal track in the gap
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
crossed trk m1 'e' $row.r 0 1000 $zero
pinned $row.r=0
auxiliary 
variables $zero
== framed conflict
gate 'm' none M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'm' none M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict grid 5 of 4 chooses True
row [q.y*-1 $choice.0.0*-1] [19, None] "trk (m1, x) below M1 and M2's gates" [trk] unit '' source ''
row [q.y*1] [0, None] 'trk above 0' [] unit '' source ''
row [q.y*1 $choice.0.1*-1] [219, None] "trk (m1, x) above M1 and M2's gates" [trk] unit '' source ''
row [q.y*-1] [-200, None] 'trk below 1000' [] unit '' source ''
row [$choice.0.0*1 $choice.0.1*1] [1, None] 'm: trk (m1, x), along the gates of M1 and M2 from x = 0 to 1.5 um, below or above them' [trk] unit '' source ''
pinned $row.r=0
edge $zero -> q.y 0 'trk above 0' []
edge q.y -> $zero -1000 'trk below 1000' []
edge $zero -> p.x 300 'col right of 300' []
edge p.x -> $zero -1200 'col left of 1200' []
sum [$zero*1 q.y*-1 $choice.0.0*-21240] [-21220, None] "trk (m1, x) below M1 and M2's gates" [trk] unit '' source ''
sum [q.y*1 $zero*-1 $choice.0.1*-21240] [-21020, None] "trk (m1, x) above M1 and M2's gates" [trk] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1] [1, None] 'm: trk (m1, x), along the gates of M1 and M2 from x = 0 to 1.5 um, below or above them' [trk] unit '' source ''
sum [$zero*1 p.x*-1 $choice.1.0*-21240] [-21180, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.1.1*-21240] [-20880, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.1.0*1 $choice.1.1*1] [1, None] 'm: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits, 1 of the gaps between them narrower than it' [col] unit '' source ''
choice $choice.0.0: q.y -> $zero 20 "trk (m1, x) below M1 and M2's gates" [trk]
choice $choice.0.1: $zero -> q.y 220 "trk (m1, x) above M1 and M2's gates" [trk]
choice $choice.1.0: p.x -> $zero 60 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col]
choice $choice.1.1: $zero -> p.x 360 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.1.0, $choice.1.1, $zero, p.x, q.y
== stacked conflict
gate 'm' none M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'm' none M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict grid 5 of 4 chooses True
row [p.x*-1 $choice.1.0*-1] [59, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
row [p.x*1] [60, None] 'col right of 300' [] unit '' source ''
row [p.x*1 $choice.1.1*-1] [359, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
row [p.x*-1] [-240, None] 'col left of 1200' [] unit '' source ''
row [$choice.1.0*1 $choice.1.1*1] [1, None] 'm: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits, 1 of the gaps between them narrower than it' [col] unit '' source ''
pinned $row.r=0
edge $zero -> q.y 0 'trk above 0' []
edge q.y -> $zero -1000 'trk below 1000' []
edge $zero -> p.x 300 'col right of 300' []
edge p.x -> $zero -1200 'col left of 1200' []
sum [$zero*1 q.y*-1 $choice.0.0*-21240] [-21220, None] "trk (m1, x) below M1 and M2's gates" [trk] unit '' source ''
sum [q.y*1 $zero*-1 $choice.0.1*-21240] [-21020, None] "trk (m1, x) above M1 and M2's gates" [trk] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1] [1, None] 'm: trk (m1, x), along the gates of M1 and M2 from x = 0 to 1.5 um, below or above them' [trk] unit '' source ''
sum [$zero*1 p.x*-1 $choice.1.0*-21240] [-21180, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.1.1*-21240] [-20880, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.1.0*1 $choice.1.1*1] [1, None] 'm: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits, 1 of the gaps between them narrower than it' [col] unit '' source ''
choice $choice.0.0: q.y -> $zero 20 "trk (m1, x) below M1 and M2's gates" [trk]
choice $choice.0.1: $zero -> q.y 220 "trk (m1, x) above M1 and M2's gates" [trk]
choice $choice.1.0: p.x -> $zero 60 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col]
choice $choice.1.1: $zero -> p.x 360 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.1.0, $choice.1.1, $zero, p.x, q.y
== an option at its bound
gate 'm' none M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'm' none M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
pinned $row.r=0
edge $zero -> p.x -100 'col right of -100' []
sum [$zero*1 p.x*-1 $choice.0.0*-21240] [-21220, None] "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.1*-21240] [-21120, None] "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col] unit '' source ''
sum [$zero*1 p.x*-1 $choice.0.1*-21240] [-21420, None] "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [p.x*1 $zero*-1 $choice.0.2*-21240] [-20920, None] "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col] unit '' source ''
sum [$choice.0.0*1 $choice.0.1*1 $choice.0.2*1] [1, None] 'm: col (m2, a), across the gates of M1 and M2 from y = 0 to 1 um, beside them or between two where it fits' [col] unit '' source ''
choice $choice.0.0: p.x -> $zero 20 "col (m2, a) left of M1's gate at x = 0 to 0.5 um" [col]
choice $choice.0.1: $zero -> p.x 120 "col (m2, a) right of M1's gate at x = 0 to 0.5 um" [col]; p.x -> $zero -180 "col (m2, a) left of M2's gate at x = 1 to 1.5 um" [col]
choice $choice.0.2: $zero -> p.x 320 "col (m2, a) right of M2's gate at x = 1 to 1.5 um" [col]
auxiliary 
variables $choice.0.0, $choice.0.1, $choice.0.2, $zero, p.x
== intent group edges off the grid, one gate's share whole
refused no unrelated conductors over M1's gates: the routing crosses their edges at x = 2.501 um, off the 5 nm grid on which the solve holds their share of MP.10's 1 %
== equal reach off the grid
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
crossed col m2 'e' $row.r 0 1000 $zero
pinned 
sum [$past.0.0.0*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -106.805 um' [col] unit '' source ''
sum [$binary.0.0.0*21341 $past.0.0.0*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = -0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.1*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -0.1 um' [col] unit '' source ''
sum [$binary.0.0.1*40 $past.0.0.1*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.2*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.1 um' [col] unit '' source ''
sum [$binary.0.0.2*60 $past.0.0.2*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.3*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.4 um' [col] unit '' source ''
sum [$binary.0.0.3*40 $past.0.0.3*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.4*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.6 um' [col] unit '' source ''
sum [$binary.0.0.4*60 $past.0.0.4*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.9 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.5*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.9 um' [col] unit '' source ''
sum [$binary.0.0.5*40 $past.0.0.5*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.6*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.1 um' [col] unit '' source ''
sum [$binary.0.0.6*60 $past.0.0.6*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.7*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.4 um' [col] unit '' source ''
sum [$binary.0.0.7*40 $past.0.0.7*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.8*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.6 um' [col] unit '' source ''
sum [$binary.0.0.8*21041 $past.0.0.8*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 106.805 um, where it stands between the two' [col] unit '' source ''
sum [$binary.0.0.0*1 $binary.0.0.1*1 $binary.0.0.2*1 $binary.0.0.3*1 $binary.0.0.4*1 $binary.0.0.5*1 $binary.0.0.6*1 $binary.0.0.7*1 $binary.0.0.8*1] [1, 1] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: in one of the places between where its edges meet theirs' [col] unit '' source ''
sum [p.x*1 $past.0.0.0*-1 $past.0.0.1*-1 $past.0.0.2*-1 $past.0.0.3*-1 $past.0.0.4*-1 $past.0.0.5*-1 $past.0.0.6*-1 $past.0.0.7*-1 $past.0.0.8*-1 $binary.0.0.1*-21341 $binary.0.0.2*-21381 $binary.0.0.3*-21441 $binary.0.0.4*-21481 $binary.0.0.5*-21541 $binary.0.0.6*-21581 $binary.0.0.7*-21641 $binary.0.0.8*-21681] [-21361, -21361] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: where it stands, from x = -106.805 um' [col] unit '' source ''
sum [$past.0.0.1*1 $binary.0.0.2*40 $past.0.0.3*-1 $binary.0.0.3*40 $past.0.0.5*-1 $binary.0.0.6*-40 $past.0.0.7*1 $binary.0.0.7*-40] [-1, 1] "e: m2 over M1's and M2's gates, their shares of their gate area within 1 % of each other, as 1 times M1's area under it less 1 times M2's" [] unit 'in 0.005 um2, each $past a 5 nm step' source ''
determined p.x : $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8
auxiliary $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8
variables $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $zero, p.x
== equal column clamped at the band's bottom
gate 'e' equal M1 (0, 0, 500, 1000) "M1's gate" $zero+0 $row.r+0 $zero+500 $row.r+1000
gate 'e' equal M2 (1000, 0, 1500, 1000) "M2's gate" $zero+1000 $row.r+0 $zero+1500 $row.r+1000
conflict none
crossed col m2 'e' $row.r 0 1000 $zero
pinned 
edge v.y -> $row.r 0 "col's bottom at most the row" []
edge $row.r -> v.y -600 "col's bottom at least 600 below the row" []
sum [$past.0.0.0*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -106.2 um' [col] unit '' source ''
sum [$binary.0.0.0*21220 $past.0.0.0*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = -0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.1*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = -0.1 um' [col] unit '' source ''
sum [$binary.0.0.1*40 $past.0.0.1*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.2*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.1 um' [col] unit '' source ''
sum [$binary.0.0.2*60 $past.0.0.2*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.3*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.4 um' [col] unit '' source ''
sum [$binary.0.0.3*40 $past.0.0.3*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.4*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.6 um' [col] unit '' source ''
sum [$binary.0.0.4*60 $past.0.0.4*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 0.9 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.5*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 0.9 um' [col] unit '' source ''
sum [$binary.0.0.5*40 $past.0.0.5*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.1 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.6*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.1 um' [col] unit '' source ''
sum [$binary.0.0.6*60 $past.0.0.6*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.4 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.7*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.4 um' [col] unit '' source ''
sum [$binary.0.0.7*40 $past.0.0.7*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 1.6 um, where it stands between the two' [col] unit '' source ''
sum [$past.0.0.8*1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: how far it stands past x = 1.6 um' [col] unit '' source ''
sum [$binary.0.0.8*20920 $past.0.0.8*-1] [0, None] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: no further than x = 106.2 um, where it stands between the two' [col] unit '' source ''
sum [$binary.0.0.0*1 $binary.0.0.1*1 $binary.0.0.2*1 $binary.0.0.3*1 $binary.0.0.4*1 $binary.0.0.5*1 $binary.0.0.6*1 $binary.0.0.7*1 $binary.0.0.8*1] [1, 1] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: in one of the places between where its edges meet theirs' [col] unit '' source ''
sum [p.x*1 $past.0.0.0*-1 $past.0.0.1*-1 $past.0.0.2*-1 $past.0.0.3*-1 $past.0.0.4*-1 $past.0.0.5*-1 $past.0.0.6*-1 $past.0.0.7*-1 $past.0.0.8*-1 $binary.0.0.1*-21220 $binary.0.0.2*-21260 $binary.0.0.3*-21320 $binary.0.0.4*-21360 $binary.0.0.5*-21420 $binary.0.0.6*-21460 $binary.0.0.7*-21520 $binary.0.0.8*-21560] [-21240, -21240] 'e: col (m2, a), over the gates of M1 and M2 from y = 0 to 1 um: where it stands, from x = -106.2 um' [col] unit '' source ''
sum [$past.0.0.1*1 $binary.0.0.2*40 $past.0.0.3*-1 $binary.0.0.3*40 $past.0.0.5*-1 $binary.0.0.6*-40 $past.0.0.7*1 $binary.0.0.7*-40] [-1, 1] "e: m2 over M1's and M2's gates, their shares of their gate area within 1 % of each other, as 1 times M1's area under it less 1 times M2's" [] unit 'in 0.005 um2, each $past a 5 nm step' source ''
determined p.x : $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8
auxiliary $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8
variables $binary.0.0.0, $binary.0.0.1, $binary.0.0.2, $binary.0.0.3, $binary.0.0.4, $binary.0.0.5, $binary.0.0.6, $binary.0.0.7, $binary.0.0.8, $past.0.0.0, $past.0.0.1, $past.0.0.2, $past.0.0.3, $past.0.0.4, $past.0.0.5, $past.0.0.6, $past.0.0.7, $past.0.0.8, $row.r, $zero, p.x, v.y
"#;
