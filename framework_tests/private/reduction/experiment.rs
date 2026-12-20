// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Prepare a private copy of a post-layout experiment. The DUT is flat.
//! Preserve the testbench, placement, mismatch, stress and all stimuli.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::module;
use rc_reduction::{Policy, wiring};
use simulations_rust_proto::ledare::sim::StageSimulations;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    Full,
    Shorted,
    Threshold,
    Bounded,
    Guarded,
    Terminals,
    Matched,
    Mean,
    Bands,
    Ladder,
}

/// Always measure the full extraction first. Pass one or more
/// --method=... arguments to run a subset of the experiment.
pub fn methods(args: &BTreeMap<String, Vec<String>>, defaults: &[Method]) -> Vec<Method> {
    let mut result = vec![Method::Full];
    if let Some(selected) = args.get("method") {
        for name in selected {
            let method = match name.as_str() {
                "full" => Method::Full,
                "shorted" => Method::Shorted,
                "threshold" => Method::Threshold,
                "bounded" => Method::Bounded,
                "guarded" => Method::Guarded,
                "terminals" => Method::Terminals,
                "matched" => Method::Matched,
                "mean" => Method::Mean,
                "bands" => Method::Bands,
                "ladder" => Method::Ladder,
                _ => panic!("unknown method {name}"),
            };
            if !result.contains(&method) {
                result.push(method);
            }
        }
    } else {
        result.extend_from_slice(defaults);
    }
    result
}

#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub nodes: usize,
    pub cards: usize,
}

/// The same annotated extraction occurs in each fixture. Compute its
/// replacement once and check this assumption before using it again.
pub fn apply(stage: &mut StageSimulations, method: Method) -> Stats {
    // These comparisons read the testbench. A probe inside the DUT
    // needs its own node resolution and breaking a terminal needs its
    // wiring checked again after reduction.
    for call in &stage.simulations {
        let sim = &call.simulation;
        assert!(
            sim.probes.is_empty()
                && sim.readings.is_empty()
                && sim.saves.is_empty()
                && sim.meters.is_empty()
                && sim.kept.is_empty()
                && sim.broken.is_empty(),
            "only testbench observations supported for {}",
            call.invocation
        );
    }
    let mut cache = None;
    for fixture in &mut stage.fixtures {
        let package = fixture.testbench.get_or_insert_default();
        let mut blocks = package
            .modules
            .iter_mut()
            .filter(|m| matches!(m.body, Some(module::Body::Cards(_))));
        let dut = blocks.next().expect("an extracted block");
        assert!(blocks.next().is_none());
        let Some(module::Body::Cards(cards)) = &dut.body else {
            unreachable!()
        };
        let annotated = fixture
            .annotated
            .iter()
            .find(|m| m.module == dut.name)
            .unwrap();
        let (original, metadata, model, _) = cache.get_or_insert_with(|| {
            let fingers: BTreeMap<_, _> = annotated
                .places
                .places
                .iter()
                .map(|p| (p.instance.clone(), p.device.clone()))
                .collect();
            assert_eq!(fingers.len(), annotated.places.places.len());
            let observed = annotated
                .pins
                .iter()
                .flat_map(|p| &p.points)
                .flat_map(|p| &p.nodes)
                .map(|p| p.node.clone())
                .collect();
            let source = wiring::Source {
                schematic: annotated.schematic.as_option().unwrap(),
                fingers: &fingers,
                observed: &observed,
            };
            let run = |m, guard| source.model(dut, m, guard).unwrap();
            use wiring::{
                Guard::{Matched, None as Plain},
                Method as M,
            };
            let candidate = match method {
                Method::Full => (**cards).clone(),
                Method::Shorted => run(M::Contract(Policy::Threshold(f64::MAX)), Plain),
                Method::Threshold => run(M::Contract(Policy::Threshold(10.)), Plain),
                Method::Bounded => run(M::Contract(Policy::Bounded(10.)), Plain),
                Method::Guarded => run(M::Contract(Policy::Bounded(10.)), Matched),
                Method::Terminals => run(M::Terminals, Plain),
                Method::Mean => run(M::Mean, Plain),
                Method::Bands => run(M::Bands, Plain),
                Method::Ladder => run(M::Ladder, Plain),
                Method::Matched => run(M::Ladder, Matched),
            };
            let stats = Stats {
                nodes: circuit_cards::nodes(dut, &candidate).len(),
                cards: candidate.cards.len(),
            };
            (dut.clone(), annotated.clone(), candidate, stats)
        });
        assert_eq!(dut, original);
        assert_eq!(annotated, metadata);
        dut.body = Some(module::Body::Cards(Box::new(model.clone())));
    }
    cache.unwrap().3
}
