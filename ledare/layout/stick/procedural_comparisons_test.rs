//! Holds a procedural layout's rows to a stick diagram's where both say the
//! same thing, as the two formats share their rows' words
//! (proposals/done/procedural_layouts.md, "The rows and their placement"): each
//! pair of procedural_comparisons/, `<case>.stk.star` and `<case>.stk`, on the
//! procedural layouts host's fixtures' circuit and parameters on each PDK.
//! The host's rows' declarations are Stick's expansion's, byte for byte,
//! but for each row's source, the script's line or the diagram's; and the
//! rows that the host placed are those that the rows' placement places of
//! Stick's declarations with the host's rows' statements. A keyword given
//! None, written or computed, is as if left out in both. A case named
//! `refused_*` is one that both take and the rows' placement refuses: the
//! host's error at `place_rows` is the placement's refusal of Stick's
//! declarations, in its words. And the statements that both state are the
//! same, byte for byte, as the `Expanded`s hold them, and the graph's
//! spacings, widths and same metals but for their names and labels, each
//! format's text of its statement (procedural_comparisons/statements.stk.star,
//! a width's layers as written among them), and the layers left open, each
//! statement's with its reason.
//!
//! A test of Ledare's in this package, which may see Stick's expansion,
//! where the host's package may not.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;
use graph_rust_proto::ledare::routing::{Distance, Graph, SameMetal, Spacing, Width};
use net_images_rust_proto::ledare::NetImages;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::Declarations;
use placement_rust_proto::ledare::rows::declared_row::Row;
use placement_rust_proto::ledare::rows::place_result;
use procedural_layout::{Inputs, run};
use statements_rust_proto::ledare::{Statement, statement};
use stick_frontend::{Facts, PdkLayers, Schema};

const PARAMETERS: &str = "ledare.procedural_layout_test.LayoutTestParameters";

/// Of each case that names things of the graph, each of the script's names
/// and the diagram's name of the same thing.
const SAME: &[(&str, &[(&str, &str)])] = &[(
    "gaps_and_pads.stk.star",
    &[
        ("outn_column", "outn_col/t_out-top"),
        ("outp_column", "outp_col/t_out-top"),
        ("bend", "bend@t_out"),
        ("outn_end", "outn_end"),
        ("outp_end", "outp_end"),
    ],
)];

/// `name`, of the script of the case `case`, as the diagram names it.
fn same(case: &str, name: &str) -> String {
    SAME.iter()
        .find(|(c, _)| *c == case)
        .and_then(|(_, names)| names.iter().find(|(own, _)| *own == name))
        .map_or(name, |(_, theirs)| theirs)
        .to_string()
}

/// `statements`, each `no_end_pads`' `at` named as `rename` names its vias
/// and sorted by those names, after checking that it was sorted by its
/// own, as each format writes it.
fn renamed(label: &str, statements: &[Statement], rename: impl Fn(&str) -> String) -> Vec<Vec<u8>> {
    statements
        .iter()
        .map(|s| {
            let mut s = s.clone();
            if let Some(statement::Kind::NoEndPads(r)) = &mut s.kind {
                assert!(r.at.is_sorted(), "{label}: `at` unsorted: {:?}", r.at);
                let mut at: Vec<String> = r.at.iter().map(|v| rename(v)).collect();
                at.sort();
                r.at = at;
            }
            s.encode_to_vec()
        })
        .collect()
}

/// `graph`'s distances without their names and labels, each item named as
/// `rename` names it.
fn distances(graph: Option<&Graph>, rename: impl Fn(&str) -> String) -> Vec<Distance> {
    let graph = graph.cloned().unwrap_or_default();
    graph
        .distances
        .into_iter()
        .map(|d| Distance {
            name: String::new(),
            label: String::new(),
            first: rename(&d.first),
            second: rename(&d.second),
            ..d
        })
        .collect()
}

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// `declarations`' bytes with no row's source, nor a gap's
/// (`StatedGap.source`), which a diagram's front end writes of its gap
/// statements' lines and the host doesn't.
fn without_sources(mut declarations: Declarations) -> Vec<u8> {
    for frame in &mut declarations.frames {
        for row in &mut frame.rows {
            match row.row.as_mut() {
                Some(Row::Transistors(r)) => r.source = None,
                Some(Row::Taps(r)) => r.source = None,
                Some(Row::Resistors(r)) => r.source = None,
                Some(Row::Capacitors(r)) => r.source = None,
                _ => {}
            }
        }
        for gap in &mut frame.gaps {
            gap.source.clear();
        }
    }
    for gap in &mut declarations.gaps {
        gap.source.clear();
    }
    declarations.encode_to_vec()
}

/// Each of `messages`' bytes.
fn messages_of<M: Message>(messages: &[M]) -> Vec<Vec<u8>> {
    messages.iter().map(Message::encode_to_vec).collect()
}

/// The spacings, widths and same metals of `graph`, without their names
/// and labels.
fn unnamed(graph: Option<&Graph>) -> (Vec<Spacing>, Vec<Width>, Vec<SameMetal>) {
    let graph = graph.cloned().unwrap_or_default();
    (
        (graph.spacings.into_iter())
            .map(|s| Spacing {
                name: String::new(),
                label: String::new(),
                ..s
            })
            .collect(),
        (graph.widths.into_iter())
            .map(|w| Width {
                name: String::new(),
                label: String::new(),
                ..w
            })
            .collect(),
        (graph.same_metals.into_iter())
            .map(|m| SameMetal {
                name: String::new(),
                ..m
            })
            .collect(),
    )
}

fn main() {
    let flag = |name: &str| -> Option<String> {
        std::env::args().find_map(|arg| arg.strip_prefix(&format!("{name}=")).map(String::from))
    };
    let descriptors = flag("--descriptors").expect("--descriptors");
    let parameters_path = flag("--parameters").expect("--parameters");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pdks: Vec<&str> = args
        .iter()
        .filter_map(|arg| arg.strip_prefix("--pdk="))
        .collect();
    let cases: Vec<&str> = args
        .iter()
        .filter(|arg| !arg.starts_with("--"))
        .map(String::as_str)
        .collect();
    assert!(!cases.is_empty(), "no case");
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let read = |path: &str| std::fs::read(runfile(&runfiles, path)).expect("a file");
    let pool = Arc::new(DescriptorPool::decode(&read(&descriptors)).expect("a descriptor set"));
    let mut parameters =
        DynamicMessage::new_by_name(pool.clone(), PARAMETERS).expect("the fixtures' message");
    parameters
        .merge(&read(&parameters_path))
        .expect("the fixtures' parameters");
    for pdk_flag in &pdks {
        let parts: Vec<&str> = pdk_flag.split(':').collect();
        let [name, descriptor, circuit] = parts[..] else {
            panic!("--pdk={pdk_flag}: not --pdk=<name>:<descriptor>:<circuit>");
        };
        let pdk = Pdk::decode_from_slice(&read(descriptor)).expect("a PDK's descriptor");
        let package = Package::decode_from_slice(&read(circuit)).expect("a circuit");
        let module = package
            .modules
            .iter()
            .find(|m| m.name == package.top)
            .expect("the top module");
        let layers = PdkLayers {
            layers: (pdk.layout.layers.iter().map(|l| l.name.clone()))
                .chain(pdk.layout.cuts.iter().map(|c| c.name.clone()))
                .collect(),
            metals: pdk.layout.metals.clone(),
            min_widths: (pdk.layout.layers.iter())
                .filter(|l| l.min_width_nm > 0)
                .map(|l| (l.name.clone(), l.min_width_nm))
                .collect(),
            min_spaces: (pdk.layout.layers.iter())
                .filter(|l| l.min_space_nm > 0)
                .map(|l| (l.name.clone(), l.min_space_nm))
                .collect(),
            grid: pdk.grid_nm,
            // The vias' pads, which only a strap on one terminal alone as
            // its pin reads, as no case here writes one.
            pads: Default::default(),
        };
        let facts = Facts::new(&package, &NetImages::default(), layers).expect("the facts");
        let process = stick_frontend::Pdk::new(name);
        let schema =
            Schema::new(&pool, PARAMETERS, std::slice::from_ref(&process)).expect("the schema");
        for case in &cases {
            let (script_path, diagram_path) = case.split_once(':').expect("a script and a diagram");
            let file = |path: &str| {
                Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .expect("a file's name")
                    .to_string()
            };
            let (script_name, diagram_name) = (file(script_path), file(diagram_path));
            let script = String::from_utf8(read(script_path)).expect("UTF-8");
            let diagram = String::from_utf8(read(diagram_path)).expect("UTF-8");
            let label = format!("{script_name} on {name}");
            let inputs = Inputs::new(
                &script_name,
                script.clone(),
                parameters.clone(),
                package.clone(),
                pdk.clone(),
            )
            .expect("the host's inputs");
            let found = run(&inputs);
            let document = stick_frontend::read(&diagram, &schema)
                .unwrap_or_else(|e| panic!("{diagram_name}: {e:?}"));
            let values = stick_frontend::evaluate(&document, &parameters, process.clone())
                .unwrap_or_else(|e| panic!("{diagram_name}: {e:?}"));
            let switches = stick_frontend::switches(&document, &parameters, process.clone());
            let variant = stick_frontend::resolve(&document, &switches, &values, &facts)
                .unwrap_or_else(|e| panic!("{diagram_name} on {name}: {e:?}"));
            let declared = stick_expansion::declarations(&variant, &diagram_name, &diagram)
                .unwrap_or_else(|e| panic!("{diagram_name} on {name}: {e:?}"));
            if script_name.starts_with("refused_") {
                let errors = found.expect_err("the host refuses the case");
                let request = rows_inputs::request(&pdk, &declared, module, &[]);
                let Some(place_result::Result::Problems(problems)) =
                    rows::messages::place(&request).result
                else {
                    panic!("{label}: the diagram's rows place");
                };
                let words = problems.failure.as_option().map(|f| f.words.clone());
                assert_eq!(
                    errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>(),
                    words.into_iter().collect::<Vec<_>>(),
                    "{label}: the host's refusal differs from the placement's of the diagram"
                );
                continue;
            }
            let outputs = found.unwrap_or_else(|errors| {
                let shown: String = errors
                    .iter()
                    .map(|e| e.render(&script_name, &script))
                    .collect();
                panic!("{label}: the host refuses what Stick takes:\n{shown}")
            });
            assert_eq!(
                without_sources(outputs.declarations.clone()),
                without_sources(declared.clone()),
                "{label}: the rows' declarations differ from the diagram's"
            );
            let stated: Vec<statements::Stated> = outputs
                .statements
                .statements
                .iter()
                .map(|s| statements::from_message(s).expect("a statement"))
                .collect();
            let request = rows_inputs::request(&pdk, &declared, module, &stated);
            let Some(place_result::Result::Placed(placed)) = rows::messages::place(&request).result
            else {
                panic!("{label}: the diagram's rows don't place");
            };
            assert!(
                Some(&outputs.rows) == placed.rows.as_option(),
                "{label}: the rows placed differ from the diagram's"
            );
            // The statements that both state, byte for byte, and the
            // graph's spacings, widths and same metals but for their names
            // and labels, each format's text of its statement.
            let expanded = stick_expansion::expand(&variant, &outputs.rows, &facts)
                .unwrap_or_else(|e| panic!("{diagram_name} on {name}: {e:?}"));
            let theirs = |name: &str| name.to_string();
            let ours = |name: &str| same(&script_name, name);
            assert_eq!(
                renamed(&label, &outputs.expanded.statements, ours),
                renamed(&label, &expanded.statements, theirs),
                "{label}: the layout's statements differ from the diagram's"
            );
            assert_eq!(
                distances(outputs.expanded.graph.as_option(), ours),
                distances(expanded.graph.as_option(), theirs),
                "{label}: the graph's distances differ from the diagram's"
            );
            assert_eq!(
                messages_of(&outputs.expanded.open_layers),
                messages_of(&expanded.open_layers),
                "{label}: the layers left open differ from the diagram's"
            );
            let (host, stick) = (
                unnamed(outputs.expanded.graph.as_option()),
                unnamed(expanded.graph.as_option()),
            );
            assert_eq!(
                host, stick,
                "{label}: the graph's statements differ from the diagram's"
            );
            if script_name == "statements.stk.star" {
                // A width's layers as written, one repeated and out of order,
                // where `Design.width` writes them sorted, each once.
                assert_eq!(host.1[0].layers, ["m3", "m2", "m3"], "{label}");
            }
        }
    }
}
