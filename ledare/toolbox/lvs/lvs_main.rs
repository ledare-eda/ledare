// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! LVS's program, of a block's `:<block>_<pdk>_lvs_report` action
//! (ledare/layout/layout.bzl's `layout_lvs`), which lvs.py was
//! (proposals/done/layout_in_rust.md, step 11a):
//!
//!     lvs_program report --gds=<path> --spice=<path>
//!         (--pdk-manifest=<path> |
//!          --descriptor=<path> --simulation=<path> --pdk-root=<path>)
//!         --config=<lvs_config.binpb> --magic=<path> --netgen=<path>
//!         --report=<lvs_report.binpb> --netgen_report=<path>
//!         [--workdir=<path>]
//!     lvs_program extract --gds=<path>
//!         (--pdk-manifest=<path> | --descriptor=<path> --pdk-root=<path>)
//!         --config=<lvs_config.binpb> --magic=<path> --workdir=<path>
//!
//! `report` compares the top cell of the GDS with the subcircuit of its
//! name in the netlist `--spice` (lvs.rs's `lvs_report`) and writes the
//! LvsReport, binary, and netgen's report, whether or not the layout
//! matches: it fails only where a tool does. `extract` writes Magic's
//! netlist of the top cell for LVS, `extracted.spice` in its working
//! directory, which tests read (lvs.rs's `extract`). The tools run in
//! `--workdir`, which is kept, as a sweep and the tests give it, each
//! tool's log there; else, as the action runs it, in a temporary directory
//! of the owner's alone, removed after, whose logs it prints where a tool
//! fails, as errors name them. The GDS and the netlist are resolved as
//! Python's `Path.resolve` resolves them; a path is given a tool as its
//! bytes, and a script whose paths' bytes aren't UTF-8 refused as Python
//! refused to write it.
//!
//! The PDK's descriptor and root, and for `report` its simulator's
//! configuration (a binary `ledare.Simulation`, whose unit of length the
//! capacitors' sizes are read in), are resolved from `--pdk-manifest` (a
//! binary `ledare.PdkManifest`), or given directly by `--descriptor`,
//! `--simulation` and `--pdk-root`. Magic's rc file and netgen's setup file are read from
//! `--config` (a binary `ledare.toolbox.lvs.LvsConfig`). What it fails with
//! it writes to stderr, `<class>: <words>`, the class by its traceback's name,
//! and exits 1, for ledare/signoff/programs.py to raise again. Its command
//! line is read by the sign-off programs' parser (`signoff_command`): each
//! option exactly `--option=value`, once, a path as the system gives it, and
//! `--pdk-manifest` or `--descriptor` with `--pdk-root`; a line that it
//! doesn't read ends it with its usage and why, `lvs_program ...: error: ...`,
//! and status 2.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use buffa::Message;
use config_rust_proto::ledare::toolbox::lvs::LvsConfig;
use eda::{Failure, Raised};
use lvs::Tools;
use pdk_manifest::{Error as ManifestError, LoadedManifest};
use pdk_rust_proto::ledare::Pdk;
use signoff_command::{
    Arguments, Help, Option_, Program, Refused, Stored, Style, parse_with, refusal,
};
use simulation_rust_proto::ledare::Simulation;

/// The program's path in Ledare's repository, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "ledare/toolbox/lvs/lvs_program";

/// eda.py's ToolError, as a traceback names it.
const TOOL_ERROR: &str = "ledare.layout.eda.ToolError";

/// The program's commands and their options.
const LVS: Program = Program {
    commands: &["report", "extract"],
    options,
};

/// No help; each option once.
const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

/// `command`'s options, all paths: `report`'s the GDS and the netlist, the PDK
/// by its manifest or its descriptor and root, the tool's config, the tools,
/// the reports and the working directory; `extract`'s the GDS, the PDK, the
/// tool's config, Magic and the working directory, required.
fn options(command: &str) -> Vec<Option_> {
    let path = |name: &'static str, required: bool| Option_::stored(name, required).path();
    let manifest = || path("--pdk-manifest", false).nonempty().one_of("pdk");
    if command == "extract" {
        return vec![
            path("--gds", true),
            manifest(),
            path("--descriptor", false).one_of("pdk"),
            path("--pdk-root", false),
            path("--config", true).nonempty(),
            path("--magic", true),
            path("--workdir", true),
        ];
    }
    vec![
        path("--gds", true),
        path("--spice", true),
        manifest(),
        path("--descriptor", false).one_of("pdk"),
        path("--simulation", false),
        path("--pdk-root", false),
        path("--config", true).nonempty(),
        path("--magic", true),
        path("--netgen", true),
        path("--report", true),
        path("--netgen_report", true),
        path("--workdir", false),
    ]
}

/// The command line `argv` (`signoff_command`), of `--pdk-manifest` or
/// `--descriptor` with `--pdk-root`; why not, as the program refuses it.
fn arguments(argv: &[OsString]) -> Result<Arguments, Refused> {
    let given = parse_with("lvs_program", LVS, STYLE, argv)?;
    if given.given("--pdk-manifest") && given.given("--pdk-root") {
        return Err(refusal(
            "lvs_program",
            LVS,
            STYLE,
            &given.command,
            "--pdk-root cannot be combined with --pdk-manifest".to_string(),
        ));
    }
    if given.given("--descriptor") && !given.given("--pdk-root") {
        return Err(refusal(
            "lvs_program",
            LVS,
            STYLE,
            &given.command,
            "missing --pdk-root".to_string(),
        ));
    }
    if given.given("--pdk-manifest") && given.given("--simulation") {
        return Err(refusal(
            "lvs_program",
            LVS,
            STYLE,
            &given.command,
            "--simulation cannot be combined with --pdk-manifest".to_string(),
        ));
    }
    if given.command == "report" && given.given("--descriptor") && !given.given("--simulation") {
        return Err(refusal(
            "lvs_program",
            LVS,
            STYLE,
            &given.command,
            "missing --simulation".to_string(),
        ));
    }
    Ok(given)
}

/// Why the program stopped: a tool, what Python raised, or another's
/// words, with the logs to print before them.
enum Stop {
    Failed(Failure),
    Other(String),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Stop {
        Stop::Failed(failure)
    }
}

impl From<Raised> for Stop {
    fn from(raised: Raised) -> Stop {
        Stop::Failed(Failure::Raised(raised))
    }
}

fn manifest_stop(error: ManifestError) -> Stop {
    match error {
        ManifestError::Io(path, io_err) => Stop::from(eda::os_raised(&io_err, &path)),
        ManifestError::NotFound(words) => Stop::from(Raised {
            class: "FileNotFoundError",
            words,
        }),
        other => Stop::Other(other.to_string()),
    }
}

/// Where the tools run: `--workdir`, kept, or a temporary directory of the
/// program's own, removed after.
struct Workdir {
    path: PathBuf,
    temporary: bool,
}

impl Drop for Workdir {
    fn drop(&mut self) {
        if self.temporary {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// Where the tools run: `--workdir`, as Python's `Path` keeps it; else a
/// new temporary directory of the owner's alone, as `tempfile.mkdtemp`
/// makes it (eda.rs's `temporary_directory`).
fn workdir(given: Option<&OsStr>) -> Result<Workdir, Raised> {
    if let Some(path) = given {
        return Ok(Workdir {
            path: eda::pathlib(path),
            temporary: false,
        });
    }
    Ok(Workdir {
        path: eda::temporary_directory(&std::env::temp_dir(), "ledare_lvs")?,
        temporary: true,
    })
}

/// Validates `config`'s paths relative to `PDK_ROOT`, prefixing any
/// `ValueError` with the config file's path so callers see both the file and
/// the rejected path.
fn validate_config(
    config: &LvsConfig,
    path: &Path,
    require_netgen_setup: bool,
) -> Result<(), Raised> {
    let check = |field: &str, value: &str| -> Result<(), Raised> {
        lvs::relative_pdk_path(field, value)
            .map(|_| ())
            .map_err(|raised| Raised {
                class: raised.class,
                words: format!("{}: {}", eda::fs_str(path.as_os_str()), raised.words),
            })
    };
    check("magicrc", &config.magicrc)?;
    if require_netgen_setup || !config.netgen_setup.is_empty() {
        check("netgen_setup", &config.netgen_setup)?;
    }
    Ok(())
}

fn run(given: &Arguments) -> Result<(), Stop> {
    let report = given.command == "report";
    let (descriptor, simulation, pdk_root) =
        if let Some(manifest_path) = given.path("--pdk-manifest") {
            let manifest = LoadedManifest::load(Path::new(manifest_path)).map_err(manifest_stop)?;
            (
                manifest.descriptor_path().map_err(manifest_stop)?,
                if report {
                    Some(manifest.simulation_path().map_err(manifest_stop)?)
                } else {
                    None
                },
                manifest.root_dir().map_err(manifest_stop)?,
            )
        } else {
            (
                PathBuf::from(given.path("--descriptor").expect("required")),
                given.path("--simulation").map(PathBuf::from),
                PathBuf::from(given.path("--pdk-root").expect("required")),
            )
        };
    let bytes = std::fs::read(&descriptor).map_err(|error| eda::os_raised(&error, &descriptor))?;
    let pdk = build_decode::decode::<Pdk>(&bytes).map_err(|error| {
        Stop::Other(format!(
            "the descriptor {}: {error}",
            eda::fs_str(descriptor.as_os_str())
        ))
    })?;
    let simulation = match simulation {
        Some(path) => {
            let bytes = std::fs::read(&path).map_err(|error| eda::os_raised(&error, &path))?;
            build_decode::decode::<Simulation>(&bytes).map_err(|error| {
                Stop::Other(format!(
                    "the simulator's configuration {}: {error}",
                    eda::fs_str(path.as_os_str())
                ))
            })?
        }
        None => Simulation::default(),
    };
    let config_path = Path::new(given.path("--config").expect("required"));
    let config_bytes =
        std::fs::read(config_path).map_err(|error| eda::os_raised(&error, config_path))?;
    let config = build_decode::decode::<LvsConfig>(&config_bytes).map_err(|error| {
        Stop::Other(format!(
            "the LVS config {}: {error}",
            eda::fs_str(config_path.as_os_str())
        ))
    })?;
    validate_config(&config, config_path, given.command == "report")?;
    // Not resolved: the wrappers find their tools in their runfiles, next
    // to them; and `pdk_root` is made absolute without resolving symlinks so
    // Magic and netgen find it after changing into `workdir`.
    let runfiles = eda::Runfiles::of_program(OWN)
        .map(|files| files.variables().to_vec())
        .unwrap_or_default();
    let path = |name: &str| given.path(name).map(Path::new);
    let tools = Tools {
        magic: eda::absolute(path("--magic").expect("required")),
        netgen: path("--netgen").map(eda::absolute).unwrap_or_default(),
        runfiles,
        pdk_root: eda::absolute(&pdk_root),
    };
    // A GDS whose path's bytes aren't UTF-8 is kept as given so Magic's Tcl
    // script refuses it on that path, even when a symlink leads to a UTF-8
    // path.
    let named = path("--gds").expect("required");
    let gds = if named.to_str().is_some() {
        eda::resolve(named)?
    } else {
        eda::pathlib(named.as_os_str())
    };
    let place = workdir(given.path("--workdir"))?;
    if given.command == "extract" {
        lvs::extract(&tools, &pdk, &config, &gds, &place.path)
            .map_err(|failure| logged(failure, &place))?;
        return Ok(());
    }
    let spice = eda::resolve(path("--spice").expect("required"))?;
    let report = lvs::lvs_report(
        &tools,
        &pdk,
        &simulation,
        &config,
        &gds,
        &spice,
        &place.path,
    )
    .map_err(|failure| logged(failure, &place))?;
    let netgen_report = path("--netgen_report").expect("required");
    let written = place.path.join("lvs.report");
    let text = std::fs::read(&written).map_err(|error| eda::os_raised(&error, &written))?;
    std::fs::write(netgen_report, text).map_err(|error| eda::os_raised(&error, netgen_report))?;
    let out = path("--report").expect("required");
    std::fs::write(out, report.encode_to_vec()).map_err(|error| eda::os_raised(&error, out))?;
    Ok(())
}

/// `failure`, after the logs of a temporary directory's tools, as lvs.py
/// printed them where a tool failed, as the errors name them and the
/// directory goes: each read as Python read it, so that a log that isn't
/// UTF-8 is its UnicodeDecodeError, after those before it.
fn logged(failure: Failure, place: &Workdir) -> Stop {
    if place.temporary && matches!(failure, Failure::Tool(_)) {
        for log in ["magic.log", "netgen.log", "lvs.report"] {
            let path = place.path.join(log);
            if path.exists() {
                match eda::read_text(&path) {
                    Ok(text) => eprint!("{text}"),
                    Err(raised) => return Stop::from(raised),
                }
            }
        }
    }
    Stop::Failed(failure)
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let given = match arguments(&argv) {
        Ok(given) => given,
        Err(refused) => {
            eprint!("{}", refused.printed());
            std::process::exit(2);
        }
    };
    if let Err(stop) = run(&given) {
        match stop {
            Stop::Failed(Failure::Tool(error)) => eprintln!("{TOOL_ERROR}: {error}"),
            Stop::Failed(Failure::Raised(raised)) => eprintln!("{raised}"),
            Stop::Other(words) => eprintln!("{words}"),
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    fn given(words: &[&[u8]]) -> Result<Arguments, String> {
        arguments(
            &words
                .iter()
                .map(|word| OsString::from_vec(word.to_vec()))
                .collect::<Vec<_>>(),
        )
        .map_err(|refused| refused.printed())
    }

    const EXTRACT: &str = "usage: lvs_program extract --gds=GDS (--pdk-manifest=PDK_MANIFEST | \
                           --descriptor=DESCRIPTOR) [--pdk-root=PDK_ROOT] --config=CONFIG \
                           --magic=MAGIC --workdir=WORKDIR\n";
    const REPORT: &str = "usage: lvs_program report --gds=GDS --spice=SPICE \
                          (--pdk-manifest=PDK_MANIFEST | --descriptor=DESCRIPTOR) \
                          [--simulation=SIMULATION] [--pdk-root=PDK_ROOT] --config=CONFIG \
                          --magic=MAGIC --netgen=NETGEN --report=REPORT \
                          --netgen_report=NETGEN_REPORT [--workdir=WORKDIR]\n";
    const MAIN: &str = "usage: lvs_program {report,extract} ...\n";

    #[test]
    fn a_command_takes_its_options_as_the_system_gave_them() {
        let found = given(&[
            b"extract",
            b"--gds=bad-\xff.gds",
            b"--pdk-manifest=m-\xfe.binpb",
            b"--config=c.binpb",
            b"--magic=m",
            b"--workdir=w",
        ])
        .expect("read");
        assert_eq!(found.command, "extract");
        assert_eq!(found.path("--gds").unwrap().as_bytes(), b"bad-\xff.gds");
        assert_eq!(
            found.path("--pdk-manifest").unwrap().as_bytes(),
            b"m-\xfe.binpb"
        );
        assert_eq!(found.path("--config").unwrap(), "c.binpb");
        let found = given(&[
            b"extract",
            b"--gds=g",
            b"--config=c.binpb",
            b"--magic=m",
            b"--workdir=w",
            b"--descriptor=d.binpb",
            b"--pdk-root=r",
        ])
        .expect("read");
        assert_eq!(found.path("--descriptor").unwrap(), "d.binpb");
        assert_eq!(found.path("--pdk-root").unwrap(), "r");
    }

    #[test]
    fn a_command_line_that_it_doesnt_read_is_refused_in_two_lines() {
        let cases: [(&[&[u8]], String); 16] = [
            (
                &[
                    b"extract",
                    b"--gds=g",
                    b"--pdk-manifest=m",
                    b"--config=c",
                    b"--magic=m",
                ],
                format!("{EXTRACT}lvs_program extract: error: missing --workdir\n"),
            ),
            (
                &[b"report", b"--gds=g", b"--pdk-manifest=m"],
                format!(
                    "{REPORT}lvs_program report: error: missing --spice, --config, --magic, \
                     --netgen, --report, --netgen_report\n"
                ),
            ),
            (
                &[
                    b"extract",
                    b"--gds=g",
                    b"--config=c",
                    b"--magic=m",
                    b"--workdir=w",
                ],
                format!(
                    "{EXTRACT}lvs_program extract: error: missing --pdk-manifest or --descriptor\n"
                ),
            ),
            (
                &[
                    b"extract",
                    b"--gds=g",
                    b"--config=c",
                    b"--magic=m",
                    b"--workdir=w",
                    b"--pdk-manifest=m",
                    b"--descriptor=d",
                ],
                format!(
                    "{EXTRACT}lvs_program extract: error: give one of --pdk-manifest and \
                     --descriptor, not both\n"
                ),
            ),
            (
                &[
                    b"extract",
                    b"--gds=g",
                    b"--config=c",
                    b"--magic=m",
                    b"--workdir=w",
                    b"--descriptor=d",
                ],
                format!("{EXTRACT}lvs_program extract: error: missing --pdk-root\n"),
            ),
            (
                &[
                    b"extract",
                    b"--gds=g",
                    b"--config=c",
                    b"--magic=m",
                    b"--workdir=w",
                    b"--pdk-manifest=m",
                    b"--pdk-root=r",
                ],
                format!(
                    "{EXTRACT}lvs_program extract: error: --pdk-root cannot be combined with \
                     --pdk-manifest\n"
                ),
            ),
            (
                &[b"extract", b"--spice=s"],
                format!("{EXTRACT}lvs_program extract: error: unexpected option \"--spice\"\n"),
            ),
            (
                &[b"extract", b"--gds", b"g", b"--pdk-manifest=m"],
                format!("{EXTRACT}lvs_program extract: error: --gds requires --gds=<value>\n"),
            ),
            (
                &[b"extract", b"--gds=a", b"--gds=b"],
                format!("{EXTRACT}lvs_program extract: error: --gds given twice\n"),
            ),
            (
                &[
                    b"extract",
                    b"--gds=g",
                    b"--config=c",
                    b"--magic=m",
                    b"--workdir=w",
                    b"--pdk-manifest=",
                ],
                format!(
                    "{EXTRACT}lvs_program extract: error: --pdk-manifest is empty: give \
                     --pdk-manifest=<value>\n"
                ),
            ),
            (
                &[
                    b"extract",
                    b"--gds=g",
                    b"--pdk-manifest=m",
                    b"--config=",
                    b"--magic=m",
                    b"--workdir=w",
                ],
                format!(
                    "{EXTRACT}lvs_program extract: error: --config is empty: give \
                     --config=<value>\n"
                ),
            ),
            (
                &[
                    b"report",
                    b"--gds=g",
                    b"--spice=s",
                    b"--descriptor=d",
                    b"--pdk-root=r",
                    b"--config=c",
                    b"--magic=m",
                    b"--netgen=n",
                    b"--report=r",
                    b"--netgen_report=n",
                ],
                format!("{REPORT}lvs_program report: error: missing --simulation\n"),
            ),
            (
                &[
                    b"report",
                    b"--gds=g",
                    b"--spice=s",
                    b"--pdk-manifest=m",
                    b"--simulation=s",
                    b"--config=c",
                    b"--magic=m",
                    b"--netgen=n",
                    b"--report=r",
                    b"--netgen_report=n",
                ],
                format!(
                    "{REPORT}lvs_program report: error: --simulation cannot be combined with \
                     --pdk-manifest\n"
                ),
            ),
            (
                &[b"report", b"-h"],
                format!("{REPORT}lvs_program report: error: unexpected option \"-h\"\n"),
            ),
            (
                &[b"compare"],
                format!(
                    "{MAIN}lvs_program: error: unknown command \"compare\": expected report, \
                     extract\n"
                ),
            ),
            (
                &[],
                format!("{MAIN}lvs_program: error: missing command: expected report, extract\n"),
            ),
        ];
        for (argv, words) in cases {
            assert_eq!(given(argv).unwrap_err(), words, "{argv:?}");
        }
    }

    #[test]
    fn a_config_path_outside_the_pdk_root_is_refused_naming_the_file_and_path() {
        let root = std::env::var_os("TEST_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("lvs_program_config_paths");
        std::fs::create_dir_all(&root).expect("temp dir");
        let descriptor = root.join("pdk.binpb");
        std::fs::write(&descriptor, Pdk::default().encode_to_vec()).expect("write descriptor");
        let simulation = root.join("simulation.binpb");
        std::fs::write(&simulation, Simulation::default().encode_to_vec())
            .expect("write the simulator's configuration");
        let missing_gds = root.join("missing.gds");
        let missing_spice = root.join("missing.spice");

        let bad_paths = [
            "/etc/magicrc",
            "../outside.magicrc",
            "gf180mcuD/libs.tech/../../outside/magicrc",
        ];
        for (i, bad) in bad_paths.iter().enumerate() {
            let config_path = root.join(format!("bad_magicrc_{i}.binpb"));
            let config = LvsConfig {
                magicrc: (*bad).to_string(),
                netgen_setup: "libs.tech/netgen/setup.tcl".to_string(),
                ..Default::default()
            };
            std::fs::write(&config_path, config.encode_to_vec()).expect("write config");
            let argv = [
                OsString::from("report"),
                OsString::from(format!("--gds={}", missing_gds.display())),
                OsString::from(format!("--spice={}", missing_spice.display())),
                OsString::from(format!("--descriptor={}", descriptor.display())),
                OsString::from(format!("--simulation={}", simulation.display())),
                OsString::from(format!("--pdk-root={}", root.display())),
                OsString::from(format!("--config={}", config_path.display())),
                OsString::from("--magic=/nonexistent/magic"),
                OsString::from("--netgen=/nonexistent/netgen"),
                OsString::from(format!("--report={}", root.join("r.binpb").display())),
                OsString::from(format!("--netgen_report={}", root.join("n.rep").display())),
            ];
            let parsed = arguments(&argv).expect("arguments parse");
            let err = run(&parsed).expect_err("bad magicrc must fail");
            match err {
                Stop::Failed(Failure::Raised(raised)) => {
                    assert_eq!(raised.class, "ValueError");
                    assert_eq!(
                        raised.words,
                        format!(
                            "{}: LvsConfig.magicrc must be relative to PDK_ROOT, not '{bad}'",
                            config_path.display()
                        )
                    );
                }
                Stop::Failed(Failure::Tool(other)) => {
                    panic!("expected ValueError, got Tool({other})")
                }
                Stop::Other(other) => panic!("expected ValueError, got Other({other})"),
            }
        }

        let bad_setups = [
            "/etc/setup.tcl",
            "../outside_setup.tcl",
            "sky130A/libs.tech/../../outside/setup.tcl",
        ];
        for (i, bad) in bad_setups.iter().enumerate() {
            let config_path = root.join(format!("bad_setup_{i}.binpb"));
            let config = LvsConfig {
                magicrc: "libs.tech/magic/pdk.magicrc".to_string(),
                netgen_setup: (*bad).to_string(),
                ..Default::default()
            };
            std::fs::write(&config_path, config.encode_to_vec()).expect("write config");
            for command in ["report", "extract"] {
                let mut argv = vec![
                    OsString::from(command),
                    OsString::from(format!("--gds={}", missing_gds.display())),
                    OsString::from(format!("--descriptor={}", descriptor.display())),
                    OsString::from(format!("--pdk-root={}", root.display())),
                    OsString::from(format!("--config={}", config_path.display())),
                    OsString::from("--magic=/nonexistent/magic"),
                ];
                if command == "report" {
                    argv.push(OsString::from(format!(
                        "--spice={}",
                        missing_spice.display()
                    )));
                    argv.push(OsString::from("--netgen=/nonexistent/netgen"));
                    argv.push(OsString::from(format!(
                        "--simulation={}",
                        simulation.display()
                    )));
                    argv.push(OsString::from(format!(
                        "--report={}",
                        root.join("r.binpb").display()
                    )));
                    argv.push(OsString::from(format!(
                        "--netgen_report={}",
                        root.join("n.rep").display()
                    )));
                } else {
                    argv.push(OsString::from(format!(
                        "--workdir={}",
                        root.join("w").display()
                    )));
                }
                let parsed = arguments(&argv).expect("arguments parse");
                let err = run(&parsed).expect_err("bad netgen_setup must fail");
                match err {
                    Stop::Failed(Failure::Raised(raised)) => {
                        assert_eq!(raised.class, "ValueError");
                        assert_eq!(
                            raised.words,
                            format!(
                                "{}: LvsConfig.netgen_setup must be relative to PDK_ROOT, not '{bad}'",
                                config_path.display()
                            )
                        );
                    }
                    Stop::Failed(Failure::Tool(other)) => {
                        panic!("expected ValueError, got Tool({other})")
                    }
                    Stop::Other(other) => panic!("expected ValueError, got Other({other})"),
                }
            }
        }
    }
}
