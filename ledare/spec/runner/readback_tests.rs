// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! readback.rs's tests: the read-back's parser and its check, in the
//! Python check's words, on instances of a cell of the tests' own.

use std::collections::BTreeMap;

use crate::readback::{
    Checked, Coefficients, Instance, PARAMETERS, cell, check, checked, problems, shift, shown, tags,
};

pub(crate) const COEFFICIENTS: Coefficients = Coefficients {
    kvth0: 4.5e-9,
    ku0: -2.5e-8,
    wkvth0: 1e-7,
    wku0: 2e-7,
    reference: 4.8e-7,
};

pub(crate) fn cells() -> BTreeMap<String, Coefficients> {
    BTreeMap::from([("nfet".to_string(), COEFFICIENTS)])
}

/// A finger of `nfet`, its delvto and mulu0 the estimate's at `scale`.
pub(crate) fn finger(name: &str, scale: f64) -> Instance {
    let (w, l, sa, sb) = (1e-6, 5e-7, 3e-7, 9e-7);
    let (delvto, mulu0) = shift(&COEFFICIENTS, w, l, sa, sb, scale);
    Instance {
        name: name.to_string(),
        device: "BSIM4v5".to_string(),
        model: "nfet.3".to_string(),
        w,
        l,
        sa,
        sb,
        nf: 1.0,
        delvto,
        mulu0,
    }
}

fn read(tag: &str, instances: Vec<Instance>) -> BTreeMap<String, Vec<Instance>> {
    BTreeMap::from([(tag.to_string(), instances)])
}

/// `instances` as `show m : <PARAMETERS>` writes them, one block.
pub(crate) fn written(instances: &[Instance]) -> String {
    let mut text = " BSIM4v5: Berkeley Short Channel IGFET Model-4\n".to_string();
    let row = |name: &str, values: Vec<String>| format!("    {name}    {}\n", values.join("    "));
    text += &row("device", instances.iter().map(|i| i.name.clone()).collect());
    text += &row("model", instances.iter().map(|i| i.model.clone()).collect());
    for p in PARAMETERS {
        let values = instances
            .iter()
            .map(|i| match p {
                "w" => i.w,
                "l" => i.l,
                "sa" => i.sa,
                "sb" => i.sb,
                "nf" => i.nf,
                "delvto" => i.delvto,
                _ => i.mulu0,
            })
            // As %.17g writes an exponent, signed.
            .map(|value| format!("{value:e}").replace('e', "e+").replace("e+-", "e-"))
            .collect();
        text += &row(p, values);
    }
    text + "\n"
}

#[test]
fn shown_reads_what_show_writes() {
    let instances = vec![finger("m.xdut.m1", 1.0), finger("m.xdut.m2", 1.0)];
    let found = shown(&written(&instances), "stress_0.show").expect("it reads");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].name, "m.xdut.m1");
    assert_eq!(found[0].device, "BSIM4v5");
    assert_eq!(found[1].model, "nfet.3");
    assert_eq!((found[0].w, found[0].l), (1e-6, 5e-7));
    assert_eq!(shown("", "x"), Ok(Vec::new()));
}

#[test]
fn shown_refuses_what_it_doesnt_read_in_readback_py_s_words() {
    let good = written(&[finger("m.xdut.m1", 1.0)]);
    let lines: Vec<&str> = good.split('\n').collect();
    assert_eq!(
        shown("garbage\n", "out.show"),
        Err("out.show: line 1: not a block's header: 'garbage'".to_string())
    );
    let without_model = [lines[0], lines[1], lines[3]].join("\n");
    assert_eq!(
        shown(&without_model, "out.show"),
        Err(format!(
            "out.show: line 3: not the block's row of model: {}",
            ledare_literals::quoted(lines[3])
        ))
    );
    let unended = lines[..lines.len() - 2].join("\n");
    assert_eq!(
        shown(&unended, "out.show"),
        Err("out.show: line 11: not the empty line that ends a block: its end".to_string())
    );
    let short = good.replacen("    model    nfet.3", "    model    nfet.3    nfet.3", 1);
    assert_eq!(
        shown(&short, "out.show"),
        Err(format!(
            "out.show: line 3: not a value of each of the block's instances: {}",
            ledare_literals::quoted(short.split('\n').nth(2).expect("a line"))
        ))
    );
    let word = good.replacen("    nf    1e+0", "    nf    one", 1);
    assert!(
        shown(&word, "out.show")
            .expect_err("a word")
            .starts_with("out.show: line 8: 'one' is no number: ")
    );
}

#[test]
fn a_finger_at_its_sessions_scale_passes_and_shows_it() {
    let found = check(
        &read("0", vec![finger("m1", 0.5)]),
        &[0],
        false,
        &[0.5],
        &cells(),
        Some(1),
        Some(1),
    );
    assert_eq!(
        found,
        Checked {
            instances: 1,
            fingers: 1,
            scales: vec![0.5],
            problems: Vec::new(),
        }
    );
}

#[test]
fn a_finger_at_another_scale_fails_and_shows_the_scale_that_it_had() {
    let found = check(
        &read("0", vec![finger("m1", 0.5)]),
        &[0],
        false,
        &[1.0],
        &cells(),
        None,
        None,
    );
    let own = finger("m1", 0.5);
    let (want, mobility) = shift(&COEFFICIENTS, own.w, own.l, own.sa, own.sb, 1.0);
    assert_eq!(
        found.problems,
        [
            format!(
                "seed 0: m1 (nfet.3): delvto {}, where the estimate at scale 1 gives {}",
                ledare_literals::float(own.delvto),
                ledare_literals::float(want)
            ),
            format!(
                "seed 0: m1 (nfet.3): mulu0 {}, where the estimate at scale 1 gives {}",
                ledare_literals::float(own.mulu0),
                ledare_literals::float(mobility)
            ),
        ]
    );
    assert_eq!(found.scales, [0.5]);
}

#[test]
fn a_sample_is_held_by_the_mean_of_its_two_reads() {
    let mut own = finger("m1", 1.0);
    let mut negated = own.clone();
    own.delvto += 1e-3;
    negated.delvto -= 1e-3;
    let mut both = read("4", vec![own]);
    both.insert(format!("4{}", crate::readback::NEGATED), vec![negated]);
    let found = check(&both, &[4], true, &[1.0], &cells(), Some(1), Some(1));
    assert_eq!(found.problems, Vec::<String>::new());
    assert_eq!(tags(4, true), ["4", "4n"]);
    assert_eq!(tags(0, true), ["0"]);
    let missing = check(
        &read("4", vec![finger("m1", 1.0)]),
        &[4],
        true,
        &[1.0],
        &cells(),
        None,
        None,
    );
    assert_eq!(missing.problems, ["seed 4: no read-back '4n'"]);
}

#[test]
fn what_the_estimate_cant_check_is_refused() {
    let mut other = finger("m2", 1.0);
    other.device = "BSIM3".to_string();
    let mut unknown = finger("m3", 1.0);
    unknown.model = "pfet.1".to_string();
    let found = check(
        &read("0", vec![finger("m1", 1.0), other, unknown]),
        &[0],
        false,
        &[1.0],
        &cells(),
        Some(3),
        Some(3),
    );
    assert_eq!(
        found.problems,
        [
            "seed 0: ngspice built 2 BSIM4 instances, where the netlist writes 3 MOSFETs",
            "seed 0: the stress applies to 2 of ngspice's instances, by their sa, sb and nf, where the netlist writes 3 such fingers",
            "seed 0: m2 (nfet.3) is a BSIM3 instance, not BSIM4's",
            "seed 0: m3 (pfet.1): its model is no MOSFET class's cell's",
        ]
    );
    let several = check(
        &read("0", Vec::new()),
        &[0],
        false,
        &[1.0, 0.5],
        &cells(),
        None,
        None,
    );
    assert_eq!(
        several.problems,
        [
            "its netlist carries the estimate's scales 0.5 and 1, which the read-back can't tell apart: one a session"
        ]
    );
    let unscaled = check(
        &read("0", vec![finger("m1", 1.0)]),
        &[0],
        false,
        &[],
        &cells(),
        None,
        None,
    );
    assert_eq!(
        unscaled.problems,
        [
            "seed 0: m1 (nfet.3) has sa and sb, but its session's netlist carries no scale of the estimate"
        ]
    );
}

#[test]
fn a_session_is_read_by_its_source_and_its_problems_counted() {
    let outputs = BTreeMap::from([(
        "stress_0.show".to_string(),
        written(&[finger("m1", 1.0)]).into_bytes(),
    )]);
    let found = checked(
        &outputs,
        "show",
        &[0],
        false,
        &[1.0],
        &cells(),
        Some(1),
        Some(1),
    )
    .expect("it reads");
    assert_eq!(problems(&found, "a/0/b/0: session d"), None);
    assert_eq!(
        checked(&outputs, "dump", &[0], false, &[1.0], &cells(), None, None),
        Err("the session was read back by 'dump', which isn't this run's source of ngspice's instances ('show')".to_string())
    );
    assert_eq!(
        checked(&outputs, "show", &[1], false, &[1.0], &cells(), None, None),
        Err("the result has no stress_1.show".to_string())
    );
    let failed = Checked {
        problems: vec!["one".to_string(), "two".to_string(), "three".to_string()],
        ..Checked::default()
    };
    assert_eq!(
        problems(&failed, "a/0/b/0: session d"),
        Some("a/0/b/0: session d: ngspice didn't simulate Ledare's estimate of each finger's stress as its netlist states it: one (and 2 more)".to_string())
    );
}

/// What isn't finite, of an instance's own read-back or of its sample's with
/// every dealt value negated, in the words that ledare/sim/readback.py gave
/// of the same instances, as main 95a3a85d6 has it: a NaN, which no
/// listing gives (`is_number` refuses "nan"), and so preparation.py's tests
/// can't, and the infinities that they hold through a listing too.
#[test]
fn what_isnt_finite_is_refused_in_readback_py_s_words() {
    let not_finite = |value: f64, parameter: &str| {
        let mut bad = finger("m1", 1.0);
        match parameter {
            "delvto" => bad.delvto = value,
            "mulu0" => bad.mulu0 = value,
            _ => bad.sa = value,
        }
        bad
    };
    for (value, written) in [
        (f64::NAN, "nan"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
    ] {
        for parameter in ["delvto", "mulu0", "sa"] {
            let bad = not_finite(value, parameter);
            let alone = check(
                &read("0", vec![bad.clone()]),
                &[0],
                false,
                &[1.0],
                &cells(),
                None,
                None,
            );
            assert_eq!(
                alone,
                Checked {
                    instances: 1,
                    fingers: 0,
                    scales: Vec::new(),
                    problems: vec![format!(
                        "seed 0: m1 (nfet.3): {parameter} {written}, not finite"
                    )],
                },
                "{parameter} {written}"
            );
            let mut both = read("4", vec![finger("m1", 1.0)]);
            both.insert("4n".to_string(), vec![bad]);
            let sampled = check(&both, &[4], true, &[1.0], &cells(), None, None);
            assert_eq!(
                sampled,
                Checked {
                    instances: 1,
                    fingers: 0,
                    scales: Vec::new(),
                    problems: vec![format!(
                        "seed 4: m1 (nfet.3): {parameter} {written} with the dealt values negated, not finite"
                    )],
                },
                "{parameter} {written} negated"
            );
        }
    }
}

/// A model's cell and a seed's tags, as ledare/sim/readback.py's `cell` and
/// `tags` gave them, as main 95a3a85d6 has it.
#[test]
fn a_models_cell_and_a_seeds_tags_are_readback_py_s() {
    for (model, found) in [
        ("nfet_03v3.12", "nfet_03v3"),
        ("nfet_03v3", "nfet_03v3"),
        ("nfet.3", "nfet"),
        ("nfet.", "nfet."),
        ("nfet.x1", "nfet.x1"),
        ("a.b.7", "a.b"),
    ] {
        assert_eq!(cell(model), found, "{model}");
    }
    assert_eq!(tags(3, true), ["3", "3n"]);
    assert_eq!(tags(0, false), ["0"]);
    assert_eq!(tags(0, true), ["0"]);
    assert_eq!(tags(5, false), ["5"]);
}

/// What `show m : <PARAMETERS>` wrote after `set show_exact` of the deck
/// with an M device beside the three fingers, two blocks, as readback_test.py
/// holds it (`_SHOWN`).
const TWO_BLOCKS: &str = concat!(
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n",
    "     device m.xdut.x2.m0 m.xdut.x1.m0 m.xdut.m9\n",
    "      model nfet_06v0.1 pfet_03v3.9 nfet_03v3.9\n",
    "          w  3.9999999999999998e-06  7.9999999999999996e-06  4.9999999999999996e-06\n",
    "          l  7.0000000000000007e-07  4.9999999999999998e-07  4.9999999999999998e-07\n",
    "         sa  1.0999999999999998e-06              2.48e-06               9.4e-07\n",
    "         sb  3.2999999999999997e-06  1.7779999999999999e-05             1.216e-05\n",
    "         nf                     1                     1                     1\n",
    "     delvto -0.0049001210921355573 -0.079498829501564422                     0\n",
    "      mulu0     1.023698389950602   0.90405708370503879                     1\n",
    "\n",
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n",
    "     device m.xdut.x0.m0\n",
    "      model nfet_03v3.9\n",
    "          w  4.9999999999999996e-06\n",
    "          l  4.9999999999999998e-07\n",
    "         sa               9.4e-07\n",
    "         sb  1.2159999999999999e-05\n",
    "         nf                     1\n",
    "     delvto -0.018635401198551532\n",
    "      mulu0    1.0579297627554511\n",
    "\n",
);

/// gf180mcuD's coefficients of its estimate of each finger's stress, by
/// cell, bit for bit as main 95a3a85d6's readback_test.py loaded them
/// (`_CELLS`), which its fixtures are held by.
fn gf180mcud_cells() -> BTreeMap<String, Coefficients> {
    let of = |bits: [u64; 5]| Coefficients {
        kvth0: f64::from_bits(bits[0]),
        ku0: f64::from_bits(bits[1]),
        wkvth0: f64::from_bits(bits[2]),
        wku0: f64::from_bits(bits[3]),
        reference: f64::from_bits(bits[4]),
    };
    BTreeMap::from([
        (
            "nfet_03v3".to_string(),
            of([
                0x3e450b9b62c92d43,
                0xbe5cfdb417c18a1b,
                0x3e8ad7f29abcaf48,
                0x0000000000000000,
                0x3e9d87247702c0d0,
            ]),
        ),
        (
            "nfet_06v0".to_string(),
            of([
                0x3e479f505f35670c,
                0xbe6828c0be769dc1,
                0x3ea5cf751db94e6b,
                0x3e8ad7f29abcaf48,
                0x3eb0c6f7a0b5ed8d,
            ]),
        ),
        (
            "pfet_03v3".to_string(),
            of([
                0x3e61a9bdd77b216a,
                0x3e6828c0be769dc1,
                0x3e8ad7f29abcaf48,
                0x3e90c6f7a0b5ed8d,
                0x3e9d87247702c0d0,
            ]),
        ),
        (
            "pfet_06v0".to_string(),
            of([
                0x3e62ca5d05ea7ab3,
                0x3e72ca5d05ea7ab3,
                0x3ea5cf751db94e6b,
                0x0000000000000000,
                0x3eb0c6f7a0b5ed8d,
            ]),
        ),
    ])
}

/// An instance of `name`, `device` and `model` whose parameters are the
/// doubles of `bits`, in `PARAMETERS`' order.
fn of_bits(name: &str, device: &str, model: &str, bits: [u64; 7]) -> Instance {
    Instance {
        name: name.to_string(),
        device: device.to_string(),
        model: model.to_string(),
        w: f64::from_bits(bits[0]),
        l: f64::from_bits(bits[1]),
        sa: f64::from_bits(bits[2]),
        sb: f64::from_bits(bits[3]),
        nf: f64::from_bits(bits[4]),
        delvto: f64::from_bits(bits[5]),
        mulu0: f64::from_bits(bits[6]),
    }
}

/// Each parameter of `instance`, bit for bit, in `PARAMETERS`' order.
fn bits(instance: &Instance) -> [u64; 7] {
    [
        instance.w.to_bits(),
        instance.l.to_bits(),
        instance.sa.to_bits(),
        instance.sb.to_bits(),
        instance.nf.to_bits(),
        instance.delvto.to_bits(),
        instance.mulu0.to_bits(),
    ]
}

/// Every record of the two blocks, in their order, each name, device and
/// model and each parameter bit for bit, as main 95a3a85d6's readback.py's
/// `shown` read them (readback_test.py's `test_every_instance_that_show_
/// lists_is_read`): the fourth, x0, is the M device deck's record of it
/// (`_DIRECT_M_DEVICE[3]`), and the first's delvto is
/// -0.0049001210921355573 as `show` wrote it. Nothing, of nothing listed.
#[test]
fn shown_reads_every_record_of_two_blocks_as_readback_py_did() {
    let found = shown(TWO_BLOCKS, "stress_0.show").expect("it reads");
    let records: Vec<(&str, &str, &str, [u64; 7])> = vec![
        (
            "m.xdut.x2.m0",
            "BSIM4v5",
            "nfet_06v0.1",
            [
                0x3ed0c6f7a0b5ed8d,
                0x3ea77cf447651960,
                0x3eb27476ca61b881,
                0x3ecbaeb22f9294c2,
                0x3ff0000000000000,
                0xbf7412263d650401,
                0x3ff06111901ce41c,
            ],
        ),
        (
            "m.xdut.x1.m0",
            "BSIM4v5",
            "pfet_03v3.9",
            [
                0x3ee0c6f7a0b5ed8d,
                0x3ea0c6f7a0b5ed8d,
                0x3ec4cdc26b1f07d8,
                0x3ef2a4c84bdea5bd,
                0x3ff0000000000000,
                0xbfb45a0908c78d42,
                0x3fecee091f075e6c,
            ],
        ),
        (
            "m.xdut.m9",
            "BSIM4v5",
            "nfet_03v3.9",
            [
                0x3ed4f8b588e368f0,
                0x3ea0c6f7a0b5ed8d,
                0x3eaf8a89dc374df5,
                0x3ee98059ac99a685,
                0x3ff0000000000000,
                0x0000000000000000,
                0x3ff0000000000000,
            ],
        ),
        (
            "m.xdut.x0.m0",
            "BSIM4v5",
            "nfet_03v3.9",
            [
                0x3ed4f8b588e368f0,
                0x3ea0c6f7a0b5ed8d,
                0x3eaf8a89dc374df5,
                0x3ee98059ac99a684,
                0x3ff0000000000000,
                0xbf9315289ac85018,
                0x3ff0ed47c247fec7,
            ],
        ),
    ];
    assert_eq!(found.len(), records.len());
    for (instance, (name, device, model, parameters)) in found.iter().zip(&records) {
        assert_eq!(
            (
                instance.name.as_str(),
                instance.device.as_str(),
                instance.model.as_str()
            ),
            (*name, *device, *model)
        );
        assert_eq!(bits(instance), *parameters, "{name}");
    }
    assert_eq!(found[0].delvto, -0.004900121092135557);
    assert_eq!(shown("", "stress_0.show"), Ok(Vec::new()));
}

/// The four fingers of the Miller OTA's first Monte Carlo sample, as
/// readback_test.py holds them (`_MILLER_OWN`).
fn miller_own() -> Vec<Instance> {
    vec![
        Instance {
            name: "m.xdut.x97.m0".to_string(),
            device: "BSIM4v5".to_string(),
            model: "nfet_03v3.9".to_string(),
            w: 4e-06,
            l: 1e-06,
            sa: 1.158e-05,
            sb: 3.98e-06,
            nf: 1.0,
            delvto: -0.01396306722688838,
            mulu0: 1.0513377271457172,
        },
        Instance {
            name: "m.xdut.x82.m0".to_string(),
            device: "BSIM4v5".to_string(),
            model: "nfet_03v3.9".to_string(),
            w: 4e-06,
            l: 1e-06,
            sa: 9.4e-07,
            sb: 1.4619999999999999e-05,
            nf: 1.0,
            delvto: -0.01275939059627003,
            mulu0: 1.0391607545952921,
        },
        Instance {
            name: "m.xdut.x61.m0".to_string(),
            device: "BSIM4v5".to_string(),
            model: "pfet_03v3.9".to_string(),
            w: 8e-06,
            l: 5e-07,
            sa: 7.5799999999999994e-06,
            sb: 1.2679999999999999e-05,
            nf: 1.0,
            delvto: -0.08661518163288953,
            mulu0: 0.893473216666918,
        },
        Instance {
            name: "m.xdut.x0.m0".to_string(),
            device: "BSIM4v5".to_string(),
            model: "pfet_03v3.9".to_string(),
            w: 8e-06,
            l: 5e-07,
            sa: 7.5799999999999994e-06,
            sb: 1.2679999999999999e-05,
            nf: 1.0,
            delvto: -0.08343243710933416,
            mulu0: 0.8955069846474628,
        },
    ]
}

/// A sample without its negated read-back, in the words and on the
/// fixture of main 95a3a85d6's readback_test.py: the Miller OTA's sample's
/// own read alone, of seed 1, by gf180mcuD's coefficients.
#[test]
fn a_sample_without_its_negated_read_back_in_main_s_fixture() {
    let found = check(
        &read("1", miller_own()),
        &[1],
        true,
        &[1.0],
        &gf180mcud_cells(),
        None,
        None,
    );
    assert_eq!(
        found,
        Checked {
            instances: 0,
            fingers: 0,
            scales: Vec::new(),
            problems: vec!["seed 1: no read-back '1n'".to_string()],
        }
    );
}

/// What isn't finite, on the fixture of main 95a3a85d6's readback_test.py,
/// in the words that its readback.py gave: x0 of its huge mobility's
/// listing, whose mulu0 is 1e308, with a NaN or an infinity in its delvto,
/// mulu0 or sa, alone or in its sample's negated read, of seed 1.
#[test]
fn what_isnt_finite_in_main_s_fixture_is_refused_in_its_words() {
    let finger = of_bits(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        [
            0x3ed4f8b588e368f0,
            0x3ea0c6f7a0b5ed8d,
            0x3eaf8a89dc374df5,
            0x3ee98059ac99a684,
            0x3ff0000000000000,
            0xbf9315289ac85018,
            0x7fe1ccf385ebc8a0,
        ],
    );
    for (value, written) in [
        (f64::NAN, "nan"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
    ] {
        for parameter in ["delvto", "mulu0", "sa"] {
            let mut bad = finger.clone();
            match parameter {
                "delvto" => bad.delvto = value,
                "mulu0" => bad.mulu0 = value,
                _ => bad.sa = value,
            }
            let one = |problem: String| Checked {
                instances: 1,
                fingers: 0,
                scales: Vec::new(),
                problems: vec![problem],
            };
            let alone = check(
                &read("1", vec![bad.clone()]),
                &[1],
                false,
                &[1.0],
                &gf180mcud_cells(),
                None,
                None,
            );
            assert_eq!(
                alone,
                one(format!(
                    "seed 1: m.xdut.x0.m0 (nfet_03v3.9): {parameter} {written}, not finite"
                )),
                "{parameter} {written}"
            );
            let mut both = read("1", vec![finger.clone()]);
            both.insert("1n".to_string(), vec![bad]);
            let sampled = check(&both, &[1], true, &[1.0], &gf180mcud_cells(), None, None);
            assert_eq!(
                sampled,
                one(format!(
                    "seed 1: m.xdut.x0.m0 (nfet_03v3.9): {parameter} {written} with the dealt values negated, not finite"
                )),
                "{parameter} {written} negated"
            );
        }
    }
}
