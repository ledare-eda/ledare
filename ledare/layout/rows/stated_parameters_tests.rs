// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use buffa_descriptor::DescriptorPool;

use super::*;

/// A file of the test's runfiles, by the environment variable that holds
/// its rlocation path.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the file's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).expect("the file's bytes")
}

/// The descriptors of layout_test.proto's parameters, which state single
/// cuts and least enclosures, in one field or two.
fn pool() -> Arc<DescriptorPool> {
    Arc::new(DescriptorPool::decode(&runfile("STATED")).expect("the descriptors decode"))
}

/// A tag and a length-delimited value of field `number`.
fn field(number: u32, bytes: &[u8]) -> Vec<u8> {
    let mut found = Vec::new();
    for mut value in [u64::from(number << 3 | 2), bytes.len() as u64] {
        while value >= 0x80 {
            found.push((value as u8) | 0x80);
            value >>= 7;
        }
        found.push(value as u8);
    }
    found.extend_from_slice(bytes);
    found
}

/// The parameters message `name` of layout_test.proto, of the fields
/// `fields`, each a field number and a message's bytes.
fn parameters(name: &str, fields: &[(u32, Vec<u8>)]) -> DynamicMessage {
    let mut found = DynamicMessage::new_by_name(pool(), &format!("ledare.layout_test.{name}"))
        .expect("the message is in the descriptors");
    let bytes: Vec<u8> = fields
        .iter()
        .flat_map(|(number, bytes)| field(*number, bytes))
        .collect();
    found.merge(&bytes).expect("the parameters decode");
    found
}

fn single_cuts(nets: &[&str], why: Option<&str>) -> Vec<u8> {
    parameters::SingleCuts {
        nets: nets.iter().map(|n| n.to_string()).collect(),
        why: why.map(str::to_string),
        ..Default::default()
    }
    .encode_to_vec()
}

fn declined(devices: &[&str], why: &str) -> Vec<u8> {
    parameters::NoMatchedEnclosures {
        devices: devices.iter().map(|d| d.to_string()).collect(),
        why: Some(why.to_string()),
        ..Default::default()
    }
    .encode_to_vec()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|i| i.to_string()).collect()
}

#[test]
fn a_parameters_files_head_names_its_message() {
    let text = "# proto-message: ledare.layout_test.Stated  \n# other\nw { nm: 1 }\n";
    assert_eq!(
        message_of(text, "p.txtpb"),
        Ok("ledare.layout_test.Stated".to_string())
    );
    let notice =
        "# SPDX-FileCopyrightText: Lumiary AB\n# SPDX-License-Identifier: GPL-3.0-only\n\n";
    assert_eq!(
        message_of(
            &format!("{notice}# proto-file: layout_test.proto\n{text}"),
            "p.txtpb"
        ),
        Ok("ledare.layout_test.Stated".to_string())
    );
    // After the optional notice, only the leading comment lines are read.
    assert_eq!(
        message_of(
            &format!("{notice}w {{ nm: 1 }}\n# proto-message: x\n"),
            "p.txtpb"
        ),
        Err("p.txtpb has no `# proto-message:` header".to_string())
    );
}

#[test]
fn parameters_of_two_fields_of_a_statement_are_refused() {
    let twice = parameters(
        "TwiceStated",
        &[
            (1, single_cuts(&["a"], Some("w"))),
            (2, single_cuts(&["b"], Some("w"))),
        ],
    );
    assert_eq!(
        parameters_single_cuts(&twice),
        Err(
            "the parameters have 2 fields of single cuts (first, second): a block states \
             them in one top-level repeated ledare.SingleCuts field"
                .to_string()
        )
    );
    assert_eq!(
        parameters_no_matched_enclosures(&parameters("TwiceDeclined", &[])),
        Err(
            "the parameters have 2 fields of matched devices' least enclosures (first, \
             second): a block states them in one top-level repeated \
             ledare.NoMatchedEnclosures field"
                .to_string()
        )
    );
}

#[test]
fn statements_in_no_top_level_repeated_field_are_not_found() {
    let unstated = parameters("Unstated", &[(1, single_cuts(&["a"], Some("w")))]);
    assert_eq!(parameters_single_cuts(&unstated), Ok(Vec::new()));
    assert_eq!(parameters_no_matched_enclosures(&unstated), Ok(Vec::new()));
}

#[test]
fn the_parameters_statements_are_written_as_a_layout_writes_them() {
    let stated = parameters("Stated", &[(2, single_cuts(&["s", "d", "s"], Some("w")))]);
    assert_eq!(
        parameters_single_cuts(&stated),
        Ok(vec![Stated::SingleCuts(statements::SingleCuts {
            nets: strings(&["d", "s"]),
            why: "w".to_string(),
            at: Vec::new(),
        })])
    );
    let declined = parameters("Declined", &[(1, declined(&["M2", "M1"], "the spec"))]);
    assert_eq!(
        parameters_no_matched_enclosures(&declined),
        Ok(vec![Stated::NoMatchedEnclosures(
            statements::NoMatchedEnclosures {
                devices: strings(&["M1", "M2"]),
                why: "the spec".to_string(),
            }
        )])
    );
    // Refused as a layout's own statement is, in its words.
    let unreasoned = parameters("Stated", &[(2, single_cuts(&["d"], None))]);
    let written = Stated::SingleCuts(statements::SingleCuts {
        nets: strings(&["d"]),
        why: String::new(),
        at: Vec::new(),
    });
    let wrong = statements::stated_problem(&written).expect("a single cut needs a reason");
    assert_eq!(parameters_single_cuts(&unreasoned), Err(wrong));
}

#[test]
fn a_parameters_statements_are_found_in_their_one_field_alone() {
    // The old statements_test.py's `ParametersStatementsTest`: a block's
    // single cuts, as `single_cuts` writes them, the vias sorted; none
    // where its message has no such field, or one of another type, or
    // leaves it empty; the matched devices that keep their least
    // enclosures, sorted, and every matched device where it names none.
    let subject = "the test's subject";
    let none = DynamicMessage::new_by_name(pool(), "ledare.NoParameters")
        .expect("NoParameters is in the descriptors");
    let at = |nets: &[&str], vias: &[&str]| {
        parameters::SingleCuts {
            nets: strings(nets),
            why: Some(subject.to_string()),
            at: strings(vias),
            ..Default::default()
        }
        .encode_to_vec()
    };
    let cuts = |nets: &[&str], vias: &[&str]| {
        Stated::SingleCuts(statements::SingleCuts {
            nets: strings(nets),
            why: subject.to_string(),
            at: strings(vias),
        })
    };
    let net_only = parameters("Stated", &[(2, single_cuts(&["a"], Some(subject)))]);
    assert_eq!(
        parameters_single_cuts(&net_only),
        Ok(vec![cuts(&["a"], &[])])
    );
    let stated = parameters("Stated", &[(2, at(&["a"], &["v2", "v1"]))]);
    assert_eq!(
        parameters_single_cuts(&stated),
        Ok(vec![cuts(&["a"], &["v1", "v2"])])
    );
    assert_eq!(
        single_cuts_field(&stated).map(|f| f.map(|f| f.name)),
        Ok(Some("single_cuts".to_string()))
    );
    for empty in [
        parameters("Stated", &[]),
        parameters("Declined", &[]),
        none.clone(),
    ] {
        assert_eq!(parameters_single_cuts(&empty), Ok(Vec::new()));
    }
    for unfound in [
        parameters("Declined", &[]),
        parameters("Unstated", &[]),
        none.clone(),
    ] {
        assert_eq!(single_cuts_field(&unfound).map(|f| f.is_none()), Ok(true));
    }
    let declined = parameters(
        "Declined",
        &[
            (1, declined(&["M2", "M1"], subject)),
            (1, declined(&[], "every matched device")),
        ],
    );
    assert_eq!(
        parameters_no_matched_enclosures(&declined),
        Ok(vec![
            Stated::NoMatchedEnclosures(statements::NoMatchedEnclosures {
                devices: strings(&["M1", "M2"]),
                why: subject.to_string(),
            }),
            Stated::NoMatchedEnclosures(statements::NoMatchedEnclosures {
                devices: Vec::new(),
                why: "every matched device".to_string(),
            }),
        ])
    );
    for empty in [parameters("Declined", &[]), none.clone()] {
        assert_eq!(parameters_no_matched_enclosures(&empty), Ok(Vec::new()));
    }
}
