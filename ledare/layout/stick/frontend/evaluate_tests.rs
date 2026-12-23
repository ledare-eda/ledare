// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a diagram's formulas and switches evaluated in a variant, on
//! stick_test.proto's parameters.

use crate::tests::fixtures::{file, pool, schema, unset};
use crate::*;

#[test]
fn a_variant_of_another_block_is_refused() {
    let document = read(&file("", ""), &schema()).unwrap();
    let messages = |result: Result<Values, Vec<Diagnostic>>| -> Vec<String> {
        result.unwrap_err().into_iter().map(|d| d.message).collect()
    };
    assert_eq!(
        messages(evaluate(&document, &unset(), Pdk::new("ihp-sg13g2"))),
        ["the diagram's block has no PDK \"ihp-sg13g2\": its PDKs are gf180mcuD, sky130A"]
    );
    let size = DynamicMessage::new_by_name(pool(), "ledare.MosfetSize").unwrap();
    assert_eq!(
        messages(evaluate(&document, &size, Pdk::new("sky130A"))),
        [
            "the parameters are a `ledare.MosfetSize`, where the diagram's block's are a \
             `ledare.stick_test.StickTestParameters`"
        ]
    );
}

#[test]
fn values_are_typed_by_their_positions() {
    let text = file(
        "gf180 = pdk() == \"gf180mcuD\"\n",
        "        min_width([net(\"vss\")], p().width, layers = [\"m2\"] if gf180 else None),\n        \
         least_gap(top, top, p().count * 10, when = gf180),\n",
    );
    let document = read(&text, &schema()).unwrap();
    let values = evaluate(&document, &unset(), Pdk::new("sky130A")).unwrap();
    let StatementKind::Width {
        nets,
        value,
        layers,
    } = &document.layout.statements[0].kind
    else {
        panic!("a width");
    };
    assert_eq!(values.get(nets).unwrap().value, ["vss"]);
    assert_eq!(values.get(nets).unwrap().source, Source::Literal);
    let width = values.get(value).unwrap();
    assert_eq!(width.value, None);
    assert_eq!(width.source, Source::Parameter(vec!["width".to_string()]));
    let layers = values.get(layers.as_ref().unwrap()).unwrap();
    assert_eq!(layers.value, None);
    assert_eq!(layers.source, Source::Computation);
    // The gap doesn't exist on sky130A, so its length has no value; on
    // gf180mcuD it is the unset count's default, 2, times 10.
    let StatementKind::LeastGap { length, .. } = &document.layout.statements[1].kind else {
        panic!("a gap");
    };
    assert_eq!(values.get(length), None);
    let values = evaluate(&document, &unset(), Pdk::new("gf180mcuD")).unwrap();
    assert_eq!(values.get(length).unwrap().value, Some(20));
    assert_eq!(values.formula("gf180").unwrap().value, Value::Bool(true));
}

#[test]
fn when_holds_where_each_switch_does() {
    let text = file(
        "gf180 = pdk() == \"gf180mcuD\"\nbroken = p().count // 0 == 1\n",
        "        require(True, why = \"a\", when = gf180 and not broken),\n        \
         require(True, why = \"b\", when = not gf180 and broken),\n",
    );
    let document = read(&text, &schema()).unwrap();
    let switches = switches(&document, &unset(), Pdk::new("sky130A"));
    assert_eq!(switches.get("gf180"), Some(false));
    assert_eq!(switches.get("broken"), None);
    let exists: Vec<Option<bool>> = document
        .layout
        .statements
        .iter()
        .map(|statement| switches.exists(statement.entry.when.as_ref()))
        .collect();
    // False and unknown is false; true and unknown is unknown.
    assert_eq!(exists, [Some(false), None]);
}
