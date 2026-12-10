// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! Regression tests of klu_btf_mna_matching.patch: KLU's BTF transversal
//! matches each zero-diagonal column with a twin, as an MNA preorder does,
//! and each other column with its own diagonal, before it searches any
//! augmenting path (third_party/ngspice/README.md, "Patches").
//!
//! Under `set ngdebug`, the patched SMPpreOrder states how many columns the
//! transversal matched off their own diagonal, how many of those are outside a
//! swap of a source's branch with its terminal, and the work that BTF counted.
//! The tests hold the count outside swaps at 0, and require every run to
//! complete its transient, as analysis_status.patch states (`ledare-status:
//! tran completed`):
//!
//! - The reproducer, klu_btf_mna_matching_repro.cir, an RC mesh whose
//!   testbench has fd_ota's five source-only nodes, in its own and eight
//!   shuffled card orders: every ordering keeps 20 columns off its diagonal,
//!   the swaps of its ten sources, and KLU's non-zeros stay within 2 %
//!   (1,041 to 1,045, AMD's own tie-breaking). Without the patch, the
//!   orderings take 1,220 to 1,679, six of them escalating to
//!   `Common->tol = 0.5`.
//! - A floating VCVS stacked on a grounded voltage source, whose control pin a
//!   mesh reaches from its other terminal, with either terminal numbered first
//!   and its cards shuffled: both numberings factor into the same non-zeros.
//!   Without the patch, numbering `a` first sends the transversal through the
//!   mesh (8,183 to 21,044 non-zeros against 7,244 to 7,926), and so did giving
//!   every node a diagonal, the earlier version of this patch.
//! - A `.nodeset` on a node that only a source touches, and `gshunt` after gmin
//!   stepping, act as in stock KLU: the patch adds no matrix entry.
//! - A reference source in parallel with a VCVS whose current a CCCS feeds back
//!   solves: the pre-match leaves one branch without a twin, and only an
//!   augmenting path that moves columns the pre-match put on their diagonals
//!   matches it, so locking the pre-match's pairs would leave it singular.
//! - A rank-deficient transconductance network states its structural rank,
//!   not swap counts of a permutation that btf_order completed.
//! - An array of floating 0 V current probes, each of whose branches has two
//!   twins, so that the pre-match falls back to one pair at a time: eight
//!   times the cells take no more than 10 times BTF's work, a count of the
//!   entries examined that no other process's load moves (8.0 times with the
//!   patch; the patch's first, quadratic pre-match, counted alike, took 63.9
//!   times).
//! - btf_maxtrans at a caller's work limit, which no deck can set, in
//!   klu_btf_mna_matching_unit_test.c: a pre-match that spends the limit
//!   reports it, as KLU's augmenting search does.

use std::path::PathBuf;
use std::process::Command;

/// The orderings of the reproducer: its own and eight shuffles.
const SEEDS: [u64; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 8];

/// The largest ratio of the most to the fewest non-zeros across orderings.
const SPREAD: f64 = 1.02;

fn runfile(variable: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is unset"));
    runfiles::rlocation!(runfiles, &path).unwrap_or_else(|| panic!("no runfile {path}"))
}

fn scratch(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let directory = root.join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

/// What ngspice wrote: its exit status, output and errors.
struct Ran {
    succeeded: bool,
    output: String,
    errors: String,
}

/// Runs `deck` with analysis_status.patch's statements on (LEDARE_STATUS).
fn ngspice(deck: &str, name: &str) -> Ran {
    let directory = scratch(name);
    std::fs::write(directory.join("deck.cir"), deck).expect("deck");
    let mut command = Command::new(runfile("NGSPICE_RLOCATION"));
    command
        .args(["-b", "deck.cir"])
        .current_dir(&directory)
        .env("HOME", &directory)
        .env("LEDARE_STATUS", "1");
    if std::env::var_os("RUNFILES_DIR").is_none()
        && let Some(source) = std::env::var_os("TEST_SRCDIR")
    {
        command.env("RUNFILES_DIR", source);
    }
    let ran = command.output().expect("ngspice runs");
    Ran {
        succeeded: ran.status.success(),
        output: String::from_utf8_lossy(&ran.stdout).into_owned(),
        errors: String::from_utf8_lossy(&ran.stderr).into_owned(),
    }
}

/// xorshift64*, for shuffles and values that repeat on every machine.
struct Draws(u64);

impl Draws {
    fn new(seed: u64) -> Self {
        Draws(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// A value in `[low, high)`.
    fn uniform(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * ((self.next() >> 11) as f64 / (1u64 << 53) as f64)
    }
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, (self.next() % (i as u64 + 1)) as usize);
        }
    }
}

/// The reproducer with its subcircuit's cards in the order of `seed`: as
/// written for 0, otherwise shuffled.
fn ordered(deck: &str, seed: u64) -> String {
    let mut lines: Vec<&str> = deck.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.starts_with(".subckt mesh"))
        .expect(".subckt")
        + 1;
    let end = lines
        .iter()
        .position(|line| line.starts_with(".ends mesh"))
        .expect(".ends");
    if seed != 0 {
        Draws::new(seed).shuffle(&mut lines[start..end]);
    }
    lines.join("\n") + "\n"
}

/// A floating VCVS `E1` from `a` to `b`, stacked on the grounded source `V2`
/// at `a`, whose control pin `cp` a resistive mesh reaches from `b`. Its
/// cards start with `a`'s resistor where `a_first`, so that `a` is numbered
/// before the mesh and `b`, and end with it otherwise; the mesh's cards are
/// shuffled by `seed` (0: as drawn).
fn floating_vcvs(a_first: bool, seed: u64) -> String {
    const N: usize = 20;
    let mut values = Draws::new(1234);
    let mut mesh = Vec::new();
    for i in 0..N {
        for j in 0..N {
            if j + 1 < N {
                mesh.push(format!(
                    "RH{i}_{j} g{i}_{j} g{i}_{} {:.4}",
                    j + 1,
                    values.uniform(0.1, 1000.0)
                ));
            }
            if i + 1 < N {
                mesh.push(format!(
                    "RV{i}_{j} g{i}_{j} g{}_{j} {:.4}",
                    i + 1,
                    values.uniform(0.1, 1000.0)
                ));
            }
            mesh.push(format!(
                "CG{i}_{j} g{i}_{j} 0 {:.3}f",
                values.uniform(0.1, 2.0)
            ));
        }
    }
    mesh.push("RB b g0_0 10".to_string());
    mesh.push(format!("RCP g{}_{} cp 10", N - 1, N - 1));
    if seed != 0 {
        Draws::new(seed).shuffle(&mut mesh);
    }
    let a = vec!["R_a a 0 1k".to_string()];
    let body = if a_first {
        [a, mesh].concat()
    } else {
        [mesh, a].concat()
    };
    format!(
        "* floating VCVS on a grounded source, its control reached through a mesh\n.options klu\n{}\n\
         R_cp cp 0 1k\nE1 a b cp 0 1\nV2 a 0 DC 1 PWL(0 1 0.5n 1 0.55n 0.5)\n\
         .control\nset ngdebug\ntran 10p 2n\nrusage all\n.endc\n.end\n",
        body.join("\n")
    )
}

/// The deck with `set ngdebug` on, for the transversal's statement.
fn debugged(deck: &str) -> String {
    deck.replacen(".control\n", ".control\nset ngdebug\n", 1)
}

/// The transversal's statement, after its prefix.
fn statement(ran: &Ran) -> &str {
    ran.errors
        .lines()
        .find_map(|line| line.strip_prefix("KLU BTF transversal: "))
        .unwrap_or_else(|| panic!("no transversal statement in:\n{}", ran.errors))
}

/// The work that BTF counted, from the end of the transversal's statement.
fn btf_work(ran: &Ran) -> f64 {
    statement(ran)
        .rsplit_once("; BTF work ")
        .and_then(|(_, work)| work.trim().parse().ok())
        .unwrap_or_else(|| panic!("no BTF work in:\n{}", ran.errors))
}

/// KLU's non-zeros and the transversal's columns off their diagonal (all,
/// and outside swaps) of a run whose transient completed.
fn factored(ran: &Ran) -> (u64, u64, u64) {
    assert!(
        ran.succeeded,
        "ngspice failed:\n{}\n{}",
        ran.output, ran.errors
    );
    let statuses: Vec<&str> = ran
        .errors
        .lines()
        .filter(|line| line.starts_with("ledare-status: tran"))
        .collect();
    assert_eq!(
        statuses,
        [
            "ledare-status: tran started",
            "ledare-status: tran completed"
        ],
        "the transient didn't complete:\n{}",
        ran.errors
    );
    let nonzeros = ran
        .output
        .lines()
        .find(|line| line.trim_start().starts_with("Circuit total non-zeroes"))
        .and_then(|line| line.rsplit('=').next()?.trim().parse().ok())
        .unwrap_or_else(|| panic!("no non-zeroes in:\n{}", ran.output));
    // "KLU BTF transversal: <off> of <n> columns off their diagonal, <k> of
    // them outside swaps; BTF work <w>"
    let counts = statement(ran).split(';').next().unwrap_or_default();
    let words: Vec<&str> = counts.split_whitespace().collect();
    let off = words[0].parse().expect("columns off the diagonal");
    let outside = words[words.len() - 5]
        .parse()
        .expect("columns outside swaps");
    (nonzeros, off, outside)
}

#[test]
fn reproducer_orderings_swap_only_sources_and_keep_their_nonzeros() {
    let deck = std::fs::read_to_string(runfile("REPRO_RLOCATION")).expect("reproducer");
    let mut counts = Vec::new();
    for seed in SEEDS {
        let (nonzeros, off, outside) = factored(&ngspice(
            &debugged(&ordered(&deck, seed)),
            &format!("order_{seed}"),
        ));
        assert_eq!(
            (off, outside),
            (20, 0),
            "ordering {seed}: columns off their diagonal, and of them outside swaps"
        );
        counts.push(nonzeros);
    }
    let (least, most) = (*counts.iter().min().unwrap(), *counts.iter().max().unwrap());
    assert!(
        most as f64 <= SPREAD * least as f64,
        "KLU's non-zeros across orderings {counts:?} spread {:.3}, above {SPREAD}",
        most as f64 / least as f64
    );
}

#[test]
fn a_floating_vcvs_factors_alike_whichever_terminal_comes_first() {
    for seed in [0, 1, 2, 3, 4] {
        let a_first = factored(&ngspice(
            &floating_vcvs(true, seed),
            &format!("a_first_{seed}"),
        ));
        let b_first = factored(&ngspice(
            &floating_vcvs(false, seed),
            &format!("b_first_{seed}"),
        ));
        assert_eq!(
            (a_first.1, a_first.2),
            (4, 0),
            "ordering {seed}, a first: columns off their diagonal, and of them outside swaps"
        );
        assert_eq!(
            a_first, b_first,
            "ordering {seed}: non-zeros and transversal with a first, and with b first"
        );
    }
}

#[test]
fn a_nodeset_on_a_source_only_node_is_refused_as_in_stock_klu() {
    let ran = ngspice(
        "* nodeset on a node that only a source touches\n.options klu\nV1 s 0 1\n\
         .nodeset v(s)=0.5\n.control\nop\nprint v(s)\n.endc\n.end\n",
        "nodeset",
    );
    assert!(
        ran.output
            .contains("Please specify an existing element for .nodeset")
            || ran
                .errors
                .contains("Please specify an existing element for .nodeset"),
        "expected KLU to refuse the nodeset:\n{}\n{}",
        ran.output,
        ran.errors
    );
    assert!(
        ran.errors.contains("ledare-status: op aborted"),
        "expected the operating point to abort:\n{}",
        ran.errors
    );
}

#[test]
fn gshunt_leaves_a_source_only_node_unshunted_as_in_stock_klu() {
    let ran = ngspice(
        "* gshunt after gmin stepping\n.options klu gshunt=0.001 noopiter\nV1 s 0 1\n\
         .control\nop\nprint i(V1)\n.endc\n.end\n",
        "gshunt",
    );
    let current: f64 = ran
        .output
        .lines()
        .find_map(|line| line.trim().strip_prefix("i(v1) = "))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or_else(|| panic!("no i(v1) in:\n{}\n{}", ran.output, ran.errors));
    assert_eq!(current, 0.0, "gshunt reached the node that only V1 touches");
}

/// A deck's lines of `print`, `name = value`, as numbers.
fn printed(ran: &Ran, name: &str) -> f64 {
    ran.output
        .lines()
        .find_map(|line| line.trim().strip_prefix(&format!("{name} = ")))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or_else(|| panic!("no {name} in:\n{}\n{}", ran.output, ran.errors))
}

/// An operating point that completed, as analysis_status.patch states.
fn op_completed(ran: &Ran) {
    let statuses: Vec<&str> = ran
        .errors
        .lines()
        .filter(|line| line.starts_with("ledare-status: op"))
        .collect();
    assert_eq!(
        statuses,
        ["ledare-status: op started", "ledare-status: op completed"],
        "the operating point didn't complete:\n{}\n{}",
        ran.output,
        ran.errors
    );
}

#[test]
fn a_current_feedback_deck_reroutes_prematched_columns() {
    // V2 and E1 both hold `a`: one of their branches takes `a` as its twin,
    // and the other has none left. Its column also has an entry in `d`'s row
    // (F1 feeds E1's current into `d`), so the augmenting path runs through
    // `d` and `cp`, which the pre-match put on their diagonals, to E1's free
    // row.
    let ran = ngspice(
        "* reference source and current-fed-back VCVS in parallel\n.options klu\n\
         Ra a 0 1k\nRc cp 0 1k\nRp cp d 1k\nV2 a 0 1\nE1 a 0 cp 0 2\nF1 d 0 E1 0.1\n\
         .control\nset ngdebug\nop\nprint v(a) v(cp) v(d) i(E1) i(V2)\n.endc\n.end\n",
        "reroute",
    );
    op_completed(&ran);
    assert!(
        ran.errors
            .contains("KLU BTF transversal: 5 of 5 columns off their diagonal"),
        "expected a complete matching:\n{}",
        ran.errors
    );
    for (name, expected) in [
        ("v(a)", 1.0),
        ("v(cp)", 0.5),
        ("v(d)", 1.0),
        ("i(e1)", -5e-3),
        ("i(v2)", 4e-3),
    ] {
        let value = printed(&ran, name);
        assert!(
            (value - expected).abs() <= 1e-9 * expected.abs(),
            "{name} = {value}, expected {expected}"
        );
    }
}

#[test]
fn an_incomplete_matching_states_its_structural_rank() {
    let ran = ngspice(
        "* rank-deficient transconductance network\n.options klu\n\
         Ia a 0 0\nIb b 0 0\nIc c 0 0\nId d 0 0\n\
         G1 a 0 d 0 1m\nG2 b 0 c 0 1m\nG3 c 0 d 0 1m\nG4 d 0 a 0 1m\nG5 d 0 b 0 1m\n\
         .control\nset ngdebug\nop\n.endc\n.end\n",
        "singular",
    );
    assert!(
        ran.errors
            .contains("KLU BTF transversal: structural rank 3 of 4, the matching incomplete"),
        "expected the structural rank:\n{}",
        ran.errors
    );
}

/// `cells` floating 0 V current probes, each between a resistor from the
/// supply and a resistor to ground.
fn probe_array(cells: usize) -> String {
    let mut deck = String::from(
        "* floating current probes in a resistively fed array\n.options klu\nVdd supply 0 1\n",
    );
    for i in 0..cells {
        deck.push_str(&format!(
            "Rfeed{i} supply a{i} 1k\nRload{i} b{i} 0 1k\nVprobe{i} a{i} b{i} 0\n"
        ));
    }
    deck.push_str(".control\nset ngdebug\nop\n.endc\n.end\n");
    deck
}

/// BTF's work on the probe array, of an operating point that completed.
fn array_work(cells: usize) -> f64 {
    let ran = ngspice(&probe_array(cells), &format!("array_{cells}"));
    op_completed(&ran);
    btf_work(&ran)
}

#[test]
fn the_prematch_takes_linear_work_on_an_array_of_floating_probes() {
    // 17 entries a cell, so 8.0 times; the first, quadratic pre-match counted
    // 14,023,003 and 896,184,003, 63.9 times.
    let small = array_work(2_000);
    let large = array_work(16_000);
    assert!(
        large <= 10.0 * small,
        "8 times the cells took {large} of BTF's work against {small}, {:.1} times",
        large / small
    );
}

#[test]
fn a_prematch_that_spends_the_work_limit_reports_it() {
    let ran = Command::new(runfile("UNIT_TEST_RLOCATION"))
        .output()
        .expect("the unit test runs");
    let output = String::from_utf8_lossy(&ran.stdout);
    assert!(
        ran.status.success() && output.ends_with("PASSED\n"),
        "klu_btf_mna_matching_unit_test failed:\n{output}{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}
