// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Equivalence test between drawn (`.schi`) and scripted (`.schi.star`)
//! schematics with ordered port groups: both produce identical canonical
//! circuit packages and module hashes on both PDKs, including a one-member
//! group variant, and changing group membership alone changes the hash.

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit::port_groups;
use pdk_classes::Pdk;

fn runfile(runfiles: &runfiles::Runfiles, env_var: &str) -> Vec<u8> {
    let path = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} is set"));
    let located = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is in the runfiles"));
    std::fs::read(located).expect("read runfile")
}

fn finish_drawn(
    schi_text: &str,
    parameters: &DynamicMessage,
    pdk: &Pdk,
) -> procedural_finish::Finished {
    let inputs = schematic_format::Inputs::new(
        "blocks/bank/bank.schi",
        schi_text.to_string(),
        parameters.clone(),
        &BTreeMap::new(),
    )
    .expect("drawn inputs");
    let declarations = schematic_format::declare(&inputs).expect("drawn declares");
    procedural_finish::finish(&declarations, schi_text, pdk, &BTreeMap::new())
        .expect("drawn finishes")
}

fn finish_script(
    star_text: &str,
    parameters: &DynamicMessage,
    pdk: &Pdk,
) -> procedural_finish::Finished {
    let inputs = procedural_schematic::Inputs::new(
        "blocks/bank/bank.schi.star",
        star_text.to_string(),
        parameters.clone(),
        &BTreeMap::new(),
    )
    .expect("script inputs");
    let declarations = procedural_schematic::declare(&inputs).expect("script declares");
    procedural_finish::finish(&declarations, star_text, pdk, &BTreeMap::new())
        .expect("script finishes")
}

#[test]
fn equivalent_drawn_and_scripted_port_groups_produce_identical_circuits() {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let pool = Arc::new(
        DescriptorPool::decode(&runfile(&runfiles, "FORMAT_TEST_DESCRIPTORS"))
            .expect("descriptor set"),
    );
    let parameters =
        DynamicMessage::new_by_name(pool, "ledare.schematic_format_test.FormatTestParameters")
            .expect("parameters");

    let drawn_grouped = r#"schematic(
    ports = [
        bias("ibias", at = (4, 10)),
        port_group(
            "outputs",
            [
                out("outa", at = (16, 4)),
                out("outb", at = (22, 4)),
            ],
        ),
        ground("vss"),
    ],
    parts = {
        "M0": nmos("core", w = 1000, l = 500, at = (10, 10)),
        "MA": nmos("core", w = 1000, l = 500, at = (16, 10)),
        "MB": nmos("core", w = 1000, l = 500, at = (22, 10)),
    },
    wires = [
        wire(net("ibias"), [port("ibias"), term("M0.g")]),
        wire(net("ibias"), [(8, 10), y(6), term("M0.d")]),
        wire(net("ibias"), [(10, 6), y(6), term("MA.g")]),
        wire(net("ibias"), [(14, 6), y(6), term("MB.g")]),
        wire(net("outa"), [term("MA.d"), port("outa")]),
        wire(net("outb"), [term("MB.d"), port("outb")]),
    ],
    labels = [
        label(net("vss"), at = term("M0.s")),
        label(net("vss"), at = term("M0.b")),
        label(net("vss"), at = term("MA.s")),
        label(net("vss"), at = term("MA.b")),
        label(net("vss"), at = term("MB.s")),
        label(net("vss"), at = term("MB.b")),
    ],
)
"#;

    let script_grouped = r#"ports([
    bias("ibias"),
    port_group("outputs", [
        out("outa"),
        out("outb"),
    ]),
    ground("vss"),
])
nmos("M0", "core", d = net("ibias"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 1000, l = 500)
nmos("MA", "core", d = net("outa"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 1000, l = 500)
nmos("MB", "core", d = net("outb"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 1000, l = 500)
"#;

    let script_ungrouped = r#"ports([
    bias("ibias"),
    out("outa"),
    out("outb"),
    ground("vss"),
])
nmos("M0", "core", d = net("ibias"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 1000, l = 500)
nmos("MA", "core", d = net("outa"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 1000, l = 500)
nmos("MB", "core", d = net("outb"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 1000, l = 500)
"#;

    // One-member group variant in both drawn and scripted form.
    let drawn_one = r#"schematic(
    ports = [
        bias("ibias", at = (4, 10)),
        port_group("outputs", [out("outa", at = (16, 4))]),
        ground("vss"),
    ],
    parts = {
        "M0": nmos("core", w = 1000, l = 500, at = (10, 10)),
        "MA": nmos("core", w = 1000, l = 500, at = (16, 10)),
    },
    wires = [
        wire(net("ibias"), [port("ibias"), term("M0.g")]),
        wire(net("ibias"), [(8, 10), y(6), term("M0.d")]),
        wire(net("ibias"), [(10, 6), y(6), term("MA.g")]),
        wire(net("outa"), [term("MA.d"), port("outa")]),
    ],
    labels = [
        label(net("vss"), at = term("M0.s")),
        label(net("vss"), at = term("M0.b")),
        label(net("vss"), at = term("MA.s")),
        label(net("vss"), at = term("MA.b")),
    ],
)
"#;

    let script_one = r#"ports([
    bias("ibias"),
    port_group("outputs", [out("outa")]),
    ground("vss"),
])
nmos("M0", "core", d = net("ibias"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 1000, l = 500)
nmos("MA", "core", d = net("outa"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 1000, l = 500)
"#;

    for pdk_env in ["SKY130_PDK", "GF180_PDK"] {
        let descriptor =
            pdk_rust_proto::ledare::Pdk::decode_from_slice(&runfile(&runfiles, pdk_env))
                .expect("decode PDK");
        let pdk = Pdk::new(descriptor).expect("pdk");

        let from_drawn = finish_drawn(drawn_grouped, &parameters, &pdk);
        let from_script = finish_script(script_grouped, &parameters, &pdk);
        assert_eq!(from_drawn.package.top, from_script.package.top, "{pdk_env}");
        assert_eq!(
            from_drawn.package.encode_to_vec(),
            from_script.package.encode_to_vec(),
            "{pdk_env}: drawn and scripted grouped circuits must be byte-identical"
        );
        assert_eq!(
            from_drawn.bindings.encode_to_vec(),
            from_script.bindings.encode_to_vec(),
            "{pdk_env}: drawn and scripted SchematicBindings must be byte-identical"
        );
        assert_eq!(
            from_drawn.bindings.port_group_order,
            ["outputs"],
            "{pdk_env}"
        );

        // Comment and whitespace edits in `.schi` and `.schi.star` leave
        // `SchematicBindings` byte-identical.
        let drawn_commented = format!("# leading comment\n\n{drawn_grouped}\n\n");
        let script_commented =
            format!("# leading comment\n\n{script_grouped}\n# trailing comment\n");
        assert_eq!(
            finish_drawn(&drawn_commented, &parameters, &pdk)
                .bindings
                .encode_to_vec(),
            from_drawn.bindings.encode_to_vec(),
            "{pdk_env}: .schi comment/whitespace edits must keep SchematicBindings byte-identical"
        );
        assert_eq!(
            finish_script(&script_commented, &parameters, &pdk)
                .bindings
                .encode_to_vec(),
            from_script.bindings.encode_to_vec(),
            "{pdk_env}: .schi.star comment/whitespace edits must keep SchematicBindings byte-identical"
        );
        let top = &from_drawn.package.modules[0];
        let members: Vec<&str> = port_groups::lookup(&top.ports, "outputs")
            .expect("outputs group")
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(members, ["outa", "outb"], "{pdk_env}");

        // Removing the group changes the module name / content hash.
        let ungrouped = finish_script(script_ungrouped, &parameters, &pdk);
        assert_ne!(ungrouped.package.top, from_script.package.top, "{pdk_env}");

        // One-member group variant also produces identical circuits in drawn and scripted forms.
        let one_drawn = finish_drawn(drawn_one, &parameters, &pdk);
        let one_script = finish_script(script_one, &parameters, &pdk);
        assert_eq!(one_drawn.package.top, one_script.package.top, "{pdk_env}");
        assert_eq!(
            one_drawn.package.encode_to_vec(),
            one_script.package.encode_to_vec(),
            "{pdk_env}: one-member drawn and scripted circuits must be byte-identical"
        );
        let one_members: Vec<&str> =
            port_groups::lookup(&one_drawn.package.modules[0].ports, "outputs")
                .expect("one-member outputs group")
                .iter()
                .map(|p| p.name.as_str())
                .collect();
        assert_eq!(one_members, ["outa"], "{pdk_env}");
    }
}
