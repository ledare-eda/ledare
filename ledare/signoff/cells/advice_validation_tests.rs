// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The redundant cuts' advice stated on real statements: each scenario of a
//! source layout's statements, cells drawn of them and recording them as a
//! drawing does, checked, the edits that the findings give applied to the
//! statements, those then stated through `Layout.state`'s own checks
//! (statements' `stating` and `images_problem`), and the cells checked again
//! with the edited statements' records, which accept every single cut that
//! the findings held (decisions/signoff.md, "The redundant cuts hold every
//! connection to two cuts ...").
//!
//! A stick diagram's statements stand here as the layout's statements that
//! its joins' `cuts` and its `single_cuts` become, each drawing's its own; a
//! procedural layout's as its parameters' entries, which each drawing states
//! as the host splits them (procedural/plan.rs, `own_statements`): an entry
//! of nets whole in every drawing, one that names vias in each drawing that
//! draws one of them, by its name there. What this doesn't reach is Stick's
//! own checks of a diagram's statements, the host's split itself, and what
//! a drawing would draw of the statements: the statements and the cells are
//! made up alike for each scenario.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::{
    Connection, Instance, Intent, Mosfet as MosfetMessage, SymmetryPair, intent,
};
use report_rust_proto::ledare::cut_edit::Edit as Kind;
use report_rust_proto::ledare::{CutEdit, SignoffFinding};
use statements::{Layout, SingleCuts as Single, Stated, Typed, images_problem, stating};

use super::*;

/// The reason that the edits' new statements give.
const WHY: &str = "the test's";

/// A drawing of a cell: its shapes, each with the drawing's scope, and its
/// named cuts, as its lowering records them.
#[derive(Clone, Default)]
struct Drawing {
    shapes: Vec<ShapeMessage>,
    named: Vec<cell_rust_proto::ledare::NamedCut>,
}

impl Drawing {
    /// A via of `layer`, via1 or via2, at `x` on `net`, its pads its own,
    /// drawn in the drawing `scope`, its cut named `name` where the
    /// routing's via drew it, else of no via.
    fn via(&mut self, x: i64, net: &str, scope: &str, layer: &str, name: Option<&str>) {
        let (low, high) = if layer == "via1" {
            ("m1", "m2")
        } else {
            ("m2", "m3")
        };
        let pad = rect(x, 0, x + 1000, 460);
        let mut cut = shape(layer, rect(x + 100, 100, x + 360, 360), net);
        cut.scope = scope.to_string();
        for (layer, r) in [(low, pad), (high, pad)] {
            let mut drawn = shape(layer, r, net);
            drawn.scope = scope.to_string();
            self.shapes.push(drawn);
        }
        self.shapes.push(cut.clone());
        if let Some(name) = name {
            self.named.push(cell_rust_proto::ledare::NamedCut {
                via: name.to_string(),
                cut: MessageField::some(cut),
                ..Default::default()
            });
        }
    }

    /// A row's gate head at `x` on `net`, one contact from its poly to its
    /// m1 pad, drawn in the drawing `scope`, which a statement names by its
    /// pin, `name`, as the rows record its cut (`NamedCut.head`).
    fn head(&mut self, x: i64, net: &str, scope: &str, name: &str) {
        let pad = rect(x, 0, x + 1000, 460);
        let mut cut = shape("contact", rect(x + 100, 100, x + 320, 320), net);
        cut.scope = scope.to_string();
        for layer in ["poly", "m1"] {
            let mut drawn = shape(layer, pad, net);
            drawn.scope = scope.to_string();
            self.shapes.push(drawn);
        }
        self.shapes.push(cut.clone());
        self.named.push(cell_rust_proto::ledare::NamedCut {
            via: name.to_string(),
            cut: MessageField::some(cut),
            head: true,
            ..Default::default()
        });
    }
}

/// A source layout's statements: a stick diagram's, each drawing's own, by
/// its subcell's path; a procedural layout's parameters' entries.
#[derive(Clone)]
enum Authored {
    Stick(BTreeMap<String, Vec<Single>>),
    Procedural(Vec<Single>),
}

/// A cell of a scenario: its name, its drawings by their subcells' paths,
/// "" its own, its placements, its statements and its module's netlist.
struct CellSpec {
    name: String,
    drawings: BTreeMap<String, Drawing>,
    placements: Vec<cell_rust_proto::ledare::Placement>,
    authored: Authored,
    netlist: Netlist,
}

/// A scenario: its cells, the top first, and the cut layers checked.
struct Scenario {
    cells: Vec<CellSpec>,
    cuts: Vec<&'static str>,
}

fn single(nets: &[&str], at: &[&str]) -> Single {
    Single {
        nets: nets.iter().map(|n| n.to_string()).collect(),
        why: "w".to_string(),
        at: at.iter().map(|a| a.to_string()).collect(),
    }
}

fn netlist(nets: &[&str]) -> Netlist {
    Netlist {
        nets: nets.iter().map(|n| n.to_string()).collect(),
        ..Default::default()
    }
}

/// The statements that drawing `subcell` of `authored` states: a stick
/// diagram's own; of a procedural layout's entries, each of nets whole, and
/// each that names a via of the drawing's own, by its name there.
fn drawn(authored: &Authored, subcell: &str) -> Vec<Single> {
    match authored {
        Authored::Stick(by) => by.get(subcell).cloned().unwrap_or_default(),
        Authored::Procedural(entries) => entries
            .iter()
            .filter_map(|e| {
                if e.at.is_empty() {
                    return Some(e.clone());
                }
                let mut at: Vec<String> =
                    e.at.iter()
                        .filter_map(|entry| {
                            let (path, via) = entry.rsplit_once('/').unwrap_or(("", entry));
                            (path == subcell).then(|| via.to_string())
                        })
                        .collect();
                at.sort();
                (!at.is_empty()).then(|| Single { at, ..e.clone() })
            })
            .collect(),
    }
}

/// The cells and the circuit of `scenario`, each drawing recording its
/// statements as a drawing's cell does.
fn made(scenario: &Scenario) -> (Library, Package) {
    let record = |s: &Single| {
        single_cuts(
            &s.nets.iter().map(String::as_str).collect::<Vec<_>>(),
            &s.why,
            &s.at.iter().map(String::as_str).collect::<Vec<_>>(),
        )
    };
    let cells = scenario
        .cells
        .iter()
        .map(|c| {
            let own = c.drawings.get("").cloned().unwrap_or_default();
            let mut shapes: Vec<ShapeMessage> = Vec::new();
            for d in c.drawings.values() {
                shapes.extend(d.shapes.iter().cloned());
            }
            geometry_cell(
                &c.name,
                Geometry {
                    shapes,
                    placements: c.placements.clone(),
                    procedural: matches!(c.authored, Authored::Procedural(_)),
                    single_cuts: drawn(&c.authored, "").iter().map(record).collect(),
                    named_cuts: own.named,
                    subcells: c
                        .drawings
                        .iter()
                        .filter(|(path, _)| !path.is_empty())
                        .map(|(path, d)| cell_rust_proto::ledare::SubcellScope {
                            path: path.clone(),
                            r#box: MessageField::some(RectMessage {
                                x0: 0,
                                y0: 0,
                                x1: 100_000,
                                y1: 460,
                                ..Default::default()
                            }),
                            single_cuts: drawn(&c.authored, path).iter().map(record).collect(),
                            named_cuts: d.named.clone(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                },
            )
        })
        .collect();
    let package = Package {
        top: scenario.cells[0].name.clone(),
        modules: scenario
            .cells
            .iter()
            .map(|c| Module {
                name: c.name.clone(),
                body: Some(module::Body::Netlist(Box::new(c.netlist.clone()))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let library = Library {
        top: scenario.cells[0].name.clone(),
        cells,
        ..Default::default()
    };
    (library, package)
}

/// The redundant cuts' findings of `scenario`, and the cut layers' stated
/// cuts' count.
fn checked(scenario: &Scenario) -> (Vec<SignoffFinding>, usize) {
    let (library, package) = made(scenario);
    let read = Cells::read(
        library.encode_to_vec(),
        package.encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read");
    let (found, stated) = read
        .redundant_cuts(&redundant_hazard(&scenario.cuts))
        .unwrap();
    let count = stated.iter().map(|s| s.cuts as usize).sum();
    (found, count)
}

/// Each drawing's statements of each cell of `scenario` stated of its
/// layout through `Layout.state`'s checks, which take them all.
fn stated_alike(scenario: &Scenario) {
    let (_, package) = made(scenario);
    let tech = Tech::new(gf180()).expect("the rules");
    for c in &scenario.cells {
        let module = package
            .modules
            .iter()
            .find(|m| m.name == c.name)
            .expect("the cell's module");
        let layout = Layout {
            package: &package,
            module,
            tech: &tech,
            frozen: false,
            rows: None,
            bare: true,
            lowerings: 0,
            cut: false,
        };
        for path in c.drawings.keys() {
            let statements: Vec<Stated> = drawn(&c.authored, path)
                .into_iter()
                .map(Stated::SingleCuts)
                .collect();
            let given = stating(&layout, Vec::new(), statements.clone()).expect("no failure");
            assert!(given.is_ok(), "{} {path:?}: {given:?}", c.name);
            assert_eq!(
                images_problem(&layout, &Typed(&statements)).expect("no failure"),
                None,
                "{} {path:?}",
                c.name
            );
        }
    }
}

/// The edits of `found`, each once, in their order.
fn edits(found: &[SignoffFinding]) -> Vec<CutEdit> {
    let mut all: Vec<CutEdit> = Vec::new();
    for e in found.iter().flat_map(|f| f.edits.iter()) {
        if !all.contains(e) {
            all.push(e.clone());
        }
    }
    all
}

/// `scenario` with `edits` applied to its statements, as the advice says
/// them: nets stated whole, in the drawing or in the parameters; the
/// joins' cuts that they drop, each statement keeping its other vias and
/// their nets; the parameters' entries that they edit, each of those nets
/// and reason losing what goes, and going where it names no via then; and
/// the vias stated alone. A conflict is no edit.
fn applied(scenario: &mut Scenario, edits: &[CutEdit]) {
    for e in edits {
        let Some(c) = scenario.cells.iter_mut().find(|c| c.name == e.cell) else {
            panic!("no cell {}", e.cell);
        };
        let nets_of: BTreeMap<(String, String), String> = c
            .drawings
            .iter()
            .flat_map(|(path, d)| {
                d.named.iter().map(move |n| {
                    (
                        (path.clone(), n.via.clone()),
                        n.cut.as_option().map(|c| c.net.clone()).unwrap_or_default(),
                    )
                })
            })
            .collect();
        match (&e.edit, &mut c.authored) {
            (Some(Kind::Whole(w)), Authored::Stick(by)) => {
                let drawing = by.entry(e.subcell.clone()).or_default();
                for s in drawing.iter_mut().filter(|s| !s.at.is_empty()) {
                    s.at.retain(|v| !w.dropped.contains(v) && !w.dropped_heads.contains(v));
                    let mut nets: Vec<String> =
                        s.at.iter()
                            .filter_map(|v| nets_of.get(&(e.subcell.clone(), v.clone())).cloned())
                            .collect();
                    nets.sort();
                    nets.dedup();
                    s.nets = nets;
                }
                drawing.retain(|s| !s.nets.is_empty());
                drawing.push(Single {
                    nets: w.nets.clone(),
                    why: WHY.to_string(),
                    at: Vec::new(),
                });
            }
            (Some(Kind::Whole(w)), Authored::Procedural(entries)) => {
                for edit in &w.entries {
                    for entry in entries.iter_mut() {
                        let mut nets = entry.nets.clone();
                        nets.sort();
                        if nets != edit.nets || entry.why != edit.why || entry.at.is_empty() {
                            continue;
                        }
                        entry.nets.retain(|n| !edit.remove_nets.contains(n));
                        entry.at.retain(|a| !edit.remove_at.contains(a));
                        if entry.at.is_empty() {
                            entry.nets.clear();
                        }
                    }
                }
                entries.retain(|e| !e.nets.is_empty());
                entries.push(Single {
                    nets: w.nets.clone(),
                    why: WHY.to_string(),
                    at: Vec::new(),
                });
            }
            (Some(Kind::Alone(a)), Authored::Stick(by)) => {
                for v in &a.vias {
                    let drawing = by.entry(v.subcell.clone()).or_default();
                    if !drawing.iter().any(|s| s.at.contains(&v.name)) {
                        drawing.push(Single {
                            nets: vec![v.net.clone()],
                            why: WHY.to_string(),
                            at: vec![v.name.clone()],
                        });
                    }
                }
            }
            (Some(Kind::Alone(a)), Authored::Procedural(entries)) => {
                let mut nets: Vec<String> = a.vias.iter().map(|v| v.net.clone()).collect();
                nets.sort();
                nets.dedup();
                let mut at: Vec<String> = a
                    .vias
                    .iter()
                    .map(|v| {
                        if v.subcell.is_empty() {
                            v.name.clone()
                        } else {
                            format!("{}/{}", v.subcell, v.name)
                        }
                    })
                    .collect();
                at.sort();
                at.dedup();
                entries.push(Single {
                    nets,
                    why: WHY.to_string(),
                    at,
                });
            }
            _ => {}
        }
    }
}

/// `scenario`'s findings, each with an edit and no conflict; its edits
/// applied, its statements stated through `Layout.state`'s checks, and its
/// cells checked again, which hold no single cut then. Its findings and
/// edits, for the scenario's own assertions.
fn advised(mut scenario: Scenario) -> (Vec<SignoffFinding>, Vec<CutEdit>) {
    stated_alike(&scenario);
    let (found, _) = checked(&scenario);
    assert!(!found.is_empty(), "the scenario holds a single cut");
    for f in &found {
        assert!(!f.edits.is_empty(), "{f:?}");
        assert!(
            !f.edits
                .iter()
                .any(|e| matches!(e.edit, Some(Kind::Conflict(_)))),
            "{f:?}"
        );
    }
    let all = edits(&found);
    applied(&mut scenario, &all);
    stated_alike(&scenario);
    let (again, _) = checked(&scenario);
    assert_eq!(
        again,
        [],
        "the edits leave single cuts that no statement covers"
    );
    (found, all)
}

fn whole_nets(edits: &[CutEdit]) -> Vec<(String, Vec<String>)> {
    edits
        .iter()
        .filter_map(|e| match &e.edit {
            Some(Kind::Whole(w)) => Some((e.cell.clone(), w.nets.clone())),
            _ => None,
        })
        .collect()
}

fn alone_vias(edits: &[CutEdit]) -> Vec<String> {
    edits
        .iter()
        .filter_map(|e| match &e.edit {
            Some(Kind::Alone(a)) => Some(a.vias.iter().map(|v| v.name.clone())),
            _ => None,
        })
        .flatten()
        .collect()
}

fn drawings(entries: Vec<(&str, Drawing)>) -> BTreeMap<String, Drawing> {
    entries
        .into_iter()
        .map(|(path, d)| (path.to_string(), d))
        .collect()
}

fn connection(port: &str, net: &str) -> Connection {
    Connection {
        port: port.to_string(),
        net: net.to_string(),
        ..Default::default()
    }
}

fn instance(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: connections
            .iter()
            .map(|(port, net)| connection(port, net))
            .collect(),
        ..Default::default()
    }
}

fn placed(name: &str, cell: &str, x: i64) -> cell_rust_proto::ledare::Placement {
    cell_rust_proto::ledare::Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        ..Default::default()
    }
}

/// A child's cut that no via drew on its port d, which the parent names
/// out: the child's layout states d whole, by its own name.
#[test]
fn advice_states_a_renamed_child_net_in_the_child() {
    let mut child = Drawing::default();
    child.via(0, "d", "", "via1", None);
    let (_, all) = advised(Scenario {
        cells: vec![
            CellSpec {
                name: "top".to_string(),
                drawings: BTreeMap::new(),
                placements: vec![placed("X1", "half", 0)],
                authored: Authored::Stick(BTreeMap::new()),
                netlist: Netlist {
                    instances: vec![instance("X1", "half", &[("d", "out")])],
                    ..netlist(&["out"])
                },
            },
            CellSpec {
                name: "half".to_string(),
                drawings: drawings(vec![("", child)]),
                placements: vec![],
                authored: Authored::Stick(BTreeMap::new()),
                netlist: netlist(&["d"]),
            },
        ],
        cuts: vec!["via1"],
    });
    assert_eq!(
        whole_nets(&all),
        [("half".to_string(), vec!["d".to_string()])]
    );
}

/// Across cut layers: a cut that no via drew on clk's via2 states clk
/// whole, which covers the routing's via1 `t` too, of which no edit
/// states a `cuts` of its own; and every statement of nets whole says the
/// two cuts' rule.
#[test]
fn advice_covers_a_net_across_cut_layers() {
    let mut own = Drawing::default();
    own.via(0, "clk", "", "via1", Some("t"));
    own.via(2000, "clk", "", "via2", None);
    let (found, all) = advised(Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own)]),
            placements: vec![],
            authored: Authored::Stick(BTreeMap::new()),
            netlist: netlist(&["clk"]),
        }],
        cuts: vec!["via1", "via2"],
    });
    assert_eq!(
        whole_nets(&all),
        [("top".to_string(), vec!["clk".to_string()])]
    );
    assert!(alone_vias(&all).is_empty());
    let report = report_rust_proto::ledare::SignoffReport {
        pdk: "gf180mcuD".to_string(),
        findings: found.clone(),
        ..Default::default()
    };
    for f in &found {
        let words = answers_reading::unstated_advice(f, &report);
        assert!(
            words.contains(
                "drop any `cuts = \"two_x\"` or `\"two_y\"` on those nets' joins, or on the \
                 wires, rails or straps that they inherit them from: a net stated whole leaves \
                 the lowering no cut to choose"
            ),
            "{words}"
        );
        assert!(!words.contains("on the join that makes it"), "{words}");
    }
}

/// A statement that names a via of the net stated whole, s1, loses it, and
/// the other net's via s2 keeps its own.
#[test]
fn advice_drops_the_stated_vias_of_a_net_stated_whole() {
    let mut own = Drawing::default();
    own.via(0, "clk", "", "via1", Some("s1"));
    own.via(2000, "data", "", "via1", Some("s2"));
    own.via(4000, "clk", "", "via1", None);
    let (_, all) = advised(Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own)]),
            placements: vec![],
            authored: Authored::Stick(BTreeMap::from([(
                String::new(),
                vec![single(&["clk", "data"], &["s1", "s2"])],
            )])),
            netlist: netlist(&["clk", "data"]),
        }],
        cuts: vec!["via1"],
    });
    let Some(Kind::Whole(w)) = &all[0].edit else {
        panic!("{all:?}");
    };
    assert_eq!(w.dropped, ["s1"]);
}

/// A row's head that a statement names by its pin, of one contact: the
/// redundant cuts take its single cut as the statement's, its item as any
/// cut's, `clk: contact`, its head by its pin among the statement's `at`,
/// so that the exceptions file pins it by exact count.
#[test]
fn a_named_head_s_single_cut_is_stated() {
    let mut own = Drawing::default();
    own.head(0, "clk", "", "pmos.clk.gate.0");
    let scenario = Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own)]),
            placements: vec![],
            authored: Authored::Stick(BTreeMap::from([(
                String::new(),
                vec![single(&["clk"], &["pmos.clk.gate.0"])],
            )])),
            netlist: netlist(&["clk"]),
        }],
        cuts: vec!["contact"],
    };
    let (library, package) = made(&scenario);
    let read = Cells::read(
        library.encode_to_vec(),
        package.encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read");
    let (found, stated) = read
        .redundant_cuts(&redundant_hazard(&scenario.cuts))
        .unwrap();
    assert_eq!(found, []);
    let said: Vec<(&str, i32, &str, Vec<&str>)> = stated
        .iter()
        .map(|s| {
            (
                s.item.as_str(),
                s.cuts,
                s.why.as_str(),
                s.at.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(said, [("clk: contact", 1, "w", vec!["pmos.clk.gate.0"])]);
}

/// A head's records and a routing via's of one name, which a script's host
/// refuses where the via is named: a statement that names it covers the
/// head's single cut alone, and the via's is a finding, named by the via,
/// so that a via never takes a head's waiver by its name.
#[test]
fn a_head_s_name_covers_no_via_s_cut() {
    let mut own = Drawing::default();
    own.head(0, "clk", "", "pmos.clk.gate.0");
    own.via(2000, "clk", "", "via1", Some("pmos.clk.gate.0"));
    let scenario = Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own)]),
            placements: vec![],
            authored: Authored::Stick(BTreeMap::from([(
                String::new(),
                vec![single(&["clk"], &["pmos.clk.gate.0"])],
            )])),
            netlist: netlist(&["clk"]),
        }],
        cuts: vec!["contact", "via1"],
    };
    let (library, package) = made(&scenario);
    let read = Cells::read(
        library.encode_to_vec(),
        package.encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read");
    let (found, stated) = read
        .redundant_cuts(&redundant_hazard(&scenario.cuts))
        .unwrap();
    let stated: Vec<(&str, i32)> = stated.iter().map(|s| (s.item.as_str(), s.cuts)).collect();
    assert_eq!(stated, [("clk: contact", 1)]);
    let found: Vec<(&str, Vec<&str>)> = found
        .iter()
        .map(|f| {
            (
                f.item.as_str(),
                f.vias.iter().map(|v| v.name.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(found, [("clk: via1", vec!["pmos.clk.gate.0"])]);
}

/// A stick diagram's statement of clk that names a via, s1, and a row's
/// head by its pin, `pmos.clk.gate.0`, each of one cut, where a cut that no
/// via drew states clk whole: the advice drops both, s1's `cuts` and the
/// head's gate joins' `head_cuts`, which `Layout.state` would refuse beside
/// the net whole, as Stick refuses either on a net of `single_cuts`; the
/// head's single contact is then the net's, and covered.
#[test]
fn advice_drops_the_stated_heads_of_a_net_stated_whole() {
    let mut own = Drawing::default();
    own.via(0, "clk", "", "via1", Some("s1"));
    own.via(2000, "clk", "", "via1", None);
    own.head(4000, "clk", "", "pmos.clk.gate.0");
    let (_, all) = advised(Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own)]),
            placements: vec![],
            authored: Authored::Stick(BTreeMap::from([(
                String::new(),
                vec![single(&["clk"], &["pmos.clk.gate.0", "s1"])],
            )])),
            netlist: netlist(&["clk"]),
        }],
        cuts: vec!["contact", "via1"],
    });
    let Some(Kind::Whole(w)) = &all[0].edit else {
        panic!("{all:?}");
    };
    assert_eq!(
        (w.dropped.clone(), w.dropped_heads.clone()),
        (vec!["s1".to_string()], vec!["pmos.clk.gate.0".to_string()])
    );
}

/// A procedural layout's cut that no via drew in subcell first states clk
/// whole in the parameters, which covers subcell second's via `landing`,
/// and its entry that names clk's vias in two drawings goes.
#[test]
fn advice_reaches_every_drawing_of_a_procedural_layout() {
    let (mut own, mut first, mut second) =
        (Drawing::default(), Drawing::default(), Drawing::default());
    own.via(0, "clk", "", "via1", Some("landing2"));
    first.via(2000, "clk", "first", "via1", None);
    second.via(4000, "clk", "second", "via1", Some("landing"));
    second.via(6000, "clk", "second", "via1", Some("tap"));
    let (_, all) = advised(Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own), ("first", first), ("second", second)]),
            placements: vec![],
            authored: Authored::Procedural(vec![single(&["clk"], &["landing2", "second/tap"])]),
            netlist: netlist(&["clk"]),
        }],
        cuts: vec!["via1"],
    });
    assert_eq!(
        whole_nets(&all),
        [("top".to_string(), vec!["clk".to_string()])]
    );
    assert!(alone_vias(&all).is_empty());
}

/// A procedural layout's vias stated alone by their `at` entries, path and
/// name, nested subcells' among them, which the parameters' split gives
/// each drawing.
#[test]
fn advice_names_a_procedural_via_by_its_path() {
    let (mut own, mut first, mut inner) =
        (Drawing::default(), Drawing::default(), Drawing::default());
    own.via(0, "clk", "", "via1", Some("top"));
    first.via(2000, "clk", "first", "via1", Some("landing"));
    inner.via(4000, "clk", "first/inner", "via1", Some("tail"));
    let (_, all) = advised(Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own), ("first", first), ("first/inner", inner)]),
            placements: vec![],
            authored: Authored::Procedural(vec![]),
            netlist: netlist(&["clk"]),
        }],
        cuts: vec!["via1"],
    });
    assert!(whole_nets(&all).is_empty());
    assert_eq!(alone_vias(&all), ["landing", "tail", "top"]);
}

/// A cut that no via drew on i1 states i1 whole with its mirror image i2
/// under the schematic's symmetry, which covers i2's via v2 and drops its
/// stated via v3, as `Layout.state` refuses one net of the two whole.
#[test]
fn advice_states_a_net_with_its_mirror_image() {
    let mut own = Drawing::default();
    own.via(0, "i1", "", "via1", None);
    own.via(2000, "i2", "", "via1", Some("v2"));
    own.via(4000, "i2", "", "via1", Some("v3"));
    let nmos = |name: &str, [d, g, s]: [&str; 3]| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(MosfetMessage {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            cell: "nfet_03v3".to_string(),
            device_class: "core".to_string(),
            polarity: circuit_rust_proto::ledare::Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 280,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let (_, all) = advised(Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own)]),
            placements: vec![],
            authored: Authored::Stick(BTreeMap::from([(
                String::new(),
                vec![single(&["i2"], &["v3"])],
            )])),
            netlist: Netlist {
                devices: vec![nmos("M1", ["o1", "i1", "t"]), nmos("M2", ["o2", "i2", "t"])],
                intents: vec![Intent {
                    kind: Some(intent::Kind::from(SymmetryPair {
                        a: "M1".to_string(),
                        b: "M2".to_string(),
                        ..Default::default()
                    })),
                    ..Default::default()
                }],
                ..netlist(&["i1", "i2", "o1", "o2", "t", "vss"])
            },
        }],
        cuts: vec!["via1"],
    });
    let Some(Kind::Whole(w)) = &all[0].edit else {
        panic!("{all:?}");
    };
    assert_eq!(w.nets, ["i1", "i2"]);
    assert_eq!(
        (w.mirrored.clone(), w.images.clone()),
        (vec!["i2".to_string()], vec!["i1".to_string()])
    );
    assert_eq!(w.dropped, ["v3"]);
}

/// A procedural layout's entry of two nets loses clk, which a cut that no
/// via drew states whole, and its via, and keeps data's waiver; two entries
/// of those nets and that reason, which the cell's records can't tell
/// apart, lose them alike, one going whole.
#[test]
fn advice_edits_a_procedural_entry_of_several_nets() {
    for entries in [
        vec![single(&["clk", "data"], &["clk_landing", "data_landing"])],
        vec![
            single(&["clk", "data"], &["clk_landing"]),
            single(&["clk", "data"], &["data_landing"]),
        ],
    ] {
        let mut own = Drawing::default();
        own.via(0, "clk", "", "via1", Some("clk_landing"));
        own.via(2000, "data", "", "via1", Some("data_landing"));
        own.via(4000, "clk", "", "via1", None);
        let (_, all) = advised(Scenario {
            cells: vec![CellSpec {
                name: "top".to_string(),
                drawings: drawings(vec![("", own)]),
                placements: vec![],
                authored: Authored::Procedural(entries),
                netlist: netlist(&["clk", "data"]),
            }],
            cuts: vec!["via1"],
        });
        let Some(Kind::Whole(w)) = &all[0].edit else {
            panic!("{all:?}");
        };
        assert_eq!(w.entries.len(), 1);
        assert_eq!(w.entries[0].remove_at, ["clk_landing"]);
    }
}

/// Two nets of one procedural entry, each with a cut that no via drew: both
/// go whole, and the entry loses both and goes, whichever of the two
/// statements' edits is made first.
#[test]
fn advice_edits_one_entry_for_two_nets_stated_whole() {
    let mut own = Drawing::default();
    own.via(0, "clk", "", "via1", Some("clk_landing"));
    own.via(2000, "data", "", "via1", Some("data_landing"));
    own.via(4000, "clk", "", "via1", None);
    own.via(6000, "data", "", "via1", None);
    let (_, all) = advised(Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own)]),
            placements: vec![],
            authored: Authored::Procedural(vec![single(
                &["clk", "data"],
                &["clk_landing", "data_landing"],
            )]),
            netlist: netlist(&["clk", "data"]),
        }],
        cuts: vec!["via1"],
    });
    assert_eq!(
        whole_nets(&all),
        [
            ("top".to_string(), vec!["clk".to_string()]),
            ("top".to_string(), vec!["data".to_string()])
        ]
    );
    for e in &all {
        let Some(Kind::Whole(w)) = &e.edit else {
            continue;
        };
        assert_eq!(w.entries.len(), 1);
        assert_eq!(w.entries[0].remove_nets, ["clk", "data"]);
        assert_eq!(w.entries[0].remove_at, ["clk_landing", "data_landing"]);
    }
}

/// A via that drew single cuts on two layers, `stack`, and another of one,
/// `other`: one edit states both alone, which both findings give, so that
/// the parameters name `stack` once.
#[test]
fn advice_names_a_via_of_several_findings_once() {
    let mut own = Drawing::default();
    own.via(0, "n", "", "via1", Some("stack"));
    own.via(0, "n", "", "via2", Some("stack"));
    own.via(2000, "n", "", "via1", Some("other"));
    let (found, all) = advised(Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own)]),
            placements: vec![],
            authored: Authored::Procedural(vec![]),
            netlist: netlist(&["n"]),
        }],
        cuts: vec!["via1", "via2"],
    });
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(alone_vias(&all), ["other", "stack"]);
}

/// Two placements of one layout: the parent's own cut beside the child's
/// cut that no via drew at X1 makes that connection two cuts there, so the
/// cut holds at X2 alone; the child's layout states g whole, once, which
/// covers its via `t` at both, and no edit states `t` alone.
#[test]
fn advice_decides_two_placements_of_one_layout_once() {
    let mut child = Drawing::default();
    child.via(0, "g", "", "via1", Some("t"));
    child.via(2000, "g", "", "via1", None);
    // The parent's cut on the child's pads at X1, beside the child's own.
    let mut parent = Drawing::default();
    parent
        .shapes
        .push(shape("via1", rect(2600, 100, 2860, 360), "clk"));
    let (_, all) = advised(Scenario {
        cells: vec![
            CellSpec {
                name: "top".to_string(),
                drawings: drawings(vec![("", parent)]),
                placements: vec![placed("X1", "half", 0), placed("X2", "half", 20_000)],
                authored: Authored::Stick(BTreeMap::new()),
                netlist: Netlist {
                    instances: vec![
                        instance("X1", "half", &[("g", "clk")]),
                        instance("X2", "half", &[("g", "clk")]),
                    ],
                    ..netlist(&["clk"])
                },
            },
            CellSpec {
                name: "half".to_string(),
                drawings: drawings(vec![("", child)]),
                placements: vec![],
                authored: Authored::Stick(BTreeMap::new()),
                netlist: netlist(&["g"]),
            },
        ],
        cuts: vec!["via1"],
    });
    assert_eq!(
        whole_nets(&all),
        [("half".to_string(), vec!["g".to_string()])]
    );
    assert!(alone_vias(&all).is_empty());
}

/// A statement's via whose net the cell records no cut of, beside a net
/// stated whole and one not: a conflict in words, with its rule, which
/// prescribes nothing of that statement.
#[test]
fn advice_notes_a_conflict_it_can_t_decide() {
    let mut own = Drawing::default();
    own.via(0, "clk", "", "via1", None);
    let scenario = Scenario {
        cells: vec![CellSpec {
            name: "top".to_string(),
            drawings: drawings(vec![("", own)]),
            placements: vec![],
            authored: Authored::Stick(BTreeMap::from([(
                String::new(),
                vec![single(&["clk", "data"], &["x"])],
            )])),
            netlist: netlist(&["clk", "data"]),
        }],
        cuts: vec!["via1"],
    };
    let (found, _) = checked(&scenario);
    let words: Vec<&str> = found[0]
        .edits
        .iter()
        .filter_map(|e| match &e.edit {
            Some(Kind::Conflict(c)) => Some(c.words.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(words.len(), 1, "{found:?}");
    assert!(
        words[0].contains("`x`")
            && words[0].contains("`single_cuts` refuses a net stated both whole and at its vias"),
        "{}",
        words[0]
    );
}
