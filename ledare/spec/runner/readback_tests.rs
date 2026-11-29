// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! readback.rs's tests: the read-back's parser and its check, in
//! readback.py's words, on instances of a cell of the tests' own.

use std::collections::BTreeMap;

use python_format::float_repr;

use crate::readback::{
    Checked, Coefficients, Instance, PARAMETERS, check, checked, problems, shift, shown, tags,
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
            python_format::repr(lines[3])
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
            python_format::repr(short.split('\n').nth(2).expect("a line"))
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
                float_repr(own.delvto),
                float_repr(want)
            ),
            format!(
                "seed 0: m1 (nfet.3): mulu0 {}, where the estimate at scale 1 gives {}",
                float_repr(own.mulu0),
                float_repr(mobility)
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
