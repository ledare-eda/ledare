//! The lowering's values as trace.proto's messages, each held to bytes
//! recorded in hex, so that a change to what a trace writes of the same
//! values shows: a Constraints' differences, rows, pinned variables,
//! objective, extent, ties and variables, and footprints' edges, at either
//! end of 64 bits and past them, which the trace writes in decimal
//! (`Expression.wide`); a metric's events and its native calls; and a
//! crossing's band past 64 bits.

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

/// The event's recorded bytes, in hex.
const EXPECTED: &str = "0ad6030a5f0a017712026d311a016e22070a03612e7810092a050a03612e79321a0a03622e781a13393232333337323033363835343737353830383a1b0a03622e791a142d3932323333373230333638353437373538303942016142017a4a01704a01710a410a017622120a05247a65726f10ffffffffffffffffff012a090a05247a65726f100132120a05247a65726f10feffffffffffffffff013a090a05247a65726f100412af020805120b0a0624726f772e7210f001120c0a08246672616d652e66104f1a1e0a05247a65726f1201611814220861207061737420372a016132037372631a180a016112016218828080808080808080012205622066617222320a050a016110020a050a0162100210581858220a612c20622061626f75742a01612a01623a0470616972420042004a004a0022350a050a016710020a050a016110010a050a01621002220b61207265616368657320623a0572656163684200420042004a004a004a0022350a050a016710020a050a016110020a050a01621001220b61207265616368657320623a0572656163684200420042004a004a004a002a050a016110022a050a0167100432080a0424746f7010023a0424746f703a03612e783a01624205247a65726f420161420162420167";

#[test]
fn an_assembled_event_keeps_its_recorded_fields_and_encoding() {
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

/// The events' recorded bytes, each message's in hex, a conflict's message
/// empty, as the trace writes it: a metric's solve that narrows to a
/// conflict; another's minimum twice, the cache answering the second, and
/// whether it is anchored at a value and at one past half the box; and a
/// Constraints' solve whose choice settling replaces by its option, the
/// metric that it builds carrying the solve's work in, and a bound that
/// asks that metric.
const EXPECTED_EVENTS: &[&str] = &[
    "1a560a05247a65726f0a017812170a050a01781002100a2208782070617374203542004a0012190a050a017810011003220a78206265666f7265203242004a0012140a090a05247a65726f1002180022016f42004a001801",
    "3ac90408001205736f6c76651a20a1e03200f1f82ad2c1cec8795c271aaecf98f5aa2d151d2229ec5fa0c177cf771a207d450465ceb49083708a6970827f0e0b116ed285072a95b451e55f583f56da8d1a207044098303c9fafd145b664097d7015ed452c71705e36383492482118a6cac3c1a2083c70dd3229a0b8d1cbecbf688962cfdc1f294364f171770188605e36bd933e71a20a96ad22e62618588881e5c54a6e3db2b3f1fcf53a2a86e28d1f0517e5c77d6c81a208a5f16f43d7be9d5da1bb71656fa69fcc035482b234cfd571954d046f0ca954a1a206db4845ea3835187f15ebd6bdf52f0c51684d803eb0d4ac481f48faf042421f11a209d34149fbd1fe777eb238799054c8cbfbce372255f219f8740838def9bfd02db1a2067abdd721024f0ff4e0b3f4c2fc13bc5bad42d0b7851d456d88d203d15aaa4501a207c9fa136d4413fa6173637e883b6998d32e1d675f88cddff9dcbcf331820f4b81a2067abdd721024f0ff4e0b3f4c2fc13bc5bad42d0b7851d456d88d203d15aaa4501a20af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4de5b2328de0e83dfc1a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b8551a20af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4de5b2328de0e83dfc1a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855210000000000805b40320a494e4645415349424c455220e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855610132e188cf4ca93e7001",
    "3a9e02080012066e6172726f771a20ab25350e3e65efebe24584461683ecda68725576e825e550038b90e7b14799461a20af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4de5b2328de0e83dfc1a20db0550d553e2a146e34164d19cd55f006c38d700d8f9a4e3ba2c889a1d7c26b21a2053d7afda848e2ded2c56e651b1765a1c04bb34c9b99faa6eb5b74be88502083f1a206db4845ea3835187f15ebd6bdf52f0c51684d803eb0d4ac481f48faf042421f11a20e6ad6c9a3a3b7658c35bacf6553fcb8ffe34387534a648fe18f875b8f7a86ddb1a206a69a6cc7473a16302890cd2a9e93e347281f6ea0e1bb784e589753bed0b3324210f66d6fcff7f5b40320a494e4645415349424c455a020001617b4a4dfd14bb073f68017004",
    "225b12050a0178100228013001524e08012a08636f6e666c6963743a400a170a050a01781002100a2208782070617374203542004a000a190a050a017810011003220a78206265666f7265203242004a0010011a060a01310a01312003",
    "1a3d0a05247a65726f0a017812190a050a017810011003220a78206265666f7265203242004a0012140a090a05247a65726f1002180022016f42004a001801",
    "3aa303080112086d696e696d697a651a20ab25350e3e65efebe24584461683ecda68725576e825e550038b90e7b14799461a207c9fa136d4413fa6173637e883b6998d32e1d675f88cddff9dcbcf331820f4b81a20c9cb04ba987a95a535a8ba7d18b3815d0f04b47add63f2b18ed0a66f9a6d617a1a20adeb441cc072b0658cca0a8eafd4300322d6de32f270c5c8421976201106517d1a20cad445de616ff8a8992cbe6810ac76c36c76154bef50d8b9dc832a93e1756c211a208a5f16f43d7be9d5da1bb71656fa69fcc035482b234cfd571954d046f0ca954a1a206db4845ea3835187f15ebd6bdf52f0c51684d803eb0d4ac481f48faf042421f11a2067abdd721024f0ff4e0b3f4c2fc13bc5bad42d0b7851d456d88d203d15aaa4501a207c9fa136d4413fa6173637e883b6998d32e1d675f88cddff9dcbcf331820f4b81a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855210000000000805b4032074f5054494d414c40ffffffff0f5220c05dc0f5418599eaa2a50f7973fbeb093f7577748f89d0d5b6a17747a0f1676a610ffc72ae6b73b53e",
    "2a0f080112050a0178100218ffffffff0f",
    "2a0f080112050a0178100218ffffffff0f",
    "3a9d03080112086d696e696d697a651a20ab25350e3e65efebe24584461683ecda68725576e825e550038b90e7b14799461a207c9fa136d4413fa6173637e883b6998d32e1d675f88cddff9dcbcf331820f4b81a20c9cb04ba987a95a535a8ba7d18b3815d0f04b47add63f2b18ed0a66f9a6d617a1a20adeb441cc072b0658cca0a8eafd4300322d6de32f270c5c8421976201106517d1a20cad445de616ff8a8992cbe6810ac76c36c76154bef50d8b9dc832a93e1756c211a20206c89d7eb14203435a998bf1b16cc081a27ec8ee98b9850a4ec6349a20c0c551a206be72fca027dd3337ce9e7df60ca961a2a76978a1c8c86de162ef3b0ba040f3c1a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b8551a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b8551a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855211425a3faff7f5b4032074f5054494d414c5220c571327cb01ac1de6972713cbf6cc1fc3c2cab8b581ee0bc3fe6d8b56963fd5b619d36a00352f8ab3e",
    "320b080112050a017810041801",
    "32210801121b0a01781a16313138303539313632303731373431313330333432341800",
    "1acc030a0f2463686f6963652e61706172742e300a0f2463686f6963652e61706172742e310a05247a65726f0a01610a0162122d0a050a016110020a090a05247a65726f10012211612066726f6d20746865206f726967696e420042004a004a00122d0a050a016210020a090a05247a65726f10012211622066726f6d20746865206f726967696e420042004a004a00122c0a050a016110020a050a016210021004180422106120616e64206220746f676574686572420042004a004a00123f0a050a016210020a050a016110010a130a0f2463686f6963652e61706172742e3010271025220c62207269676874206f6620614200420042004a004a004a00123f0a050a016110020a050a016210010a130a0f2463686f6963652e61706172742e3110271025220c61207269676874206f6620624200420042004a004a004a0012430a130a0f2463686f6963652e61706172742e3010020a130a0f2463686f6963652e61706172742e3110021002220d6120616e642062206170617274420042004a004a0012240a090a05247a65726f100218002211636f6f7264696e617465206f726967696e42004a001805220f2463686f6963652e61706172742e30220f2463686f6963652e61706172742e31",
    "3acb0408021205736f6c76651a20af6bd19533c113cda75ba4875b5943f7fa289e0b67eac4d49148a41fbc48bd261a20c463dd2094f904921e3ca183f1012cb16a1811b5e05f006f1910c2e075de32861a205c7d6830fc83efcc8cbc0f9f9b3c15580e4c10813e1604d7150861c8d40d470a1a20ddeaf5865b7de1cba119def3a6b8d2de7c8026249fcf02be6415f8c0f604f8641a20e24f8b6fb0ad4e9f5af02cb91d8b5ce3b47a0d1d4518bca94c2fe9bf23d4653d1a2090b4ee6d8b2658e72ba458bb18bb4a426eeb75a580634e554b2e193d74a418e91a206e997a3df076c8a01b3e9dc8b4d3ef002d84ec3d5498636123aba7c1bb1fd2161a20374708fff7719dd5979ec875d56cd2286f6d3cf7ec317a3b25632aab28ec37bb1a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b8551a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b8551a208073c94ef47ecc86dcd78a8d9027a23484fadcd7cea37150319ba8cbf1c70b6b1a20af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4de5b2328de0e83dfc1a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b8551a20af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4de5b2328de0e83dfc1a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855210000000000805b4032074f5054494d414c38034a0100522002732ab41a0bf6ac88b076d00f700e218ee3fd5459fd78c8aa4a6528052b0ee5613445501a8a880c3f7002",
    "224708021a00280130014a3d0a130a0f2463686f6963652e61706172742e3010020a110a0f2463686f6963652e61706172742e310a070a05247a65726f0a030a01610a050a01621004",
    "1af2010a05247a65726f0a01610a0162122d0a050a016110020a090a05247a65726f10012211612066726f6d20746865206f726967696e420042004a004a00122d0a050a016210020a090a05247a65726f10012211622066726f6d20746865206f726967696e420042004a004a0012260a050a016210020a050a016110011002220c62207269676874206f662061420042004a004a00122c0a050a016110020a050a016210021004180422106120616e64206220746f676574686572420042004a004a0012240a090a05247a65726f100218002211636f6f7264696e617465206f726967696e42004a001805313445501a8a880c3f",
    "3a9f03080312086d696e696d697a651a2075ce1002793f1572305a83a25c37f5f5a1f357bf4545ff86c7a9130afcdd37d21a20977c7bf9996278b6cc82a3ecee1aaa9cea6b4980a2bedbfce7d7583cbd79ab161a20653e86f19122edbac4329e90244547b1147b7aac94c235df1d34bbc7e59f3a1f1a20116c14c30253bc09c7affb22befc525a904d7a802b1d27bda22905719b36cecf1a2034535e81e9e5d94777fc5124ec4d2bbe4abf8f06ac36fd05360cdee13ceababa1a207fd0131fa29e1bbc143028ca6cf5832d5fed16d5d751ae57e47b84121e739c3a1a20f0ced058bff00ebb75b73f71d04d05fc1396adc6dd1a325eed8fb839604bce411a2034fb5c825de7ca4aea6e712f19d439c1da0c92c37b423936c5f618545ca4fa1f1a20c9cb04ba987a95a535a8ba7d18b3815d0f04b47add63f2b18ed0a66f9a6d617a1a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855212dafbb1bff7f5b4032074f5054494d414c40045220845c35898d2cf4c1a70d3ed5cc85ccc2366c5acbfbdb1d91829efee5a4f3039461bd18e3ff6796e03e",
    "2a12080312050a0162100212050a016110011804",
    "3aa303080112086d696e696d697a651a20ab25350e3e65efebe24584461683ecda68725576e825e550038b90e7b14799461a207c9fa136d4413fa6173637e883b6998d32e1d675f88cddff9dcbcf331820f4b81a20c9cb04ba987a95a535a8ba7d18b3815d0f04b47add63f2b18ed0a66f9a6d617a1a20adeb441cc072b0658cca0a8eafd4300322d6de32f270c5c8421976201106517d1a20cad445de616ff8a8992cbe6810ac76c36c76154bef50d8b9dc832a93e1756c211a208a5f16f43d7be9d5da1bb71656fa69fcc035482b234cfd571954d046f0ca954a1a206db4845ea3835187f15ebd6bdf52f0c51684d803eb0d4ac481f48faf042421f11a2067abdd721024f0ff4e0b3f4c2fc13bc5bad42d0b7851d456d88d203d15aaa4501a20d86e8112f3c4c4442126f8e9f44f16867da487f29052bf91b810457db34209a41a20e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b85521d41a24f7ff7f5b4032074f5054494d414c40ffffffff1f5220c05dc0f5418599eaa2a50f7973fbeb093f7577748f89d0d5b6a17747a0f1676a610ffc72ae6b73b53e",
    "2a0f080112050a0178100418ffffffff1f",
    "1a560a05247a65726f0a017812170a050a01781002100a2208782070617374203542004a0012190a050a017810011003220a78206265666f7265203242004a0012140a090a05247a65726f1002180022016f42004a001801",
    "3a9e02080412066e6172726f771a20ab25350e3e65efebe24584461683ecda68725576e825e550038b90e7b14799461a20af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4de5b2328de0e83dfc1a20db0550d553e2a146e34164d19cd55f006c38d700d8f9a4e3ba2c889a1d7c26b21a2053d7afda848e2ded2c56e651b1765a1c04bb34c9b99faa6eb5b74be88502083f1a206db4845ea3835187f15ebd6bdf52f0c51684d803eb0d4ac481f48faf042421f11a20e6ad6c9a3a3b7658c35bacf6553fcb8ffe34387534a648fe18f875b8f7a86ddb1a206a69a6cc7473a16302890cd2a9e93e347281f6ea0e1bb784e589753bed0b3324210000000000805b40320a494e4645415349424c455a020001617b4a4dfd14bb073f68017004",
    "4a44080412400a170a050a01781002100a2208782070617374203542004a000a190a050a017810011003220a78206265666f7265203242004a0010011a060a01310a01312003",
];

#[test]
fn a_recorder_keeps_metric_identity_calls_and_native_events() {
    let mut events: Vec<trace::Event> = Vec::new();
    {
        let recorder = Recorder::new(Native, &mut events);
        let rows = vec![
            Row::new(&[("x", 1)], 5, None, "x past 5"),
            Row::new(&[("x", -1)], -2, None, "x before 2"),
            Row::new(&[("$zero", 1)], 0, Some(0), "o"),
        ];
        let variables = names(&["$zero", "x"]);
        let mut narrowed = metric::IntegerMetric::new(
            &variables,
            rows.clone(),
            1,
            BTreeSet::new(),
            Vec::new(),
            recorder.clone(),
        );
        narrowed.traced();
        let objective = [("x".to_string(), 1)];
        assert!(
            narrowed
                .solve(&objective, None, &[], true, true, &[], None)
                .is_err()
        );
        let mut held = metric::IntegerMetric::new(
            &variables,
            rows[1..].to_vec(),
            1,
            BTreeSet::new(),
            Vec::new(),
            recorder.clone(),
        );
        held.traced();
        held.minimum(&objective).expect("a least");
        held.minimum(&objective).expect("a least");
        held.anchored(&[("x".into(), 2)]).expect("anchored");
        held.anchored(&[("x".into(), 1 << 70)]).expect("anchored");
        let mut c = Constraints::new(5, &[], recorder.clone());
        c.add("$zero", "a", 0, "a from the origin", &[], "")
            .expect("held");
        c.add("$zero", "b", 0, "b from the origin", &[], "")
            .expect("held");
        c.summed(
            &[("a".into(), 1), ("b".into(), 1)],
            10,
            "a and b together",
            &[],
        )
        .expect("held");
        c.one_of(
            "apart",
            &[
                vec![placing::Wide::new("a", "b", 5, "b right of a", &[])],
                vec![placing::Wide::new("b", "a", 5, "a right of b", &[])],
            ],
            "a and b apart",
            &[],
            100,
            None,
        )
        .expect("held");
        let solved = c.solve().expect("solved");
        c.settle(&solved).expect("settled");
        c.bound("a", "b").expect("a bound");
        // An older metric's call after newer ones, and a conflict asked of
        // a metric directly.
        held.minimum(&[("x".to_string(), 2)]).expect("a least");
        let mut asked = metric::IntegerMetric::new(
            &variables,
            rows.clone(),
            1,
            BTreeSet::new(),
            Vec::new(),
            recorder.clone(),
        );
        asked.traced();
        assert!(asked.conflict().is_ok());
    }
    // Each model event holds its metric's limits, which the recording of
    // these bytes, made before a model held them, doesn't: each is a
    // build's, the recorder's (`Recorder::new`), 10 units and 100,000
    // conflicts a solve and 110 a metric, each double as its bits, taken
    // out before the bytes compare.
    let mut models = 0;
    for event in &mut events {
        if let Some(Kind::Model(model)) = &mut event.kind {
            let held = model.limits.as_option().expect("a model's limits");
            assert_eq!(
                (held.work, held.conflicts, held.budget),
                (10.0_f64.to_bits(), 100_000, 110.0_f64.to_bits())
            );
            model.limits = buffa::MessageField::none();
            models += 1;
        }
    }
    assert_eq!(models, 5);
    let found: Vec<String> = events
        .iter()
        .map(|e| {
            e.encode_to_vec()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        })
        .collect();
    assert_eq!(found, EXPECTED_EVENTS);
}

#[test]
fn a_crossings_band_past_64_bits_is_written_in_decimal() {
    // The crossings' recorded bytes: a band's bottom or top in its sint64
    // where it fits 64 bits, else in decimal in `wide_y0` or `wide_y1`, the
    // sint64 then 0.
    let crossing = |y0: i128, y1: i128| Crossing {
        owner: "col".into(),
        layer: "m2".into(),
        band: results::Band {
            statement: "e".into(),
            row: "$row.r".into(),
            y0,
            y1,
            frame: "$zero".into(),
        },
    };
    for (c, expected) in [
        (
            crossing(9_223_372_036_854_775_000, 9_223_372_036_854_776_000),
            "0a03636f6c12026d321a0165220624726f772e7228b0f3ffffffffffffff013a05247a65726f4a13\
             39323233333732303336383534373736303030",
        ),
        (
            crossing(9_223_372_036_854_775_000, 9_223_372_036_854_775_800),
            "0a03636f6c12026d321a0165220624726f772e7228b0f3ffffffffffffff0130f0ffffffffffffff\
             ff013a05247a65726f",
        ),
        (
            crossing(-9_223_372_036_854_775_809, 5),
            "0a03636f6c12026d321a0165220624726f772e72300a3a05247a65726f42142d3932323333373230\
             3336383534373735383039",
        ),
    ] {
        let event = discovered(
            &[],
            &BTreeSet::from([c]),
            &Found::of(Pass::Decide),
            &[],
            &[],
        );
        let Some(Kind::Discovered(found)) = event.kind else {
            panic!("a discovered event");
        };
        let bytes = found.crossings[0].encode_to_vec();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, expected);
    }
}

/// A solver that answers every call as optimal at no point, each spending
/// the next of the deterministic times that its clones share, in turn.
#[derive(Clone)]
struct Spending(std::rc::Rc<RefCell<std::collections::VecDeque<f64>>>);

impl Spending {
    fn next(&self) -> f64 {
        self.0
            .borrow_mut()
            .pop_front()
            .expect("a work for each call")
    }
}

impl Solver for Spending {
    fn minimize(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _objective: &cpsat::Objective<'_>,
        _hint: &[i64],
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        Ok(cpsat::Solution {
            outcome: cpsat::Outcome::Optimal,
            objective: 0,
            point: Vec::new(),
            work: self.next(),
            conflicts: 0,
        })
    }

    fn solve(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _levels: &cpsat::Levels<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        Ok(cpsat::Solved {
            outcome: cpsat::Outcome::Optimal,
            level: 0,
            optima: Vec::new(),
            point: Vec::new(),
            work: self.next(),
            conflicts: 0,
            solves: 1,
        })
    }

    fn narrow(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        Ok(cpsat::Conflict {
            outcome: cpsat::Outcome::Infeasible,
            rows: Vec::new(),
            work: self.next(),
            conflicts: 0,
            solves: 1,
        })
    }
}

#[test]
fn a_recorder_adds_up_each_passs_native_calls_by_kind_in_their_order() {
    let works = [64.0, 1.0, 1e16, 1.0, 0.5, 0.25, 0.125];
    let solver = Spending(std::rc::Rc::new(RefCell::new(works.into())));
    let mut events: Vec<trace::Event> = Vec::new();
    let work = {
        let mut recorder = Recorder::new(solver, &mut events);
        let (empty, column) = ([], [0]);
        let rows = cpsat::Rows {
            starts: &[0],
            columns: &empty,
            coefficients: &[],
            lower: &[],
            upper: &[],
            column_lower: &[0],
            column_upper: &[0],
        };
        let levels = cpsat::Levels {
            lead_starts: &[0],
            lead_columns: &empty,
            lead_costs: &[],
            ties: &empty,
            before_starts: &[0],
            before: &empty,
            after_starts: &[0],
            after: &empty,
        };
        let least = cpsat::Objective {
            columns: &column,
            costs: &[1],
        };
        let point = cpsat::Objective {
            columns: &empty,
            costs: &[],
        };
        let limits = metric::Limits::DEFAULT.solve();
        // A call before any pass, 64 units, counts in none.
        recorder
            .solve(&rows, &levels, 110.0, limits)
            .expect("solved");
        // The single-cut pass: a solve, a least of a term and a solve, 1,
        // 1e16 and 1 units. In their order, (1 + 1e16) + 1 rounds each 1
        // away (1e16 + 1 is halfway between two doubles, whose step is 2
        // there, and rounds to the even one, 1e16), so the pass spent
        // 1e16, where its kinds' sums added, 2 + 1e16, give 1e16 + 2.
        recorder.pass(Pass::SingleCut);
        recorder
            .solve(&rows, &levels, 110.0, limits)
            .expect("solved");
        recorder
            .minimize(&rows, &least, &[], 110.0, limits)
            .expect("a least");
        recorder
            .solve(&rows, &levels, 110.0, limits)
            .expect("solved");
        // The decide pass, which calls nothing, listed all the same.
        recorder.pass(Pass::Decide);
        // The draw pass, through a clone, as every metric's solver is one:
        // a narrowing, a point (a least of no terms) and a least of a
        // term, which its work lists in `Call`'s order, not the calls'.
        recorder.pass(Pass::Draw);
        let mut clone = recorder.clone();
        clone.narrow(&rows, 110.0, limits).expect("narrowed");
        clone
            .minimize(&rows, &point, &[], 110.0, limits)
            .expect("a point");
        clone
            .minimize(&rows, &least, &[], 110.0, limits)
            .expect("a least");
        recorder.work()
    };
    let spent = |call, calls, units| work::Spent { call, calls, units };
    let single_cut = PassWork {
        pass: Pass::SingleCut,
        spent: vec![
            spent(NativeCall::Solve, 2, 2.0),
            spent(NativeCall::Minimum, 1, 1e16),
        ],
        units: 1e16,
    };
    let decide = PassWork {
        pass: Pass::Decide,
        spent: Vec::new(),
        units: 0.0,
    };
    let draw = PassWork {
        pass: Pass::Draw,
        spent: vec![
            spent(NativeCall::Minimum, 1, 0.125),
            spent(NativeCall::Anchored, 1, 0.25),
            spent(NativeCall::Narrow, 1, 0.5),
        ],
        units: 0.875,
    };
    // In all, the passes' units in their order: (1e16 + 0) + 0.875, which
    // rounds to 1e16 again.
    assert_eq!(
        work,
        Work {
            passes: vec![single_cut, decide, draw],
            units: 1e16,
        }
    );
    // Every call is written as its event all the same, the first among
    // them.
    let natives = events
        .iter()
        .filter(|e| matches!(e.kind, Some(Kind::Native(_))))
        .count();
    assert_eq!(natives, works.len());
}
