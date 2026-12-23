// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Gives a block under test the wiring that its target's `pex` states
//! (docs/internal/decisions/specs.md, "`pex` states how much of the extracted
//! wiring a target's simulations after layout have, ...").
//!
//! Reads the `BlockUnderTest` of the full extraction (`--block`) and the nets
//! that the check's loop breaks cut in it (`--breaks`, `spec_runner breaks`'s
//! `BrokenNets`), and writes the block with its wiring reduced to `--level`
//! (`--out`), or as it was where no smaller model is worth using. Of a
//! schematic with blocks below it extracted (`splice`), it reduces those that
//! `--below=<target>=<level>` name instead. The report records which
//! (`SpecReport.pex`, `ChildForm.pex`), and what the netlist then rests on
//! (`SpecReport.resting`).
//!
//! Only the cards that the simulations take change. What the check reads of
//! the layout stays the full extraction's: its LVS report, its area and its
//! coupling into sensitive nets.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::cards::card::Element;
use circuit_rust_proto::ledare::{Cards, module};
use compile_rust_proto::ledare::sim::Fixture;
use dut_rust_proto::ledare::dut::{BlockUnderTest, BrokenNets};
use ledare_params_cli::{next_flag_value, read_bytes, write_atomic};
use pdk_rust_proto::ledare::Pdk;
use reduction_model::{Level, Size};
use spec_report_rust_proto::ledare::{ChildForm, Pex, child_form, pex, spec_report};

#[cfg(test)]
#[path = "reduce_tests.rs"]
mod tests;

/// Parsed command-line arguments of `reduce`.
#[derive(Debug, PartialEq, Eq)]
struct Args {
    block: PathBuf,
    breaks: PathBuf,
    of: Of,
    out: PathBuf,
}

/// What to reduce, and to which level.
#[derive(Debug, PartialEq, Eq)]
enum Of {
    /// The block itself, extracted from its layout.
    Block(Level),
    /// Blocks below it, extracted from theirs, by their targets.
    Below(BTreeMap<String, Level>),
}

fn named(level: &str) -> Result<Level, String> {
    Level::named(level)
        .ok_or_else(|| format!("a level is reduced or aggressively_reduced, not {level:?}"))
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let (mut block, mut breaks, mut level, mut out) = (None, None, None, None);
    let mut below = BTreeMap::new();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value)),
            None => (arg.as_str(), None),
        };
        if flag == "--below" {
            let value = next_flag_value(flag, inline, &mut iter).map_err(|error| error.0)?;
            let (target, level) = value
                .rsplit_once('=')
                .ok_or_else(|| format!("--below={value} isn't --below=<target>=<level>"))?;
            if below.insert(target.to_owned(), named(level)?).is_some() {
                return Err(format!("--below names {target} twice"));
            }
            continue;
        }
        let slot = match flag {
            "--block" => &mut block,
            "--breaks" => &mut breaks,
            "--level" => &mut level,
            "--out" => &mut out,
            other => return Err(format!("unknown argument: {other}")),
        };
        let value = next_flag_value(flag, inline, &mut iter).map_err(|error| error.0)?;
        if slot.replace(value).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    let of = match level {
        Some(level) if below.is_empty() => Of::Block(named(&level)?),
        None if !below.is_empty() => Of::Below(below),
        _ => return Err("give --level, or --below of each block to reduce".to_owned()),
    };
    Ok(Args {
        block: block.ok_or("--block is required")?.into(),
        breaks: breaks.ok_or("--breaks is required")?.into(),
        of,
        out: out.ok_or("--out is required")?.into(),
    })
}

fn read<M: Message + Default>(path: &Path, label: &str) -> Result<M, String> {
    let bytes = read_bytes(path, label).map_err(|error| error.0)?;
    build_decode::decode(&bytes)
        .map_err(|error| format!("{}: invalid {label}: {error}", path.display()))
}

/// Every node that `cards`' resistors join to one of `nets`, each its wire's
/// node of its own name, and `nets` themselves.
fn whole_wires<'a>(cards: &'a Cards, nets: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    let mut held: BTreeSet<&str> = nets.into_iter().collect();
    if held.is_empty() {
        return BTreeSet::new();
    }
    let mut joined = std::collections::BTreeMap::<&str, Vec<&str>>::new();
    for card in &cards.cards {
        if let Some(Element::Resistor(resistor)) = &card.element
            && let [a, b] = resistor.nets.as_slice()
        {
            joined.entry(a).or_default().push(b);
            joined.entry(b).or_default().push(a);
        }
    }
    let mut pending: Vec<&str> = held.iter().copied().collect();
    while let Some(node) = pending.pop() {
        for &other in joined.get(node).into_iter().flatten() {
            if held.insert(other) {
                pending.push(other);
            }
        }
    }
    held.into_iter().map(str::to_owned).collect()
}

fn recorded(level: Level) -> EnumValue<pex::Level> {
    match level {
        Level::Default => pex::Level::REDUCED,
        Level::Aggressive => pex::Level::AGGRESSIVELY_REDUCED,
    }
    .into()
}

/// What a netlist whose wiring was reduced to `level` rests on, in the words
/// that a result quotes after its rating.
fn resting(level: Level, before: Size, after: Size) -> String {
    let how = match level {
        Level::Default => "reduced",
        Level::Aggressive => "aggressively reduced",
    };
    format!(
        "with its extracted wiring {how}, from {} nodes to {}",
        before.nodes, after.nodes
    )
}

/// Reduces the wiring of `fixture`'s extracted module `name` to `level`,
/// keeping the wires of the nets of `breaks` whole: what it did, and what the
/// netlist rests on by it.
fn reduce_module(
    fixture: &mut Fixture,
    pdk: &Pdk,
    name: &str,
    breaks: &BrokenNets,
    level: Level,
) -> Result<(Pex, Option<String>), String> {
    let module = fixture
        .testbench
        .as_option_mut()
        .and_then(|package| {
            package
                .modules
                .iter_mut()
                .find(|module| module.name == name)
        })
        .ok_or_else(|| format!("the block under test has no module {name}"))?;
    let cards =
        circuit_cards::body(module).ok_or_else(|| format!("{name} isn't an extracted module"))?;
    let broken = breaks
        .nets
        .iter()
        .filter(|broken| broken.module == name)
        .map(|broken| broken.net.as_str());
    let held = whole_wires(cards, broken);
    let annotated = fixture.annotated.iter().find(|a| a.module == name);
    let found = reduction_model::reduce(module, annotated, pdk, level, &held)?;
    let count = |size: usize| u32::try_from(size).map_err(|_| format!("{name} has {size} cards"));
    let pex = Pex {
        stated: recorded(level),
        used: found
            .replacement
            .as_ref()
            .map_or(pex::Level::FULL.into(), |(used, _)| recorded(*used)),
        extracted_nodes: count(found.before.nodes)?,
        extracted_cards: count(found.before.cards)?,
        simulated_nodes: count(found.after.nodes)?,
        simulated_cards: count(found.after.cards)?,
        ..Default::default()
    };
    let rests = found.replacement.map(|(used, cards)| {
        module.body = Some(module::Body::Cards(Box::new(cards)));
        resting(used, found.before, found.after)
    });
    Ok((pex, rests))
}

/// Reduces the wiring of what `of` names of `block`.
fn reduce(block: &mut BlockUnderTest, breaks: &BrokenNets, of: &Of) -> Result<(), String> {
    let name = block.report.block.clone();
    let fixture = block
        .dut
        .as_option_mut()
        .ok_or_else(|| format!("{name}: the block under test has no circuit"))?;
    let report = block.report.get_or_insert_default();
    let named = |why: String| format!("{name}: {why}");
    match of {
        Of::Block(level) => {
            if report.netlist.as_known() != Some(spec_report::Netlist::EXTRACTED) {
                return Err(named(
                    "only a block extracted from its layout has wiring to reduce".to_owned(),
                ));
            }
            let top = fixture.testbench.top.clone();
            let (pex, rests) =
                reduce_module(fixture, &block.pdk, &top, breaks, *level).map_err(named)?;
            report.pex = MessageField::some(pex);
            report.resting.extend(rests);
        }
        Of::Below(levels) => {
            let mut below = Below {
                levels,
                reduced: BTreeMap::new(),
                resting: Vec::new(),
            };
            below
                .walk(fixture, &block.pdk, breaks, &mut report.child_forms, "")
                .map_err(named)?;
            report.resting.extend(below.resting);
        }
    }
    Ok(())
}

/// The reductions of blocks below a schematic, each module's once however
/// many places have it.
struct Below<'a> {
    levels: &'a BTreeMap<String, Level>,
    reduced: BTreeMap<String, (Level, Pex, Option<String>)>,
    resting: Vec<String>,
}

impl Below<'_> {
    /// Reduces each extracted block of `forms` that has a level, and records
    /// it there and in what the report rests on, by its place, `above` and
    /// its field.
    fn walk(
        &mut self,
        fixture: &mut Fixture,
        pdk: &Pdk,
        breaks: &BrokenNets,
        forms: &mut [ChildForm],
        above: &str,
    ) -> Result<(), String> {
        for form in forms {
            if form.unplaced {
                continue;
            }
            let place = format!("{above}{}: ", form.field);
            if form.form != child_form::Form::EXTRACTED {
                self.walk(fixture, pdk, breaks, &mut form.children, &place)?;
                continue;
            }
            let Some(&level) = self.levels.get(&form.target) else {
                continue;
            };
            let (pex, rests) = match self.reduced.get(&form.module) {
                Some((at, pex, rests)) if *at == level => (pex.clone(), rests.clone()),
                Some((at, _, _)) => {
                    return Err(format!(
                        "{} is one netlist of two targets, one of them {}, whose wiring \
                         `pex_overrides` states at two levels, {:?} and {:?}: state one for both",
                        form.module,
                        form.target,
                        at.name(),
                        level.name()
                    ));
                }
                None => {
                    let (pex, rests) = reduce_module(fixture, pdk, &form.module, breaks, level)?;
                    self.reduced
                        .insert(form.module.clone(), (level, pex.clone(), rests.clone()));
                    (pex, rests)
                }
            };
            form.pex = MessageField::some(pex);
            if let Some(rests) = rests {
                form.resting.push(rests.clone());
                self.resting.push(format!("{place}{rests}"));
            }
        }
        Ok(())
    }
}

fn run(args: &Args) -> Result<(), String> {
    let mut block: BlockUnderTest = read(&args.block, "BlockUnderTest")?;
    let breaks: BrokenNets = read(&args.breaks, "BrokenNets")?;
    reduce(&mut block, &breaks, &args.of)?;
    write_atomic(&args.out, &dut_records::encode_block_under_test(block)).map_err(|error| error.0)
}

fn main() -> ExitCode {
    match parse_args(env::args().skip(1)).and_then(|args| run(&args)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
