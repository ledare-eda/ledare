// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sequence of a session's deck's analyses, as the deck runs them, which
//! its request states (request.proto, `SessionRequest.analyses` and
//! `captures`) and to which the solve program binds ngspice's statements,
//! command by command (proposals/done/looks.md, "What the solve program writes").
//! A request lists its plots' files, which isn't the order that its deck runs
//! in: a deck runs seed by seed, a merged one runs its members within each
//! part that they share, and a noise analysis writes two files. So the
//! compile program reads the order of its session's own deck, as it wrote
//! it: each analysis's command and the plots that its output commands write,
//! up to `ledare_end`, which ends them (`deck_words::ENDED`); each seed,
//! which `setseed` sets; each reading of the circuit, which ngspice reads at
//! its start and again at each `mc_source`; and each capture of the
//! operating point that a reading keeps after a member's analyses, which
//! isn't in the sequence, as its statements go to its own log. A plot's
//! member is the prefix of its file's name that a merged session gives it,
//! `m<position>_`, of none 0.

use request_rust_proto::ledare::toolbox::ngspice::{Analysis, Capture, Output};

/// The deck's analyses, in the order in which it runs them, and its captures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sequence {
    pub analyses: Vec<Analysis>,
    pub captures: Vec<Capture>,
}

/// The command that `line` runs, where it is an analysis of the deck's own,
/// as ngspice names its start and its outcome: `op`, of no operand, and the
/// lines of `dc`, `ac`, `tran` and `noise` that the compiler writes. The
/// capture's `op` sends its messages to its log, and is no such line.
fn analysis(line: &str) -> Option<&'static str> {
    if line == deck_words::OP {
        Some("op")
    } else if deck_words::is_dc(line) {
        Some("dc")
    } else if deck_words::is_ac(line) {
        Some("ac")
    } else if deck_words::is_tran(line) {
        Some("tran")
    } else if deck_words::is_noise(line) {
        Some("noise")
    } else {
        None
    }
}

/// The file that `line`, a write of a plot (`deck_words::write_plot`) or the
/// capture's setting of its operating point's file
/// (`deck_words::set_point`), writes: its path's name past the session's
/// directory, `@LEDARE_OUTPUT@/`.
fn written(line: &str, words: usize) -> Option<&str> {
    let path = line.split(' ').nth(words)?;
    path.strip_prefix(deck_words::OUTPUT)?.strip_prefix('/')
}

/// The position of the member of a merged session whose file `name` is,
/// by its prefix `m<position>_` (`deck_words::member`), 0 of a file of no
/// prefix, a session of one.
fn member(name: &str) -> u32 {
    name.strip_prefix('m')
        .and_then(|rest| rest.split_once('_'))
        .filter(|(digits, _)| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|(digits, _)| digits.parse().ok())
        .unwrap_or(0)
}

/// The sequence of `deck`'s analyses and captures, each plot by its
/// output's position in `outputs`, the request's; or why the deck isn't one
/// that the compiler writes: an analysis that starts before the last's output
/// commands end, an end of none, an analysis that writes no plot or the plots
/// of two members, a plot of a file that the request doesn't name or that
/// isn't a plot, and a plot of the request's that no analysis or capture
/// writes, or two do.
pub fn sequence(deck: &str, outputs: &[Output]) -> Result<Sequence, String> {
    let position = |name: &str| -> Result<u32, String> {
        let at = outputs
            .iter()
            .position(|output| output.name == name)
            .ok_or_else(|| format!("the deck writes {name}, which its request doesn't name"))?;
        if outputs[at].kind.as_known()
            != Some(request_rust_proto::ledare::toolbox::ngspice::output::Kind::PLOT)
        {
            return Err(format!("the deck writes {name} as a plot, which it isn't"));
        }
        u32::try_from(at).map_err(|_| format!("{name} is past the outputs that a request holds"))
    };
    let mut found = Sequence::default();
    let mut seed: u32 = 0;
    let mut reading: u32 = 0;
    let mut open: Option<Analysis> = None;
    let mut control = false;
    for line in deck.lines() {
        if line == deck_words::CONTROL {
            control = true;
            continue;
        }
        if line == deck_words::ENDC {
            control = false;
            continue;
        }
        if !control {
            continue;
        }
        if line == deck_words::MC_SOURCE {
            reading += 1;
        } else if deck_words::is_setseed(line) {
            seed = line
                .split(' ')
                .nth(1)
                .and_then(|word| word.parse().ok())
                .ok_or_else(|| format!("{line:?} sets no seed"))?;
        } else if let Some(command) = analysis(line) {
            if let Some(before) = &open {
                return Err(format!(
                    "the deck runs {line:?} before the output commands of its {} before it end",
                    before.command
                ));
            }
            open = Some(Analysis {
                command: command.to_string(),
                seed,
                reading,
                ..Default::default()
            });
        } else if deck_words::is_write_plot(line) {
            let Some(analysis) = &mut open else {
                return Err(format!("the deck runs {line:?} after no analysis"));
            };
            let name = written(line, 1).ok_or_else(|| format!("{line:?} writes no file"))?;
            if !analysis.plots.is_empty() && member(name) != analysis.member {
                return Err(format!(
                    "an analysis of the deck writes the plots of two members, {name} among them"
                ));
            }
            analysis.member = member(name);
            analysis.plots.push(position(name)?);
        } else if line == deck_words::ENDED {
            let Some(analysis) = open.take() else {
                return Err("the deck ends the output commands of no analysis".to_string());
            };
            if analysis.plots.is_empty() {
                return Err(format!(
                    "an analysis of the deck, its {}, writes no plot",
                    analysis.command
                ));
            }
            found.analyses.push(analysis);
        } else if deck_words::is_set_point(line) {
            let name = written(line, 3).ok_or_else(|| format!("{line:?} names no file"))?;
            found.captures.push(Capture {
                member: member(name),
                seed,
                reading,
                plot: position(name)?,
                follows: u32::try_from(found.analyses.len())
                    .map_err(|_| "a deck of more analyses than a request holds".to_string())?,
                ..Default::default()
            });
        }
    }
    if let Some(analysis) = open {
        return Err(format!(
            "the output commands of the deck's last analysis, its {}, don't end",
            analysis.command
        ));
    }
    // Each plot of the request is an analysis's or a capture's, once.
    let mut owned = vec![0usize; outputs.len()];
    for at in found
        .analyses
        .iter()
        .flat_map(|analysis| analysis.plots.iter())
        .chain(found.captures.iter().map(|capture| &capture.plot))
    {
        owned[*at as usize] += 1;
    }
    for (output, count) in outputs.iter().zip(owned) {
        let plot = output.kind.as_known()
            == Some(request_rust_proto::ledare::toolbox::ngspice::output::Kind::PLOT);
        if plot && count != 1 {
            return Err(format!(
                "the deck writes the plot {} {count} times as an analysis's or a capture's",
                output.name
            ));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use buffa::EnumValue;
    use request_rust_proto::ledare::toolbox::ngspice::output::Kind;

    fn plot(name: &str) -> Output {
        Output {
            name: name.to_string(),
            kind: EnumValue::from(Kind::PLOT),
            ..Default::default()
        }
    }

    fn listing(name: &str) -> Output {
        Output {
            name: name.to_string(),
            kind: EnumValue::from(Kind::LISTING),
            ..Default::default()
        }
    }

    /// A capture's lines of the member's file prefix `member` and seed
    /// `seed`, as the compiler writes them, but their options.
    fn captured(member: &str, seed: u32) -> String {
        format!(
            "destroy all\nset ledare_status = $sim_status\n\
             set ledare_point = @LEDARE_OUTPUT@/{member}{seed}_op.raw\n\
             set ledare_listed = @LEDARE_OUTPUT@/{member}{seed}_devices.show\n\
             op >& ledare_capture.log\nif $sim_status = 0\nwrite $ledare_point all\nelse\n\
             end\nset sim_status = $ledare_status\n\
             unset ledare_status ledare_point ledare_listed\n"
        )
    }

    #[test]
    fn a_merged_deck_of_seeds_runs_each_members_analyses_within_each_seed() {
        // Two members, each an operating point and a noise analysis, of
        // seeds 1 and 2, each seed a reading of its own.
        let write = |name: &str| deck_words::write_plot(&format!("@LEDARE_OUTPUT@/{name}"));
        let noise = deck_words::noise("a", "V1", 10, 1.0, 1e6);
        let mut deck = String::from("* t\nV1 a 0 1\n.control\nset filetype=binary\n");
        let mut outputs = Vec::new();
        for seed in [1, 2] {
            deck.push_str(&format!(
                "{}\nmc_source\nsave v(a)\n",
                deck_words::setseed(seed)
            ));
            for member in ["m0_", "m1_"] {
                deck.push_str(&format!(
                    "destroy all\noption reltol=1e-6\nop\n{}\nledare_end\ndestroy all\n\
                     option reltol=1e-3\nunset sqrnoise\noption sparse\n{noise}\noption klu\n\
                     setplot previous\n{}\nsetplot next\n{}\nledare_end\n",
                    write(&format!("{member}{seed}_0.raw")),
                    write(&format!("{member}{seed}_1.raw")),
                    write(&format!("{member}{seed}_1_noise.raw")),
                ));
                deck.push_str(&captured(member, seed));
                outputs.push(plot(&format!("{member}{seed}_0.raw")));
                outputs.push(plot(&format!("{member}{seed}_1.raw")));
                outputs.push(plot(&format!("{member}{seed}_1_noise.raw")));
                outputs.push(plot(&format!("{member}{seed}_op.raw")));
                outputs.push(listing(&format!("{member}{seed}_devices.show")));
            }
        }
        deck.push_str(".endc\n.end\n");
        let found = sequence(&deck, &outputs).expect("a sequence");
        let analyses: Vec<(&str, u32, u32, u32, Vec<&str>)> = found
            .analyses
            .iter()
            .map(|analysis| {
                (
                    analysis.command.as_str(),
                    analysis.member,
                    analysis.seed,
                    analysis.reading,
                    analysis
                        .plots
                        .iter()
                        .map(|at| outputs[*at as usize].name.as_str())
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            analyses,
            vec![
                ("op", 0, 1, 1, vec!["m0_1_0.raw"]),
                ("noise", 0, 1, 1, vec!["m0_1_1.raw", "m0_1_1_noise.raw"]),
                ("op", 1, 1, 1, vec!["m1_1_0.raw"]),
                ("noise", 1, 1, 1, vec!["m1_1_1.raw", "m1_1_1_noise.raw"]),
                ("op", 0, 2, 2, vec!["m0_2_0.raw"]),
                ("noise", 0, 2, 2, vec!["m0_2_1.raw", "m0_2_1_noise.raw"]),
                ("op", 1, 2, 2, vec!["m1_2_0.raw"]),
                ("noise", 1, 2, 2, vec!["m1_2_1.raw", "m1_2_1_noise.raw"]),
            ]
        );
        let captures: Vec<(u32, u32, u32, &str, u32)> = found
            .captures
            .iter()
            .map(|capture| {
                (
                    capture.member,
                    capture.seed,
                    capture.reading,
                    outputs[capture.plot as usize].name.as_str(),
                    capture.follows,
                )
            })
            .collect();
        assert_eq!(
            captures,
            vec![
                (0, 1, 1, "m0_1_op.raw", 2),
                (1, 1, 1, "m1_1_op.raw", 4),
                (0, 2, 2, "m0_2_op.raw", 6),
                (1, 2, 2, "m1_2_op.raw", 8),
            ]
        );
    }

    #[test]
    fn a_break_runs_each_of_its_runs_as_an_analysis_of_its_own() {
        let ac = deck_words::ac(10, 1.0, 1e6);
        let deck = format!(
            "* t\n.control\nsave v(a)\ndestroy all\nalter VS acmag = 1\n{ac}\n\
             write @LEDARE_OUTPUT@/0_0.raw all\nledare_end\ndestroy all\nalter VS acmag = 0\n\
             {ac}\nwrite @LEDARE_OUTPUT@/0_0_shunt.raw all\nledare_end\n.endc\n.end\n"
        );
        let outputs = [plot("0_0.raw"), plot("0_0_shunt.raw")];
        let found = sequence(&deck, &outputs).expect("a sequence");
        assert_eq!(
            found
                .analyses
                .iter()
                .map(|analysis| (analysis.command.as_str(), analysis.plots.clone()))
                .collect::<Vec<_>>(),
            vec![("ac", vec![0]), ("ac", vec![1])]
        );
    }

    #[test]
    fn a_deck_whose_analyses_and_plots_dont_pair_is_refused() {
        let outputs = [plot("0_0.raw"), plot("0_1.raw")];
        for (deck, said) in [
            (
                "op\nwrite @LEDARE_OUTPUT@/0_0.raw all\nop\nwrite @LEDARE_OUTPUT@/0_1.raw all\nledare_end\n",
                "the deck runs \"op\" before the output commands of its op before it end",
            ),
            (
                "ledare_end\n",
                "the deck ends the output commands of no analysis",
            ),
            (
                "op\nledare_end\n",
                "an analysis of the deck, its op, writes no plot",
            ),
            (
                "op\nwrite @LEDARE_OUTPUT@/0_0.raw all\n",
                "the output commands of the deck's last analysis, its op, don't end",
            ),
            (
                "op\nwrite @LEDARE_OUTPUT@/0_2.raw all\nledare_end\n",
                "the deck writes 0_2.raw, which its request doesn't name",
            ),
            (
                "op\nwrite @LEDARE_OUTPUT@/0_0.raw all\nledare_end\n",
                "the deck writes the plot 0_1.raw 0 times as an analysis's or a capture's",
            ),
            (
                "op\nwrite @LEDARE_OUTPUT@/0_0.raw all\nwrite @LEDARE_OUTPUT@/0_0.raw all\n\
                 ledare_end\nop\nwrite @LEDARE_OUTPUT@/0_1.raw all\nledare_end\n",
                "the deck writes the plot 0_0.raw 2 times as an analysis's or a capture's",
            ),
        ] {
            let deck = format!("* t\n.control\n{deck}.endc\n.end\n");
            assert_eq!(sequence(&deck, &outputs), Err(said.to_string()), "{deck}");
        }
        let two = [plot("m0_0_0.raw"), plot("m1_0_0.raw")];
        assert_eq!(
            sequence(
                "* t\n.control\nop\nwrite @LEDARE_OUTPUT@/m0_0_0.raw all\n\
                 write @LEDARE_OUTPUT@/m1_0_0.raw all\nledare_end\n.endc\n.end\n",
                &two
            ),
            Err(
                "an analysis of the deck writes the plots of two members, m1_0_0.raw among them"
                    .to_string()
            )
        );
    }
}
