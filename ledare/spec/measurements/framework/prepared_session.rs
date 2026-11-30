// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the deck compiler compiled of a simulation, as a pool's plan holds
//! it (ledare/spec/preparation.proto): its request; its session, by the
//! request's digest, with its analyses' commands and prefixes, what it
//! shares, what it deals and what it reads back; and, where its netlist's
//! modules of SPICE text have instances of the PDK's MOSFET classes' cells,
//! what they have of Ledare's estimate of each finger's stress. The one
//! conversion, which `compile_protocol` writes a spec check's planned
//! simulations by and the sign-off pools' planners write their stages by.

use preparation_rust_proto::ledare::spec::{PreparedSession, StressedModule, StressedSession};
use session_buffa_proto::ledare::sim::SessionRequest;
use sim_compile::deck::Compiled;

/// A compiled simulation as a plan holds it: its request, its session, its
/// session of the stress where its netlist has any, and its probes.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    pub request: SessionRequest,
    pub session: PreparedSession,
    pub stressed: Option<StressedSession>,
    pub probes: Vec<String>,
}

/// `value` as a plan's 32-bit count holds it.
fn to_u32(value: usize, field: &str) -> Result<u32, String> {
    u32::try_from(value).map_err(|_| format!("{field} value {value} exceeds u32 range"))
}

/// `compiled` as a plan holds it; refused where a count exceeds 32 bits,
/// naming its field, its session's counts before its modules'.
pub fn prepared(compiled: Compiled) -> Result<Prepared, String> {
    let shared = to_u32(compiled.shared, "PreparedSession.shared")?;
    let mut seams = Vec::with_capacity(compiled.seams.len());
    for seam in compiled.seams {
        seams.push(to_u32(seam, "PreparedSession.seams")?);
    }
    let mosfets = to_u32(compiled.mosfets, "PreparedSession.mosfets")?;
    let fingers = to_u32(compiled.fingers, "PreparedSession.fingers")?;

    let stressed = if compiled.stressed.is_empty() {
        None
    } else {
        let mut modules = Vec::with_capacity(compiled.stressed.len());
        for found in compiled.stressed {
            modules.push(StressedModule {
                module: found.module,
                instances: to_u32(found.instances, "StressedModule.instances")?,
                scaled: to_u32(found.scaled, "StressedModule.scaled")?,
                scales: found.scales,
                ..Default::default()
            });
        }
        Some(StressedSession {
            digest: compiled.digest.clone(),
            mismatch_models: compiled.mismatch_models,
            modules,
            read_back: compiled.read_back.clone(),
            mosfets,
            fingers,
            ..Default::default()
        })
    };

    let session = PreparedSession {
        digest: compiled.digest,
        seed: compiled.seed,
        commands: compiled.commands,
        plot_prefixes: compiled.plot_prefixes,
        mismatch_models: compiled.mismatch_models,
        shared,
        seams,
        estimates: compiled.estimates,
        added: compiled.added,
        read_back: compiled.read_back,
        mosfets,
        fingers,
        ..Default::default()
    };

    Ok(Prepared {
        request: compiled.request,
        session,
        stressed,
        probes: compiled.probes,
    })
}

#[cfg(test)]
mod tests {
    use sim_compile::stress::Stressed;

    use super::*;

    /// A compiled simulation of every field, its netlist with a module of
    /// the stress.
    fn compiled() -> Compiled {
        Compiled {
            request: SessionRequest {
                deck: "* deck\n".to_string(),
                ..Default::default()
            },
            digest: "d".to_string(),
            seed: 7,
            commands: vec!["op".to_string()],
            plot_prefixes: vec!["operating point".to_string()],
            mismatch_models: true,
            shared: 3,
            seams: vec![1, 2],
            estimates: vec!["e".to_string()],
            added: vec!["a".to_string()],
            read_back: "show".to_string(),
            mosfets: 4,
            fingers: 2,
            stressed: vec![Stressed {
                module: "m".to_string(),
                instances: 4,
                scaled: 2,
                scales: vec![0.5, 1.0],
            }],
            probes: vec!["DUT.x".to_string()],
        }
    }

    /// Each field where the plan holds it, the session of the stress of the
    /// session's digest, models, read-back and counts.
    #[test]
    fn a_compiled_simulation_as_a_plan_holds_it() {
        assert_eq!(
            prepared(compiled()),
            Ok(Prepared {
                request: SessionRequest {
                    deck: "* deck\n".to_string(),
                    ..Default::default()
                },
                session: PreparedSession {
                    digest: "d".to_string(),
                    seed: 7,
                    commands: vec!["op".to_string()],
                    plot_prefixes: vec!["operating point".to_string()],
                    mismatch_models: true,
                    shared: 3,
                    seams: vec![1, 2],
                    estimates: vec!["e".to_string()],
                    added: vec!["a".to_string()],
                    read_back: "show".to_string(),
                    mosfets: 4,
                    fingers: 2,
                    ..Default::default()
                },
                stressed: Some(StressedSession {
                    digest: "d".to_string(),
                    mismatch_models: true,
                    modules: vec![StressedModule {
                        module: "m".to_string(),
                        instances: 4,
                        scaled: 2,
                        scales: vec![0.5, 1.0],
                        ..Default::default()
                    }],
                    read_back: "show".to_string(),
                    mosfets: 4,
                    fingers: 2,
                    ..Default::default()
                }),
                probes: vec!["DUT.x".to_string()],
            })
        );
        let plain = Compiled {
            stressed: Vec::new(),
            ..compiled()
        };
        assert_eq!(prepared(plain).map(|found| found.stressed), Ok(None));
    }

    /// A count past 32 bits refused by its field, the session's first.
    #[test]
    fn a_count_past_32_bits_is_refused() {
        let past = u32::MAX as usize + 1;
        let shared = Compiled {
            shared: past,
            fingers: past,
            ..compiled()
        };
        assert_eq!(
            prepared(shared),
            Err(format!(
                "PreparedSession.shared value {past} exceeds u32 range"
            ))
        );
        let mut module = compiled();
        module.stressed[0].scaled = past;
        assert_eq!(
            prepared(module),
            Err(format!(
                "StressedModule.scaled value {past} exceeds u32 range"
            ))
        );
    }
}
