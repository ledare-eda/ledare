// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Gives a block under test the wiring that its target's `pex` states
//! (docs/internal/decisions/specs.md, "`pex` states how much of the extracted
//! wiring a target's simulations after layout have, ...").
//!
//! Reads the `BlockUnderTest` of the full extraction (`--block`) and the nets
//! that the check's loop breaks cut in it (`--breaks`, `spec_runner breaks`'s
//! `BrokenNets`), and writes the block with its wiring reduced to `--level`
//! (`--out`), or as it was where no smaller model is worth using. The report
//! records which (`SpecReport.pex`), and what the netlist then rests on
//! (`SpecReport.resting`).
//!
//! Only the cards that the simulations take change. What the check reads of
//! the layout stays the full extraction's: its LVS report, its area and its
//! coupling into sensitive nets.

use std::collections::BTreeSet;
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::cards::card::Element;
use circuit_rust_proto::ledare::{Cards, module};
use dut_rust_proto::ledare::dut::{BlockUnderTest, BrokenNets};
use ledare_params_cli::{next_flag_value, read_bytes, write_atomic};
use reduction_model::{Level, Size};
use spec_report_rust_proto::ledare::{Pex, pex, spec_report};

#[cfg(test)]
#[path = "reduce_tests.rs"]
mod tests;

/// Parsed command-line arguments of `reduce`.
#[derive(Debug, PartialEq, Eq)]
struct Args {
    block: PathBuf,
    breaks: PathBuf,
    level: Level,
    out: PathBuf,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let (mut block, mut breaks, mut level, mut out) = (None, None, None, None);
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value)),
            None => (arg.as_str(), None),
        };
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
    let level = level.ok_or("--level is required")?;
    Ok(Args {
        block: block.ok_or("--block is required")?.into(),
        breaks: breaks.ok_or("--breaks is required")?.into(),
        level: Level::named(&level)
            .ok_or_else(|| format!("--level is reduced or aggressively_reduced, not {level:?}"))?,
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

/// Reduces the wiring of `block`, extracted from its layout, to `level`,
/// keeping the wires of the nets of `breaks` whole.
fn reduce(block: &mut BlockUnderTest, breaks: &BrokenNets, level: Level) -> Result<(), String> {
    let name = block.report.block.clone();
    if block.report.netlist.as_known() != Some(spec_report::Netlist::EXTRACTED) {
        return Err(format!(
            "{name}: only a block extracted from its layout has wiring to reduce"
        ));
    }
    let fixture = block
        .dut
        .as_option_mut()
        .ok_or_else(|| format!("{name}: the block under test has no circuit"))?;
    let package = fixture
        .testbench
        .as_option_mut()
        .ok_or_else(|| format!("{name}: the block under test has no package"))?;
    let top = package
        .modules
        .iter_mut()
        .find(|module| module.name == package.top)
        .ok_or_else(|| format!("{name}: the package has no module {}", package.top))?;
    let cards = circuit_cards::body(top)
        .ok_or_else(|| format!("{name}: {} isn't an extracted module", top.name))?;
    if let Some(other) = breaks.nets.iter().find(|broken| broken.module != top.name) {
        return Err(format!(
            "{name}: a loop breaks in {}, which isn't the extracted module {}",
            other.module, top.name
        ));
    }
    let held = whole_wires(cards, breaks.nets.iter().map(|broken| broken.net.as_str()));
    let annotated = fixture.annotated.iter().find(|a| a.module == top.name);
    let found = reduction_model::reduce(top, annotated, &block.pdk, level, &held)
        .map_err(|why| format!("{name}: {why}"))?;
    let report = block.report.get_or_insert_default();
    let count = |size: usize| u32::try_from(size).map_err(|_| format!("{name}: {size} cards"));
    report.pex = MessageField::some(Pex {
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
    });
    if let Some((used, cards)) = found.replacement {
        report
            .resting
            .push(resting(used, found.before, found.after));
        top.body = Some(module::Body::Cards(Box::new(cards)));
    }
    Ok(())
}

fn run(args: &Args) -> Result<(), String> {
    let mut block: BlockUnderTest = read(&args.block, "BlockUnderTest")?;
    let breaks: BrokenNets = read(&args.breaks, "BrokenNets")?;
    reduce(&mut block, &breaks, args.level)?;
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
