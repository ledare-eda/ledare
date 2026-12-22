// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the subcommands read and write: their arguments and their files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use buffa::{Message, MessageField};
use cell_tree::Tree;
use physical_interface_rust_proto::ledare::PhysicalInterface;

/// The arguments of `emit` or `validate`: its `--flag=value`s, its `--child`s
/// in the order given and its switches.
pub(super) struct Arguments {
    values: BTreeMap<String, String>,
    children: Vec<ChildInput>,
    switches: BTreeSet<String>,
}

impl Arguments {
    /// Reads the arguments `args` of `subcommand`, which takes each of `flags`
    /// at most once, and `switches`, which have no value.
    pub(super) fn parse(
        subcommand: &str,
        flags: &[&str],
        switches: &[&str],
        args: &[String],
    ) -> Result<Self, String> {
        let mut out = Arguments {
            values: BTreeMap::new(),
            children: Vec::new(),
            switches: BTreeSet::new(),
        };
        for arg in args {
            if switches.contains(&arg.as_str()) {
                out.switches.insert(arg.clone());
                continue;
            }
            let Some((flag, value)) = arg.split_once('=') else {
                return Err(format!("{arg}: expected --flag=value"));
            };
            if flag == "--child" {
                out.children.push(parse_child_arg(value)?);
                continue;
            }
            if !flags.contains(&flag) {
                return Err(format!("unknown flag {flag} for {subcommand}"));
            }
            if out
                .values
                .insert(flag.to_string(), value.to_string())
                .is_some()
            {
                return Err(format!("{flag} given twice"));
            }
        }
        Ok(out)
    }

    /// The value of `flag`, or a refusal that it is required.
    pub(super) fn required(&self, flag: &str) -> Result<&str, String> {
        self.optional(flag)
            .ok_or_else(|| format!("{flag} is required"))
    }

    pub(super) fn optional(&self, flag: &str) -> Option<&str> {
        self.values.get(flag).map(String::as_str)
    }

    pub(super) fn has_switch(&self, switch: &str) -> bool {
        self.switches.contains(switch)
    }

    /// The `--child`s sorted by field, refusing two for one field.
    pub(super) fn sorted_children(&self) -> Result<Vec<&ChildInput>, String> {
        let mut children: Vec<&ChildInput> = self.children.iter().collect();
        children.sort_by(|a, b| a.field.cmp(&b.field));
        for pair in children.windows(2) {
            if pair[0].field == pair[1].field {
                return Err(format!("--child gives field `{}` twice", pair[0].field));
            }
        }
        Ok(children)
    }
}

pub(super) struct ChildInput {
    pub(super) field: String,
    pub(super) target_label: String,
    pub(super) cells_path: String,
    pub(super) interface_path: String,
    pub(super) expected_identity_path: String,
}

fn parse_child_arg(raw: &str) -> Result<ChildInput, String> {
    // Format: <field>|<cells_path>|<interface_path>|<expected_identity_path>|<target_label>
    // Keeping `target_label` last lets diagnostic target labels contain `|` unambiguously.
    let parts: Vec<&str> = raw.splitn(5, '|').collect();
    if parts.len() != 5 {
        return Err(format!(
            "--child={raw}: expected \
             <field>|<cells>|<interface>|<expected_identity>|<target_label>"
        ));
    }
    if parts.iter().any(|p| p.is_empty()) {
        return Err(format!(
            "--child={raw}: field, cells, interface, expected_identity, and target_label must all \
             be non-empty"
        ));
    }
    Ok(ChildInput {
        field: parts[0].to_string(),
        cells_path: parts[1].to_string(),
        interface_path: parts[2].to_string(),
        expected_identity_path: parts[3].to_string(),
        target_label: parts[4].to_string(),
    })
}

pub(super) fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

pub(super) fn write_bytes(path: &str, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}

/// `bytes` decoded as the message `M`, or a refusal that names them `what`.
pub(super) fn decoded<M: Message>(bytes: &[u8], what: &str) -> Result<M, String> {
    build_decode::decode::<M>(bytes).map_err(|e| format!("{what}: {e}"))
}

pub(super) fn read_tree(path: &str) -> Result<Tree, String> {
    Tree::read(read_bytes(path)?).map_err(|e| format!("{path}: {e}"))
}

/// Refuses the cell library `tree`, read from `path`, on another PDK than `pdk`.
pub(super) fn check_library_pdk(tree: &Tree, path: &str, pdk: &str) -> Result<(), String> {
    if tree.library().pdk != pdk {
        return Err(format!(
            "{path}: drawn cell library is on PDK {:?}, expected --pdk {:?}",
            tree.library().pdk,
            pdk
        ));
    }
    Ok(())
}

/// Reads `--authored-interface`, without its outline under `--derive-outline`.
/// Bytes that don't decode are kept, as `emit` reports them.
pub(super) fn read_authored(arguments: &Arguments) -> Result<AuthoredInput, String> {
    let Some(path) = arguments.optional("--authored-interface") else {
        return Ok(AuthoredInput::Absent);
    };
    let bytes = read_bytes(path)?;
    Ok(match decoded::<PhysicalInterface>(&bytes, path) {
        Ok(mut authored) => {
            if arguments.has_switch("--derive-outline") {
                authored.outline = MessageField::none();
            }
            AuthoredInput::Decoded(Box::new(authored))
        }
        Err(error) => AuthoredInput::Undecodable {
            raw_bytes: bytes,
            error,
        },
    })
}

pub(super) enum AuthoredInput {
    Absent,
    Decoded(Box<PhysicalInterface>),
    Undecodable { raw_bytes: Vec<u8>, error: String },
}
