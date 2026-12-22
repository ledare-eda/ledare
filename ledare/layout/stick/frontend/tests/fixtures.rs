// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the front end's tests share: the schema and the unset parameters of
//! stick_test.proto, the facts of small blocks, and a diagram's text read,
//! edited or resolved, or the messages of why it isn't.

use crate::*;

/// The tests' block's module, "blk", of `nets`, which a diagram's nets are
/// among.
pub(crate) fn schematic(nets: &[&str]) -> circuit_rust_proto::ledare::Module {
    use circuit_rust_proto::ledare::{Module, Netlist, module};
    Module {
        name: "blk".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|n| n.to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

pub(crate) fn schema() -> Schema {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("STICK_TEST_DESCRIPTORS").expect("STICK_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    let pool = DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap();
    let pdks = [Pdk::new("sky130A"), Pdk::new("gf180mcuD")];
    Schema::new(&pool, "ledare.stick_test.StickTestParameters", &pdks).unwrap()
}

/// A file of `formulas` and a layout of one frame whose statements are
/// `statements`.
pub(crate) fn file(formulas: &str, statements: &str) -> String {
    let blank = if formulas.is_empty() { "" } else { "\n" };
    format!(
        "{formulas}{blank}layout(
    frames = [
        frame(
            columns = [
                left_end(top),
                vss := column(\"vss\"),
                right_end(top),
            ],
            rows = [
                top := rail(\"vss\", vss),
            ],
        ),
    ],
    statements = [
{statements}    ],
)
"
    )
}

pub(crate) fn messages(text: &str) -> Vec<String> {
    match read(text, &schema()) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

/// The Debug text of `document` without its text ranges.
pub(crate) fn without_ranges(document: &Document) -> String {
    let text = format!("{document:?}");
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '@' && chars.peek().is_some_and(|c| c.is_ascii_digit()) {
            while chars
                .peek()
                .is_some_and(|c| c.is_ascii_digit() || *c == '.')
            {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub(crate) fn pool() -> std::sync::Arc<DescriptorPool> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("STICK_TEST_DESCRIPTORS").expect("STICK_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    std::sync::Arc::new(DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap())
}

/// The parameters message with no field set.
pub(crate) fn unset() -> DynamicMessage {
    DynamicMessage::new_by_name(pool(), "ledare.stick_test.StickTestParameters").unwrap()
}

/// The facts of a differential pair M1 and M2, mirrored, on a tail.
pub(crate) fn pair_facts() -> Facts {
    let nmos = |d: &str, g: &str| Device {
        kind: DeviceKind::Mosfet,
        terminals: [("d", d), ("g", g), ("s", "tail"), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    Facts {
        module: schematic(&["outn", "outp", "inp", "inn", "tail", "vss"]),
        devices: [
            ("M1".to_string(), nmos("outn", "inp")),
            ("M2".to_string(), nmos("outp", "inn")),
        ]
        .into(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3"].map(String::from).into(),
            metals: ["m1", "m2", "m3"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    }
}

/// The pair's facts with a MIM capacitor on each drain to vss, C1 on outn
/// and C2 on outp, the pairs' nets each other's images.
pub(crate) fn capped_facts() -> Facts {
    let mut facts = pair_facts();
    let cap = |a: &str| Device {
        kind: DeviceKind::Capacitor,
        terminals: [("a", a), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    facts.devices.insert("C1".to_string(), cap("outn"));
    facts.devices.insert("C2".to_string(), cap("outp"));
    facts.images = [
        ("outn", "outp"),
        ("outp", "outn"),
        ("inp", "inn"),
        ("inn", "inp"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .into();
    facts
}

/// The block of the row of cells' statements' tests: a comparator XC on
/// two arrays XP and XN, a symmetric pair, whose nets' images the schematic
/// gives; XA, with a port `a` and a pair `farp` and `farn` of its own; and XI,
/// which joins only nets that are no ports.
pub(crate) fn cells_facts() -> Facts {
    let instance = |pairs: &[(&str, &str)]| Device {
        kind: DeviceKind::Instance,
        terminals: pairs
            .iter()
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .collect(),
    };
    let devices = [
        (
            "XC",
            instance(&[
                ("clk", "clk"),
                ("inp", "topp"),
                ("inn", "topn"),
                ("outp", "outp"),
                ("outn", "outn"),
                ("vdd", "vdd"),
                ("vss", "vss"),
            ]),
        ),
        (
            "XP",
            instance(&[("top", "topp"), ("b0", "bp0"), ("vss", "vss")]),
        ),
        (
            "XN",
            instance(&[("top", "topn"), ("b0", "bn0"), ("vss", "vss")]),
        ),
        ("XA", instance(&[("a", "a"), ("p", "farp"), ("n", "farn")])),
        ("XI", instance(&[("p", "farp"), ("n", "farn")])),
    ]
    .map(|(name, device)| (name.to_string(), device));
    let port = || crate::facts::Port {
        role: crate::facts::Role::Signal,
    };
    let ports = ["a", "clk", "outn", "outp", "vdd", "vss"].map(|p| (p.to_string(), port()));
    let images = [
        ("bn0", "bp0"),
        ("bp0", "bn0"),
        ("topn", "topp"),
        ("topp", "topn"),
        ("farn", "farp"),
        ("farp", "farn"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()));
    let metals: Vec<String> = ["m1", "m2", "m3", "m4"].map(String::from).to_vec();
    let mut facts = Facts {
        module: schematic(
            &(devices.iter())
                .flat_map(|(_, d)| d.terminals.values().map(String::as_str))
                .collect::<Vec<&str>>(),
        ),
        devices: devices.into(),
        ports: ports.into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: images.into(),
        pdk: PdkLayers::default(),
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    facts.pdk.layers = metals.iter().cloned().collect();
    facts.pdk.metals = metals;
    facts
}

/// The facts of a block with the signal ports `port_names` and the instances
/// `instances`, each with its ports' nets, on four metals, every port to be
/// pinned.
pub(crate) fn simple_facts(port_names: &[&str], instances: &[(&str, &[(&str, &str)])]) -> Facts {
    use circuit_rust_proto::ledare::{Module, Netlist, module};
    let mut nets: std::collections::BTreeSet<String> =
        port_names.iter().map(|s| (*s).to_string()).collect();
    let mut devices = std::collections::BTreeMap::new();
    for &(inst, terms) in instances {
        let mut map = std::collections::BTreeMap::new();
        for &(t, n) in terms {
            map.insert(t.to_string(), n.to_string());
            nets.insert(n.to_string());
        }
        devices.insert(
            inst.to_string(),
            Device {
                kind: DeviceKind::Instance,
                terminals: map,
            },
        );
    }
    let ports = port_names
        .iter()
        .map(|p| ((*p).to_string(), Port { role: Role::Signal }))
        .collect();
    let metals = vec!["m1".into(), "m2".into(), "m3".into(), "m4".into()];
    let mut facts = Facts {
        module: Module {
            name: "blk".into(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: nets.into_iter().collect(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        devices,
        ports,
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers::default(),
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: true,
    };
    facts.pdk.layers = metals.iter().cloned().collect();
    facts.pdk.metals = metals;
    facts
}

/// The facts of an inverter from a to y, MP on MN.
pub(crate) fn inverter_facts() -> Facts {
    let mut facts = simple_facts(&["a", "y", "vdd", "vss"], &[]);
    facts.devices.insert(
        "MP".into(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [
                ("d".into(), "y".into()),
                ("g".into(), "a".into()),
                ("s".into(), "vdd".into()),
                ("b".into(), "vdd".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    facts.devices.insert(
        "MN".into(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [
                ("d".into(), "y".into()),
                ("g".into(), "a".into()),
                ("s".into(), "vss".into()),
                ("b".into(), "vss".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    facts
}

pub(crate) fn id(variant: &Variant, label: &str) -> variant::Id {
    let i = variant
        .things
        .iter()
        .position(|t| t.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("nothing is labelled {label}"));
    variant::Id(i as u32)
}

/// The thing of `variant` labelled `label`.
pub(crate) fn labelled_id(variant: &Variant, label: &str) -> Id {
    let at = variant
        .things
        .iter()
        .position(|t| t.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("nothing is labelled {label}"));
    Id(at as u32)
}

pub(crate) fn edited(text: &str, edit: &str) -> Result<String, Vec<String>> {
    let document = read(text, &schema()).expect("the text reads");
    let words: Vec<&str> = edit.split_whitespace().collect();
    let edit = Edit::parse(&words).expect("the edit parses");
    match apply(&document, &edit) {
        Ok(after) => Ok(print(&after)),
        Err(diagnostics) => Err(diagnostics.into_iter().map(|d| d.message).collect()),
    }
}

/// `text` resolved on gf180mcuD against `facts`, or its diagnostics'
/// messages.
pub(crate) fn resolved_with(text: &str, facts: &Facts) -> Result<Variant, Vec<String>> {
    let messages = |d: Vec<Diagnostic>| d.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let document = read(text, &schema()).map_err(messages)?;
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &unset(), pdk);
    resolve(&document, &switches, &values, facts).map_err(messages)
}

/// `text` resolved on sky130A in the block of [`cells_facts`], or the
/// messages of what reading or resolving it refuses.
pub(crate) fn cells_resolved(text: &str) -> Result<Variant, Vec<String>> {
    let messages = |d: Vec<Diagnostic>| d.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let document = read(text, &schema()).map_err(messages)?;
    let pdk = Pdk::new("sky130A");
    let values = evaluate(&document, &unset(), pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &unset(), pdk);
    resolve(&document, &switches, &values, &cells_facts()).map_err(messages)
}

/// `text` resolved on sky130A against `facts`, or its diagnostics'
/// messages.
pub(crate) fn resolve_text(text: &str, facts: &Facts) -> Result<Variant, Vec<String>> {
    let msgs = |ds: Vec<Diagnostic>| ds.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let doc = read(text, &schema()).map_err(msgs)?;
    let pdk = Pdk::new("sky130A");
    let params = unset();
    let values = evaluate(&doc, &params, pdk.clone()).map_err(msgs)?;
    let sw = switches(&doc, &params, pdk);
    resolve(&doc, &sw, &values, facts).map_err(msgs)
}
