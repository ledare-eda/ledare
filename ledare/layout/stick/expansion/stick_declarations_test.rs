// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs `stick_declarations` on diagrams with subcells (stick_format.md,
//! "Subcells"), as a block's diagram in its variant on gf180mcuD:
//!
//! - without a directory for its subcells, as today's build gives none, it
//!   exits 1 at each `def`, as subcells aren't drawn yet, and writes nothing;
//! - with one, `--subcells` and `--source`, it writes each called subcell's
//!   `level_<k>/<def>/`, its derived source, declarations, statements and
//!   part, and the block's own declarations from its derived source;
//! - an edit of one subcell, which inserts lines above every scope, leaves
//!   the other subcell's outputs and the block's byte for byte as they were,
//!   an edit of the block's own layout alone, a track that joins a subcell's
//!   port renamed and a line added, leaves every subcell's so, and an edit of
//!   the notes alone leaves every output so;
//! - a subcell whose call a `when` drops has no directory;
//! - a subcell inside a subcell is refused at its call by name where the
//!   block's `--subcell-depth` is too small, naming the depth that it
//!   needs, and written at its level where it isn't, its caller's marker
//!   naming it, its caller owning what it owns, its own outputs the same
//!   bytes as at level 1; a depth of 0 doesn't read;
//! - the block's own derived source is named `layout` where it isn't the
//!   diagram itself, in its declarations' sources, in what is refused of
//!   it, which quotes its line, and in its file's name in `--source`, by
//!   which `stick_check` and `stick_expand` name it: the block's own layout
//!   of two frames that nothing aligns, under a note of the file's, is
//!   refused at a line of `layout`, never at the diagram's line of that
//!   number;
//! - a subcell of passives that its rows turn, of the front end's check
//!   block `rc`, writes the part that owns its devices and its rows'
//!   declarations with both turns, which a parent that places it composes
//!   (proposals/done/stick_hierarchy.md, Phase 2);
//! - a directory that an earlier run wrote is refused before anything is
//!   written where it holds what this run doesn't write: the block's own
//!   derived source under the diagram's name, once a note names it
//!   `layout`, or a subcell's directory that this run's layout doesn't
//!   call; a run of the same text rewrites it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::Message;
use placement_rust_proto::ledare::rows::Declarations;
use placement_rust_proto::ledare::rows::declared_row::Row;
use stick_frontend::Part;

const PARAMETERS: &str = "ledare.stick_expansion_test.ExpansionTestParameters";

/// A diagram of two subcells, of fixtures/ota_circuit.txtpb, which it draws
/// whole: `tail_source`, M0, which pins tail, bias and vss, and `load`, M3
/// and M4, which pins outn, outp and vdd; the block's layout draws M1 and M2
/// and joins its tail to `tail_source`'s pin. `top` stands at the file's top,
/// `load_extra` among `load`'s statements, and `call` is the row of cells
/// that calls `load`, and any rows of the block's after it, `loads` and
/// those labelled `own` in its frame's ends.
fn diagram(top: &str, load_extra: &str, load_note: &str, call: &str) -> String {
    let has_own = call.contains("own :=");
    let (ends, own_top, own_out, iface_ports) = if has_own {
        (
            "top_own, own, ",
            "                top_own := rail(net(\"vdd\"), contacts(own), when = not apart),\n",
            "                t_out_own := track(\n                    w_outn_own := wire(net(\"outn\"), contacts(own)),\n                    w_outp_own := wire(net(\"outp\"), contacts(own)),\n                    when = not apart,\n                ),\n",
            "            expose(port(\"vdd\"), contact_set(loads, net(\"vdd\")), when = apart),\n            expose(port(\"outn\"), contact_set(loads, net(\"outn\")), when = apart),\n            expose(port(\"outp\"), contact_set(loads, net(\"outp\")), when = apart),\n            expose(port(\"vdd\"), top_own, when = not apart),\n            expose(port(\"outn\"), w_outn_own, when = not apart),\n            expose(port(\"outp\"), w_outp_own, when = not apart),\n",
        )
    } else {
        (
            "",
            "",
            "",
            "            expose(port(\"vdd\"), contact_set(loads, net(\"vdd\"))),\n            expose(port(\"outn\"), contact_set(loads, net(\"outn\"))),\n            expose(port(\"outp\"), contact_set(loads, net(\"outp\"))),\n",
        )
    };
    format!(
        "{top}def tail_source():
    \"\"\"M0, whose drain, tail, crosses the cut to the pair.\"\"\"
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(row_t, bottom),
                    tail_col := column(net(\"tail\"), to = \"top\"),
                    bias_col := column(net(\"bias\"), to = \"bottom\"),
                    right_end(row_t, bottom),
                ],
                rows = [
                    t_tail := track(wire(net(\"tail\"), among(contacts(row_t), tail_col))),
                    row_t := row(\"M0\", sd = \"up\"),
                    t_bias := track(wire(net(\"bias\"), among(gate(row_t), bias_col))),
                    bottom := rail(net(\"vss\"), contacts(row_t)),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net(\"tail\"), edge_part(tail_col, \"top\")),
                expose(net(\"bias\"), edge_part(bias_col, \"bottom\")),
                expose(net(\"vss\"), bottom),
            ],
        ),
    )


def load():
    \"\"\"{load_note}\"\"\"
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(top, row_m),
                    outn_col := column(net(\"outn\"), to = \"top\"),
                    outp_col := column(net(\"outp\"), to = \"top\"),
                    right_end(top, row_m),
                ],
                rows = [
                    top := rail(net(\"vdd\"), contacts(row_m)),
                    row_m := row(\"M3 | M4\", sd = \"down\"),
                    t := track(
                        wire(net(\"outn\"), among(contacts(row_m), outn_col)),
                        wire(net(\"outp\"), among(contacts(row_m), outp_col)),
                    ),
                ],
            ),
        ],{load_extra}
        interface = interface(
            exports = [
                expose(net(\"vdd\"), top),
                expose(net(\"outn\"), edge_part(outn_col, \"top\")),
                expose(net(\"outp\"), edge_part(outp_col, \"top\")),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(loads, {ends}sources, pair),
                right_end(loads, {ends}sources, pair),
            ],
            rows = [
{own_top}                {call},
{own_out}                sources := cell(tail_source()),
                t_tail := track(wire(net(\"tail\"), contacts(sources), contacts(pair))),
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_in := track(
                    w_inp := wire(net(\"inp\"), gate(left(pair)), to = \"left\"),
                    w_inn := wire(net(\"inn\"), gate(right(pair)), to = \"right\"),
                ),
            ],
        ),
    ],
    interface = interface(
        exports = [
{iface_ports}            expose(port(\"bias\"), contact_set(sources, net(\"bias\"))),
            expose(port(\"vss\"), contact_set(sources, net(\"vss\"))),
            expose(port(\"inp\"), edge_part(w_inp, \"left\")),
            expose(port(\"inn\"), edge_part(w_inn, \"right\")),
        ],
    ),
)
"
    )
}

/// A diagram of one subcell, of the front end's check block `rc`, which it
/// draws whole: `network`, C1 turned a quarter and R1 laid across, which
/// pins outp and vss, its own mid joined to a column that stands
/// unordered against R1's row.
const PASSIVES: &str = "def network():
    \"\"\"C1 and R1, turned.\"\"\"
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(cc, chain, body),
                    right_end(cc, chain, body),
                    mid_col := column(net(\"mid\"), unordered = [chain]),
                ],
                rows = [
                    cc := capacitors(\"C1\", contacts = \"left\", turned = {part(\"C1\"): 90}),
                    chain := resistors(\"R1\", body := rail(net(\"vss\")), tap = \"down\", turned = {part(\"R1\"): 270}),
                ],
                straps = [
                    s_outp := strap(
                        net(\"outp\"),
                        contacts(cc),
                        contacts(chain),
                        layer = \"m5\",
                    ),
                    strap(net(\"mid\"), in_order(contacts(chain), mid_col)),
                    s_vss := strap(net(\"vss\"), contacts(cc)),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net(\"outp\"), s_outp),
                expose(net(\"vss\"), s_vss),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(net_row),
                right_end(net_row),
            ],
            rows = [
                net_row := cell(network()),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"outp\"), contact_set(net_row, net(\"outp\"))),
            expose(port(\"vss\"), contact_set(net_row, net(\"vss\"))),
        ],
    ),
)
";

/// The block's own layout of two frames side by side, which nothing aligns
/// (declarations_tests.rs, `frames_side_by_side_need_an_alignment`), under a
/// note of the file's, which its derived source leaves out, so that its
/// lines are two above the file's.
const UNALIGNED: &str =
    "\"\"\"A note of the file's, which the block's derived source leaves out.\"\"\"

layout(
    frames = [
        frame(
            columns = [
                left_end(pair, bottom),
                bias_col := column(net(\"bias\"), to = [\"top\", \"bottom\"]),
                right_end(pair, bottom),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_in := track(
                    w_inp := wire(net(\"inp\"), gate(left(pair)), to = \"left\"),
                    w_inn := wire(net(\"inn\"), gate(right(pair)), to = \"right\"),
                ),
                bottom := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(top, load),
                right_end(top, load),
            ],
            rows = [
                top := rail(net(\"vdd\"), contacts(load)),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_out := track(
                    w_outn := wire(net(\"outn\"), contacts(load)),
                    w_outp := wire(net(\"outp\"), contacts(load)),
                ),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"bias\"), bias_col),
            expose(port(\"inp\"), edge_part(w_inp, \"left\")),
            expose(port(\"inn\"), edge_part(w_inn, \"right\")),
            expose(port(\"vss\"), bottom),
            expose(port(\"vdd\"), top),
            expose(port(\"outn\"), w_outn),
            expose(port(\"outp\"), w_outp),
        ],
    ),
)
";

const LOAD_NOTE: &str = "The load, which pins what crosses its cut.";
const CALL: &str = "loads := cell(load())";

/// A subcell that places `load` alone and passes its pins through, which
/// the block's layout calls in `load`'s place, so that `load` stands at
/// level 2.
const UPPER: &str = "def upper():
    \"\"\"The load, placed apart.\"\"\"
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(loads),
                    right_end(loads),
                ],
                rows = [
                    loads := cell(load()),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net(\"vdd\"), contact_set(loads, net(\"vdd\"))),
                expose(net(\"outn\"), contact_set(loads, net(\"outn\"))),
                expose(net(\"outp\"), contact_set(loads, net(\"outp\"))),
            ],
        ),
    )


";

/// The test's inputs.
struct Inputs {
    program: String,
    descriptors: String,
    pdk_descriptors: String,
    variant: String,
    work: PathBuf,
}

/// What a run gives: its exit code, what it printed, and each file that it
/// wrote under its directory, by its path there.
struct Ran {
    code: Option<i32>,
    printed: String,
    files: BTreeMap<String, Vec<u8>>,
}

impl Inputs {
    /// `stick_declarations` on `text`, in a directory of its own named
    /// `name`, with `flags` after the common ones.
    fn run(&self, name: &str, text: &str, flags: &[String]) -> Ran {
        let dir = self.work.join(name);
        std::fs::create_dir_all(&dir).expect("the run's directory");
        let diagram = dir.join("block.stk");
        std::fs::write(&diagram, text).expect("the diagram");
        let out = Command::new(&self.program)
            .arg(format!("--diagram={}", diagram.display()))
            .arg(format!("--descriptors={}", self.descriptors))
            .arg(format!("--message={PARAMETERS}"))
            .arg("--pdks=gf180mcuD")
            .arg(format!("--pdk-descriptors={}", self.pdk_descriptors))
            .arg(&self.variant)
            .arg(format!(
                "--output={}",
                dir.join("declarations.binpb").display()
            ))
            .arg(format!(
                "--statements={}",
                dir.join("statements.binpb").display()
            ))
            .args(
                flags
                    .iter()
                    .map(|f| f.replace("{dir}", &dir.display().to_string())),
            )
            .output()
            .expect("stick_declarations runs");
        let mut files = BTreeMap::new();
        collect(&dir, &dir, &mut files);
        files.remove("block.stk");
        Ran {
            code: out.status.code(),
            printed: format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
            files,
        }
    }
}

/// Each file under `at`, by its path from `root`, and its bytes.
fn collect(root: &Path, at: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(at).expect("a directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            collect(root, &path, files);
        } else {
            let name = path.strip_prefix(root).unwrap().display().to_string();
            files.insert(name, std::fs::read(&path).expect("a file"));
        }
    }
}

/// The flags that give a directory for the subcells and the block's
/// derived source.
fn subcells() -> Vec<String> {
    vec![
        "--subcells={dir}/subcells".to_string(),
        "--source={dir}/source".to_string(),
    ]
}

/// What a run wrote of the subcell `name`, or of the block where `None`.
fn of(ran: &Ran, name: Option<&str>) -> BTreeMap<String, Vec<u8>> {
    ran.files
        .iter()
        .filter(|(path, _)| match name {
            Some(name) => path.starts_with(&format!("subcells/level_1/{name}/")),
            None => !path.starts_with("subcells/"),
        })
        .map(|(path, bytes)| (path.clone(), bytes.clone()))
        .collect()
}

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let file = |flag: &str| {
        let path = std::env::args()
            .find_map(|arg| arg.strip_prefix(&format!("{flag}=")).map(String::from))
            .unwrap_or_else(|| panic!("{flag} is required"));
        runfiles
            .rlocation(&path)
            .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
            .to_string_lossy()
            .into_owned()
    };
    let inputs = Inputs {
        program: file("--stick_declarations"),
        descriptors: file("--descriptors"),
        pdk_descriptors: file("--pdk-descriptors"),
        variant: format!(
            "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
            file("--parameters"),
            file("--ota_circuit"),
            file("--images"),
            file("--pdk")
        ),
        work: PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR")),
    };
    passives(&Inputs {
        program: inputs.program.clone(),
        descriptors: inputs.descriptors.clone(),
        pdk_descriptors: inputs.pdk_descriptors.clone(),
        variant: format!(
            "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
            file("--parameters"),
            file("--rc_circuit"),
            file("--empty_images"),
            file("--pdk")
        ),
        work: inputs.work.clone(),
    });
    let base = diagram("", "", LOAD_NOTE, CALL);
    let unpinned_text = std::fs::read_to_string(file("--contacts")).expect("the contacts fixture");
    let contacts = "# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

layout(
    interface = interface(
        exports = [
            expose(port(\"bias\"), bias_col),
            expose(port(\"vdd\"), top),
            expose(port(\"inp\"), edge_part(w_inp, \"left\")),
            expose(port(\"inn\"), edge_part(w_inn, \"right\")),
            expose(port(\"outn\"), w_outn),
            expose(port(\"outp\"), w_outp),
            expose(port(\"vss\"), ground),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(top, pair, tail, ground),
                bias_col := column(net(\"bias\"), to = [\"top\", \"bottom\"]),
                right_end(top, pair, tail, ground),
            ],
            rows = [
                top := rail(net(\"vdd\")),
                t_in := track(
                    w_inp := wire(net(\"inp\"), gate(pair), to = \"left\"),
                    w_inn := wire(net(\"inn\"), gate(pair), to = \"right\"),
                ),
                pair := row(\"M1 M2\", sd = \"down\"),
                t_outn := track(w_outn := wire(net(\"outn\"), contacts(pair))),
                t_outp := track(w_outp := wire(net(\"outp\"), contacts(pair), layer = \"m3\")),
                t_tail := track(wire(net(\"tail\"), contacts(pair), contacts(tail))),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
)
"
    .to_string();

    // Without a directory for its subcells, as today's build: refused at
    // each `def`, and nothing written.
    let refused = inputs.run("refused", &base, &[]);
    assert_eq!(refused.code, Some(1), "{}", refused.printed);
    assert!(
        refused.printed.contains(
            "block.stk:1:5: the subcell `tail_source`: subcells aren't drawn yet, so a block's \
             build stops at a diagram that has one; `stick_check` reads and checks it"
        ),
        "{}",
        refused.printed
    );
    assert!(refused.files.is_empty(), "it writes nothing");

    // With one: each called subcell's directory, and the block's own.
    let ran = inputs.run("base", &base, &subcells());
    assert_eq!(ran.code, Some(0), "{}", ran.printed);
    let names: Vec<&str> = ran.files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "declarations.binpb",
            "source/layout",
            "statements.binpb",
            "subcells/level_1/load/declarations.binpb",
            "subcells/level_1/load/part.binpb",
            "subcells/level_1/load/rows_statements.binpb",
            "subcells/level_1/load/source.stk",
            "subcells/level_1/tail_source/declarations.binpb",
            "subcells/level_1/tail_source/part.binpb",
            "subcells/level_1/tail_source/rows_statements.binpb",
            "subcells/level_1/tail_source/source.stk",
        ]
    );
    // Each part, a cut of the block's circuit: tail crosses the cut of
    // `tail_source`, as M1 and M2 join it; outn and outp cross `load`'s,
    // as M1, M2 and others that it doesn't own join them; and vdd, bias
    // and vss, ports of the block. `load`'s one frame has a row with a `|`.
    let part = |name: &str| {
        Part::decode(&ran.files[&format!("subcells/level_1/{name}/part.binpb")]).unwrap()
    };
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(
        part("tail_source"),
        Part {
            name: "tail_source".into(),
            devices: strings(&["M0"]),
            instances: Vec::new(),
            subcells: Vec::new(),
            ports: strings(&["bias", "tail", "vss"]),
            axis: false,
            units: Vec::new(),
            pictured: Vec::new(),
            top_to_bottom: false,
            top_to_bottom_devices: Vec::new(),
            left_to_right_devices: Vec::new(),
        }
    );
    assert_eq!(
        part("load"),
        Part {
            name: "load".into(),
            devices: strings(&["M3", "M4"]),
            instances: Vec::new(),
            subcells: Vec::new(),
            ports: strings(&["outn", "outp", "vdd"]),
            axis: true,
            units: Vec::new(),
            pictured: Vec::new(),
            top_to_bottom: false,
            top_to_bottom_devices: Vec::new(),
            left_to_right_devices: Vec::new(),
        }
    );
    // A derived source is its scope printed apart, without notes, whose
    // lines its declarations' sources name, after the subcell.
    let source = |name: &str| {
        String::from_utf8(ran.files[&format!("subcells/level_1/{name}/source.stk")].clone())
            .unwrap()
    };
    assert!(
        source("load").starts_with("layout(\n"),
        "{}",
        source("load")
    );
    assert!(!source("load").contains("\"\"\""), "{}", source("load"));
    let load_src = source("load");
    let row_m_line = load_src
        .lines()
        .position(|line| line.contains("row_m := row("))
        .expect("row_m in derived load source")
        + 1;
    let declarations =
        String::from_utf8_lossy(&ran.files["subcells/level_1/load/declarations.binpb"])
            .into_owned();
    assert!(
        declarations.contains(&format!("load:{row_m_line}")),
        "{declarations:?}\n{load_src}"
    );
    let block = String::from_utf8(ran.files["source/layout"].clone()).unwrap();
    assert!(block.contains("loads := cell(load()),"), "{block}");
    assert!(!block.contains("def "), "{block}");
    // Its declarations' sources name it `layout`, as it isn't the diagram,
    // and its file has that name, by which `stick_check` and `stick_expand`
    // name it.
    let own = String::from_utf8_lossy(&ran.files["declarations.binpb"]).into_owned();
    assert!(own.contains("layout:"), "{own:?}");
    assert!(!own.contains("block.stk"), "{own:?}");

    // An edit of `load` alone, a top-level formula that it reads and a
    // statement that reads it, lines above every scope: `tail_source`'s
    // outputs and the block's are as they were, and `load`'s source isn't.
    let edited = inputs.run(
        "edited",
        &diagram(
            "spare = 1\n\n\n",
            "\n        statements = [\n            require(spare > 0, why = \"a spare\"),\n        ],",
            LOAD_NOTE,
            CALL,
        ),
        &subcells(),
    );
    assert_eq!(edited.code, Some(0), "{}", edited.printed);
    for name in [Some("tail_source"), None] {
        assert!(
            of(&edited, name) == of(&ran, name),
            "{name:?} changed with load's edit"
        );
    }
    assert_ne!(of(&edited, Some("load")), of(&ran, Some("load")));

    // A parent-only edit: the block's own track that joins tail across
    // `tail_source`'s cut renamed, and a line added to the block's layout.
    // Every subcell's outputs, the inputs of its own steps, its part among
    // them, are as they were, as nothing of a subcell's names the parent's
    // things or their places (routing.md, "A part names nothing of the
    // drawings outside its cut, ...").
    let parent_only = base
        .replace(
            "t_tail := track(wire(net(\"tail\"), contacts(sources),",
            "t_joined := track(wire(net(\"tail\"), contacts(sources),",
        )
        .replace("\nlayout(\n    frames = [", "\nlayout(\n\n    frames = [");
    assert_ne!(parent_only, base);
    assert_eq!(parent_only.matches("t_joined").count(), 1);
    let renamed = inputs.run("parent_only", &parent_only, &subcells());
    assert_eq!(renamed.code, Some(0), "{}", renamed.printed);
    for name in ["tail_source", "load"] {
        assert!(
            of(&renamed, Some(name)) == of(&ran, Some(name)),
            "{name} changed with the parent's edit"
        );
    }
    assert_ne!(of(&renamed, None), of(&ran, None));

    // An edit of the notes alone, the file's and `load`'s: every output is
    // as it was.
    let noted = inputs.run(
        "noted",
        &diagram(
            "\"\"\"A note of the file's, which no derived source holds.\"\"\"\n\n",
            "",
            "Another note of the load's.",
            CALL,
        ),
        &subcells(),
    );
    assert_eq!(noted.code, Some(0), "{}", noted.printed);
    assert!(noted.files == ran.files, "a note's edit changed an output");

    // A call that a `when` drops: no directory for its subcell, and the
    // block's layout keeps its call in its derived source, as it draws M3
    // and M4 itself.
    let dropped = inputs.run(
        "dropped",
        &diagram(
            "apart = p().count > 99\n\n\n",
            "",
            LOAD_NOTE,
            "loads := cell(load(), when = apart),\n                own := row(\"M3 | M4\", sd = \"down\", when = not apart)",
        ),
        &subcells(),
    );
    assert_eq!(dropped.code, Some(0), "{}", dropped.printed);
    assert!(of(&dropped, Some("load")).is_empty(), "load isn't drawn");
    assert!(!of(&dropped, Some("tail_source")).is_empty());

    // The block's own layout refused at its declarations: what is refused
    // names `layout` and a line of it, which it quotes, the file's own line
    // of that number another.
    let unaligned = inputs.run(
        "unaligned",
        UNALIGNED,
        &[
            "--subcells={dir}/subcells".to_string(),
            "--source={dir}/source".to_string(),
        ],
    );
    assert_eq!(unaligned.code, Some(1), "{}", unaligned.printed);
    let printed: Vec<&str> = unaligned.printed.lines().collect();
    let at = printed
        .iter()
        .position(|l| l.contains("frames side by side"))
        .unwrap_or_else(|| panic!("{}", unaligned.printed));
    let cited = printed[at];
    assert!(cited.starts_with("layout:"), "{}", unaligned.printed);
    assert!(
        !unaligned.printed.contains("block.stk:"),
        "{}",
        unaligned.printed
    );
    let line: usize = cited.split(':').nth(1).unwrap().parse().unwrap();
    let quoted = printed[at + 1];
    let file: Vec<&str> = UNALIGNED.lines().collect();
    assert!(file.contains(&quoted), "{quoted:?} is no line of the file");
    assert_ne!(file[line - 1], quoted, "the file's own line {line}");

    // A subcell inside a subcell: `load` placed by `upper`, which the
    // block's layout calls. At the block's depth of 1, the call that nests
    // it is refused by name, naming the depth that the block needs, and
    // nothing is written.
    let nested = base.replacen(CALL, "loads := cell(upper())", 1).replacen(
        "def load():",
        &format!("{UPPER}def load():"),
        1,
    );
    let shallow = inputs.run("shallow", &nested, &subcells());
    assert_eq!(shallow.code, Some(1), "{}", shallow.printed);
    assert!(
        shallow.printed.contains(
            "`load()` is called from the subcell `upper`, at level 2 of the block's subcells, \
             but the block's `subcell_depth` is 1, the levels that its build draws: nesting 2 \
             levels deep needs `subcell_depth = 2` on the block (`ledare_block`)"
        ),
        "{}",
        shallow.printed
    );
    assert!(shallow.files.is_empty(), "it writes nothing");
    // At a depth of 2, each subcell at its level, `upper`'s callee named by
    // its marker and standing at the level below, `upper` owning what
    // `load` owns, and both pinning the nets that cross their cuts.
    let deep = inputs.run(
        "deep",
        &nested,
        &[subcells(), vec!["--subcell-depth=2".to_string()]].concat(),
    );
    assert_eq!(deep.code, Some(0), "{}", deep.printed);
    let names: Vec<&str> = deep
        .files
        .keys()
        .map(String::as_str)
        .filter(|n| n.starts_with("subcells/"))
        .collect();
    assert_eq!(
        names,
        [
            "subcells/level_1/tail_source/declarations.binpb",
            "subcells/level_1/tail_source/part.binpb",
            "subcells/level_1/tail_source/rows_statements.binpb",
            "subcells/level_1/tail_source/source.stk",
            "subcells/level_1/upper/call.load",
            "subcells/level_1/upper/declarations.binpb",
            "subcells/level_1/upper/part.binpb",
            "subcells/level_1/upper/rows_statements.binpb",
            "subcells/level_1/upper/source.stk",
            "subcells/level_2/load/declarations.binpb",
            "subcells/level_2/load/part.binpb",
            "subcells/level_2/load/rows_statements.binpb",
            "subcells/level_2/load/source.stk",
        ]
    );
    let at = |path: &str| Part::decode(&deep.files[path]).unwrap();
    assert_eq!(
        at("subcells/level_1/upper/part.binpb"),
        Part {
            name: "upper".into(),
            devices: strings(&["M3", "M4"]),
            instances: Vec::new(),
            subcells: strings(&["load"]),
            ports: strings(&["outn", "outp", "vdd"]),
            axis: true,
            units: Vec::new(),
            pictured: Vec::new(),
            top_to_bottom: false,
            top_to_bottom_devices: Vec::new(),
            left_to_right_devices: Vec::new(),
        }
    );
    assert_eq!(at("subcells/level_2/load/part.binpb"), part("load"));
    // `load`'s outputs are its own, byte for byte, at whichever level it
    // stands; `upper`'s derived source keeps its call.
    for file in ["declarations.binpb", "rows_statements.binpb", "source.stk"] {
        assert!(
            deep.files[&format!("subcells/level_2/load/{file}")]
                == ran.files[&format!("subcells/level_1/load/{file}")],
            "load's {file} changed with its level"
        );
    }
    let upper = String::from_utf8(deep.files["subcells/level_1/upper/source.stk"].clone()).unwrap();
    assert!(upper.contains("loads := cell(load()),"), "{upper}");
    // A depth that is no number of levels.
    let none = inputs.run("none", &base, &["--subcell-depth=0".to_string()]);
    assert_eq!(none.code, Some(2), "{}", none.printed);
    assert!(
        none.printed
            .contains("--subcell-depth=0: not a number of levels, 1 or more"),
        "{}",
        none.printed
    );

    // A directory reused across runs. fixtures/contacts.stk, its own derived
    // source byte for byte, is written under the diagram's name, and so
    // again by a run of the same text. The same text under a note, whose own
    // derived source is `layout`, is refused before it writes anything,
    // naming the earlier run's file, which a step after would read as this
    // run's.
    let first = inputs.run("reused", &contacts, &subcells());
    assert_eq!(first.code, Some(0), "{}", first.printed);
    assert!(
        first.files.contains_key("source/block.stk"),
        "{:?}",
        first.files.keys()
    );
    assert_eq!(first.files["source/block.stk"], contacts.as_bytes());
    let again = inputs.run("reused", &contacts, &subcells());
    assert_eq!(again.code, Some(0), "{}", again.printed);
    assert!(
        again.files == first.files,
        "a rerun of the same text changed an output"
    );
    let (header, body) = contacts.split_once("\n\n").expect("the SPDX notice");
    let noted = inputs.run(
        "reused",
        &format!("{header}\n\n\"\"\"A note of the file's.\"\"\"\n\n{body}"),
        &subcells(),
    );
    assert_eq!(noted.code, Some(2), "{}", noted.printed);
    assert!(
        noted
            .printed
            .contains("reused/source/block.stk: written by no step of this run"),
        "{}",
        noted.printed
    );
    assert!(noted.files == first.files, "a refused run wrote");

    // An unpinned diagram is refused without `--allow-unpinned-ports` before
    // lowering, and passes with `--allow-unpinned-ports`.
    let unpinned = inputs.run("unpinned", &unpinned_text, &[]);
    assert_eq!(unpinned.code, Some(1), "{}", unpinned.printed);
    assert!(
        unpinned.printed.contains(
            "the ports \"inp\", \"inn\", \"outp\", \"outn\", \"bias\", \"vdd\", \"vss\" have no pin"
        ),
        "{}",
        unpinned.printed
    );
    let allowed = inputs.run(
        "unpinned_allowed",
        &unpinned_text,
        &["--allow-unpinned-ports".to_string()],
    );
    assert_eq!(allowed.code, Some(0), "{}", allowed.printed);
}

/// The subcell of turned passives, `PASSIVES`: its part owns C1 and R1 and
/// pins outp and vss, the ports that cross its cut; its rows' declarations
/// turn C1 90 and R1 270, which a parent composes with its own turn of the
/// subcell's row; and the block's own declarations turn nothing.
fn passives(inputs: &Inputs) {
    let ran = inputs.run("passives", PASSIVES, &subcells());
    assert_eq!(ran.code, Some(0), "{}", ran.printed);
    let part = Part::decode(&ran.files["subcells/level_1/network/part.binpb"]).unwrap();
    assert_eq!(
        (
            part.devices.clone(),
            part.ports.clone(),
            part.instances.is_empty()
        ),
        (
            vec!["C1".to_string(), "R1".to_string()],
            vec!["outp".to_string(), "vss".to_string()],
            true
        ),
        "{part:?}"
    );
    let turns = |path: &str| -> Vec<(String, String, i64)> {
        let declarations =
            Declarations::decode_from_slice(&ran.files[path]).expect("the declarations decode");
        let mut found = Vec::new();
        for frame in &declarations.frames {
            for row in &frame.rows {
                let (kind, turned) = match &row.row {
                    Some(Row::Resistors(r)) => ("resistors", &r.turned),
                    Some(Row::Capacitors(c)) => ("capacitors", &c.turned),
                    Some(Row::Instances(i)) => ("cells", &i.turned),
                    _ => continue,
                };
                for turn in turned {
                    found.push((kind.to_string(), turn.instance.clone(), turn.degrees));
                }
            }
        }
        found
    };
    assert_eq!(
        turns("subcells/level_1/network/declarations.binpb"),
        vec![
            ("capacitors".to_string(), "C1".to_string(), 90),
            ("resistors".to_string(), "R1".to_string(), 270),
        ]
    );
    assert_eq!(turns("declarations.binpb"), Vec::new());

    // A directory reused across runs whose layout calls a subcell of
    // another name than an earlier run's, whose directory this run would
    // leave beside its own: refused before it writes anything.
    let before = inputs.run("renamed", PASSIVES, &subcells());
    assert_eq!(before.code, Some(0), "{}", before.printed);
    let renamed = inputs.run("renamed", &PASSIVES.replace("network", "web"), &subcells());
    assert_eq!(renamed.code, Some(2), "{}", renamed.printed);
    assert!(
        renamed
            .printed
            .contains("renamed/subcells/level_1/network: written by no step of this run"),
        "{}",
        renamed.printed
    );
    assert!(renamed.files == before.files, "a refused run wrote");
}
