//! The lowering's values as trace.proto's messages, byte for byte as
//! tracing.py writes the Python's (scratch/assembly/probe.py): a
//! Constraints' differences, rows, pinned variables, objective, extent,
//! ties and variables, and footprints' edges, at either end of 64 bits and
//! past them, which the trace writes in decimal (`Expression.wide`).

use std::collections::BTreeSet;

use buffa::Message;
use metric::Native;

use super::*;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

fn footprint(owner: &str, layer: &str, net: &str, edges: [(&str, i128); 4]) -> Footprint {
    let [x0, y0, x1, y1] = edges.map(|(v, k)| Expr::new(v, k));
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: net.into(),
        x0,
        y0,
        x1,
        y1,
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// The Python's event of the probe's `traces_cases`, its bytes in hex.
const EXPECTED: &str = "0ad6030a5f0a017712026d311a016e22070a03612e7810092a050a03612e79321a0a03622e781a13393232333337323033363835343737353830383a1b0a03622e791a142d3932323333373230333638353437373538303942016142017a4a01704a01710a410a017622120a05247a65726f10ffffffffffffffffff012a090a05247a65726f100132120a05247a65726f10feffffffffffffffff013a090a05247a65726f100412af020805120b0a0624726f772e7210f001120c0a08246672616d652e66104f1a1e0a05247a65726f1201611814220861207061737420372a016132037372631a180a016112016218828080808080808080012205622066617222320a050a016110020a050a0162100210581858220a612c20622061626f75742a01612a01623a0470616972420042004a004a0022350a050a016710020a050a016110010a050a01621002220b61207265616368657320623a0572656163684200420042004a004a004a0022350a050a016710020a050a016110020a050a01621001220b61207265616368657320623a0572656163684200420042004a004a004a002a050a016110022a050a0167100432080a0424746f7010023a0424746f703a03612e783a01624205247a65726f420161420162420167";

#[test]
fn an_assembled_event_is_the_pythons_byte_for_byte() {
    let pinned = [("$row.r", 120), ("$frame.f", -40)];
    let mut c = Constraints::new(5, &pinned, Native);
    c.add("$zero", "a", 7, "a past 7", &names(&["a"]), "src")
        .expect("held");
    c.add("a", "b", 1 << 62, "b far", &[], "").expect("held");
    c.reflected(
        "a",
        "b",
        100,
        "a, b about",
        &names(&["a", "b"]),
        &names(&["$row.r"]),
        "pair",
    )
    .expect("held");
    c.at_least_apart("g", "a", "b", "a reaches b", &[], "reach");
    c.objective.insert("a".into(), 1);
    c.objective.insert("g".into(), 2);
    c.extent.insert("$top".into(), 1);
    c.ties = names(&["$top", "a.x", "b"]);
    let most = i128::from(i64::MAX);
    let mut w = footprint(
        "w",
        "m1",
        "n",
        [
            ("a.x", -5),
            ("a.y", 0),
            ("b.x", most + 1),
            ("b.y", -most - 2),
        ],
    );
    w.joins = BTreeSet::from(["z".to_string(), "a".to_string()]);
    w.of = names(&["p", "q"]);
    let v = footprint(
        "v",
        "",
        "",
        [
            ("$zero", -most - 1),
            ("$zero", -1),
            ("$zero", most),
            ("$zero", 2),
        ],
    );
    let pinned: Vec<(String, i64)> = pinned.iter().map(|&(n, k)| (n.to_string(), k)).collect();
    let event = assembled(&[w, v], &c, &pinned);
    let hex: String = event
        .encode_to_vec()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(hex, EXPECTED);
}
