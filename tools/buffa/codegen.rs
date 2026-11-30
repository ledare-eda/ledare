// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! Generates buffa's Rust for a proto_library's own files, as one source file
//! that is the root of a crate (defs.bzl's `buffa_rust_library`).
//!
//! Usage: codegen --out=<file.rs> --descriptor_set=<descriptor set>
//!            [--imports=<descriptor set>]... [--extern=<crate>=<descriptor set>]...
//!            [--ordered_maps]
//!
//! `--descriptor_set` is the proto_library's own, of the files to generate;
//! each `--imports` is a descriptor set of the files that they import,
//! directly or not; each `--extern` is another buffa_rust_library's crate and
//! its own descriptor set, of the files whose types it holds; with
//! `--ordered_maps`, every `map` field is a BTreeMap, which encodes its
//! entries in their keys' order, rather than buffa's HashMap, whose order is
//! random. Each package's
//! code is a module of the crate, nested by the package's parts: package
//! `ledare` is the crate's `ledare`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::process::ExitCode;

use buffa_codegen::context::CodeGenContext;
use buffa_codegen::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_codegen::{ALLOW_LINTS, CodeGenConfig, GeneratedFile, MapRepr};

struct Args {
    out: String,
    descriptor_set: String,
    imports: Vec<String>,
    /// Each crate's name and its descriptor set.
    externs: Vec<(String, String)>,
    ordered_maps: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut out = None;
    let mut descriptor_set = None;
    let mut imports = Vec::new();
    let mut externs = Vec::new();
    let mut ordered_maps = false;
    for arg in std::env::args().skip(1) {
        if let Some(value) = arg.strip_prefix("--out=") {
            out = Some(value.to_string());
        } else if let Some(value) = arg.strip_prefix("--descriptor_set=") {
            descriptor_set = Some(value.to_string());
        } else if let Some(value) = arg.strip_prefix("--imports=") {
            imports.push(value.to_string());
        } else if let Some(value) = arg.strip_prefix("--extern=") {
            let (name, set) = value
                .split_once('=')
                .ok_or_else(|| format!("--extern={value} isn't <crate>=<descriptor set>"))?;
            externs.push((name.to_string(), set.to_string()));
        } else if arg == "--ordered_maps" {
            ordered_maps = true;
        } else {
            return Err(format!("unknown argument {arg:?}"));
        }
    }
    Ok(Args {
        out: out.ok_or("--out is required")?,
        descriptor_set: descriptor_set.ok_or("--descriptor_set is required")?,
        imports,
        externs,
        ordered_maps,
    })
}

fn read_set(path: &str) -> Result<Vec<FileDescriptorProto>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    // The build's own descriptors, so the generator's bound, not the
    // runtime's for untrusted input.
    let options = buffa::DecodeOptions::new()
        .with_element_memory_limit(buffa_codegen::TOOLING_ELEMENT_MEMORY_LIMIT);
    let set: FileDescriptorSet = options
        .decode_from_slice(&bytes)
        .map_err(|e| format!("{path}: {e}"))?;
    Ok(set.file)
}

/// Refuses a package with a part that is a keyword of Rust's paths (`crate`,
/// `self`, `super`, `Self`). Its module can't have the part's name, and buffa
/// names its types by the package: a type of package `crate` as `crate::M`,
/// which Rust reads as the crate's root.
fn check_package(file: &str, package: &str) -> Result<(), String> {
    for part in package.split('.') {
        let module = buffa_codegen::idents::escape_mod_ident(part);
        if module != part && !module.starts_with("r#") {
            return Err(format!(
                "{file}: package {package} has the part {part}, a keyword of \
                 Rust's paths, which can't name a module"
            ));
        }
    }
    Ok(())
}

/// The crate's source: each package's file, nested in modules by the
/// package's parts.
fn crate_source(generated: Vec<GeneratedFile>) -> String {
    #[derive(Default)]
    struct Module {
        content: Vec<String>,
        children: BTreeMap<String, Module>,
    }
    let mut root = Module::default();
    for file in generated {
        let mut module = &mut root;
        for part in file.package.split('.').filter(|part| !part.is_empty()) {
            module = module.children.entry(part.to_string()).or_default();
        }
        module.content.push(file.content);
    }

    fn emit(out: &mut String, module: &Module, lints: &str) {
        for content in &module.content {
            out.push_str(content);
        }
        for (name, child) in &module.children {
            let _ = writeln!(out, "#[allow({lints})]");
            let _ = writeln!(
                out,
                "pub mod {} {{",
                buffa_codegen::idents::escape_mod_ident(name)
            );
            let _ = writeln!(out, "use super::*;");
            emit(out, child, lints);
            let _ = writeln!(out, "}}");
        }
    }
    let mut out = String::from("// @generated by //tools/buffa:codegen. DO NOT EDIT.\n");
    emit(&mut out, &root, &ALLOW_LINTS.join(", "));
    out
}

fn name(file: &FileDescriptorProto) -> &str {
    file.name.as_deref().unwrap_or_default()
}

/// The file whose types buffa names as buffa-descriptor's, without a crate of
/// the deps. It may be imported, as for custom options, which name their
/// extendee by its name, but no code may name its types (`generate`).
const DESCRIPTOR_PROTO: &str = "google/protobuf/descriptor.proto";

/// buffa's extern paths for the types of `files`, which the crate `crate_name`
/// holds: each top-level message and enum by its name, as
/// `.ledare.Length` is `::units_rust_proto::ledare::Length`. buffa names a
/// nested type in its message's module beside the message, as the crate does.
/// By type rather than by package, as the importing file's package can be the
/// same: pdk.proto and units.proto are both `ledare`'s.
fn extern_paths(crate_name: &str, files: &[FileDescriptorProto]) -> Vec<(String, String)> {
    let mut paths = Vec::new();
    for file in files {
        let package = file.package.as_deref().unwrap_or_default();
        // Unescaped, as buffa escapes a path's keywords as it writes it:
        // `type` becomes `r#type`.
        let mut module = format!("::{crate_name}");
        for part in package.split('.').filter(|part| !part.is_empty()) {
            let _ = write!(module, "::{part}");
        }
        let names = file.message_type.iter().map(|message| &message.name);
        let names = names.chain(file.enum_type.iter().map(|enumeration| &enumeration.name));
        for name in names.flatten() {
            let proto = if package.is_empty() {
                format!(".{name}")
            } else {
                format!(".{package}.{name}")
            };
            paths.push((proto, format!("{module}::{name}")));
        }
    }
    paths
}

/// Refuses a file that imports one that neither this crate nor a crate of the
/// deps holds: buffa would name its types as if this crate held them.
fn check_imports(files: &[FileDescriptorProto], held: &BTreeSet<String>) -> Result<(), String> {
    for file in files {
        for import in &file.dependency {
            if !held.contains(import) && import != DESCRIPTOR_PROTO {
                return Err(format!(
                    "{} imports {import}, which no crate of the buffa_rust_library's \
                     deps holds: add the buffa_rust_library of its proto_library to deps",
                    name(file)
                ));
            }
        }
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let files = read_set(&args.descriptor_set)?;
    let to_generate: Vec<String> = files.iter().map(|file| name(file).to_string()).collect();
    let mut held: BTreeSet<String> = to_generate.iter().cloned().collect();
    let mut config = CodeGenConfig::default();
    config.file_per_package = true;
    if args.ordered_maps {
        // "." is every field of every package.
        config.map_fields.push((".".to_string(), MapRepr::BTreeMap));
    }
    for (crate_name, set) in &args.externs {
        let files = read_set(set)?;
        held.extend(files.iter().map(|file| name(file).to_string()));
        config.extern_paths.extend(extern_paths(crate_name, &files));
    }
    for file in &files {
        check_package(name(file), file.package.as_deref().unwrap_or_default())?;
    }
    check_imports(&files, &held)?;
    // buffa resolves the imported types from their files, so it reads every
    // file that the proto_library imports, directly or not, once each.
    let mut seen = BTreeSet::new();
    let mut all = Vec::new();
    for set in &args.imports {
        for file in read_set(set)? {
            if seen.insert(name(&file).to_string()) {
                all.push(file);
            }
        }
    }
    for file in files {
        if seen.insert(name(&file).to_string()) {
            all.push(file);
        }
    }
    let source = generate(&all, &to_generate, &config)?;
    std::fs::write(&args.out, source).map_err(|e| format!("{}: {e}", args.out))
}

/// The fully qualified name of each message and enum of `files`, nested ones
/// too.
fn type_names(files: &[FileDescriptorProto]) -> Vec<String> {
    fn visit(names: &mut Vec<String>, scope: &str, message: &DescriptorProto) {
        let Some(name) = &message.name else { return };
        let fqn = format!("{scope}.{name}");
        for nested in &message.nested_type {
            visit(names, &fqn, nested);
        }
        names.extend(
            message
                .enum_type
                .iter()
                .flat_map(|e| &e.name)
                .map(|e| format!("{fqn}.{e}")),
        );
        names.push(fqn);
    }
    let mut names = Vec::new();
    for file in files {
        let scope = match file.package.as_deref() {
            None | Some("") => String::new(),
            Some(package) => format!(".{package}"),
        };
        for message in &file.message_type {
            visit(&mut names, &scope, message);
        }
        names.extend(
            file.enum_type
                .iter()
                .flat_map(|e| &e.name)
                .map(|e| format!("{scope}.{e}")),
        );
    }
    names
}

/// Refuses a type of this crate that a crate which imports it would name
/// otherwise. buffa names a nested type in its message's module, which it
/// renames where a sub-package of the build takes its name (`p.Foo.Child` is
/// `p::foo_::Child` beside package `p.foo`); an importing crate, which maps
/// the message alone (`extern_paths`), names its nested types in the module
/// of the message's plain name. Both names are buffa's own: this crate's, and
/// those of a crate that maps this one's types as an importer does.
fn check_nameable(
    all: &[FileDescriptorProto],
    to_generate: &[String],
    config: &CodeGenConfig,
) -> Result<(), String> {
    const CRATE: &str = "this_crate";
    let own: Vec<FileDescriptorProto> = all
        .iter()
        .filter(|file| to_generate.iter().any(|name| name == self::name(file)))
        .cloned()
        .collect();
    let here = CodeGenContext::for_generate(all, to_generate, config);
    let mut importer = config.clone();
    importer.extern_paths.extend(extern_paths(CRATE, &own));
    let there = CodeGenContext::for_generate(all, &[], &importer);
    for fqn in type_names(&own) {
        let ours = here
            .rust_type(&fqn)
            .map(|path| format!("::{CRATE}::{path}"));
        let theirs = there.rust_type(&fqn).map(str::to_string);
        if ours != theirs {
            return Err(format!(
                "{} is {} in its crate, but a crate that imports it would name it \
                 {}: buffa renames a message's module where a sub-package takes its \
                 name, which buffa_rust_library can't follow across crates; rename \
                 the message or the package",
                &fqn[1..],
                ours.unwrap_or_default(),
                theirs.unwrap_or_default(),
            ));
        }
    }
    Ok(())
}

/// The crate's source for `to_generate`, of `all`'s files.
fn generate(
    all: &[FileDescriptorProto],
    to_generate: &[String],
    config: &CodeGenConfig,
) -> Result<String, String> {
    check_nameable(all, to_generate, config)?;
    let (generated, warnings) = buffa_codegen::generate_with_diagnostics(all, to_generate, config)
        .map_err(|e| e.to_string())?;
    for warning in &warnings {
        eprintln!("codegen: warning: {warning}");
    }
    let source = crate_source(generated);
    // The crate doesn't depend on buffa-descriptor, so that a crate that needs
    // none, as most don't, has none among its inputs.
    if source.contains("::buffa_descriptor") {
        return Err(format!(
            "{} names a type of {DESCRIPTOR_PROTO}, which is buffa-descriptor's, \
             a crate that buffa_rust_library doesn't depend on",
            to_generate.join(", ")
        ));
    }
    Ok(source)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("codegen: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use buffa_codegen::generated::descriptor::{
        DescriptorProto, EnumDescriptorProto, FileDescriptorProto,
    };

    use buffa_codegen::CodeGenConfig;
    use buffa_codegen::generated::descriptor::FieldDescriptorProto;
    use buffa_codegen::generated::descriptor::field_descriptor_proto::{Label, Type};

    use super::{check_imports, check_package, extern_paths, generate};

    fn message(name: &str, fields: &[(&str, &str)]) -> DescriptorProto {
        DescriptorProto {
            name: Some(name.to_string()),
            field: fields
                .iter()
                .zip(1..)
                .map(|((name, type_name), number)| FieldDescriptorProto {
                    name: Some(name.to_string()),
                    number: Some(number),
                    label: Some(Label::LABEL_OPTIONAL),
                    r#type: Some(Type::TYPE_MESSAGE),
                    type_name: Some(type_name.to_string()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// The source of `importer`'s crate, which imports `dep`'s file, held by
    /// the crate `dep`.
    fn generate_importer(
        dep: FileDescriptorProto,
        importer: FileDescriptorProto,
    ) -> Result<String, String> {
        let mut config = CodeGenConfig::default();
        config.file_per_package = true;
        config.extern_paths = extern_paths("dep", std::slice::from_ref(&dep));
        let to_generate = [importer.name.clone().unwrap_or_default()];
        generate(&[dep, importer], &to_generate, &config)
    }

    #[test]
    fn names_a_type_of_a_package_with_a_keyword() {
        let mut dep = file("units.proto", "p.type", &[]);
        dep.message_type.push(message("Length", &[]));
        let mut importer = file("pdk.proto", "p", &["units.proto"]);
        importer
            .message_type
            .push(message("Pdk", &[("grid", ".p.type.Length")]));
        let source = generate_importer(dep, importer).expect("the importer generates");
        assert!(source.contains("::dep::p::r#type::Length"), "{source}");
    }

    #[test]
    fn refuses_a_nested_type_in_a_renamed_module() {
        // Package p.foo takes the module `foo` of p.Foo's nested types.
        let mut foo = file("foo.proto", "p", &[]);
        let mut parent = message("Foo", &[]);
        parent.nested_type.push(message("Child", &[]));
        foo.message_type.push(parent);
        let mut sub = file("sub.proto", "p.foo", &[]);
        sub.message_type.push(message("Bar", &[]));
        let mut config = CodeGenConfig::default();
        config.file_per_package = true;
        let refusal =
            generate(&[foo.clone(), sub], &["foo.proto".to_string()], &config).unwrap_err();
        assert!(
            refusal.starts_with(
                "p.Foo.Child is ::this_crate::p::foo_::Child in its crate, but a crate \
                 that imports it would name it ::this_crate::p::foo::Child"
            ),
            "{refusal}"
        );
        // Without the sub-package, the module keeps its name.
        assert!(generate(&[foo], &["foo.proto".to_string()], &config).is_ok());
    }

    #[test]
    fn refuses_a_field_of_a_type_of_descriptor_proto() {
        let mut descriptor = file("google/protobuf/descriptor.proto", "google.protobuf", &[]);
        descriptor.message_type.push(message("FieldOptions", &[]));
        let mut options = file("options.proto", "p", &["google/protobuf/descriptor.proto"]);
        options.message_type.push(message(
            "Options",
            &[("field", ".google.protobuf.FieldOptions")],
        ));
        let mut config = CodeGenConfig::default();
        config.file_per_package = true;
        let refusal = generate(
            &[descriptor, options],
            &["options.proto".to_string()],
            &config,
        )
        .unwrap_err();
        assert!(
            refusal.starts_with("options.proto names a type of google/protobuf/descriptor.proto"),
            "{refusal}"
        );
    }

    fn file(name: &str, package: &str, dependency: &[&str]) -> FileDescriptorProto {
        FileDescriptorProto {
            name: Some(name.to_string()),
            package: (!package.is_empty()).then(|| package.to_string()),
            dependency: dependency.iter().map(|d| d.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn refuses_an_import_that_no_dep_holds() {
        let files = [file("a.proto", "p", &["b.proto"])];
        let refusal = check_imports(&files, &BTreeSet::from(["a.proto".to_string()])).unwrap_err();
        assert!(
            refusal.starts_with("a.proto imports b.proto, which no crate"),
            "{refusal}"
        );
    }

    #[test]
    fn takes_an_import_that_a_dep_or_buffa_holds() {
        let files = [file(
            "a.proto",
            "p",
            &["b.proto", "google/protobuf/descriptor.proto"],
        )];
        let held = BTreeSet::from(["a.proto".to_string(), "b.proto".to_string()]);
        assert_eq!(check_imports(&files, &held), Ok(()));
    }

    #[test]
    fn names_each_top_level_type_by_its_crate() {
        let mut units = file("units.proto", "ledare.type", &[]);
        units.message_type.push(DescriptorProto {
            name: Some("Length".to_string()),
            ..Default::default()
        });
        units.enum_type.push(EnumDescriptorProto {
            name: Some("Unit".to_string()),
            ..Default::default()
        });
        let mut root = file("root.proto", "", &[]);
        root.message_type.push(DescriptorProto {
            name: Some("Top".to_string()),
            ..Default::default()
        });
        let paths = extern_paths("units_rust_proto", &[units, root]);
        let expected = [
            (
                ".ledare.type.Length",
                "::units_rust_proto::ledare::type::Length",
            ),
            (
                ".ledare.type.Unit",
                "::units_rust_proto::ledare::type::Unit",
            ),
            (".Top", "::units_rust_proto::Top"),
        ];
        let expected: Vec<(String, String)> = expected
            .iter()
            .map(|(proto, rust)| (proto.to_string(), rust.to_string()))
            .collect();
        assert_eq!(paths, expected);
    }

    #[test]
    fn refuses_a_keyword_of_paths() {
        for package in ["crate", "a.self", "super.b", "Self"] {
            let refusal = check_package("x.proto", package).unwrap_err();
            assert!(refusal.starts_with("x.proto: package"), "{refusal}");
        }
    }

    #[test]
    fn takes_other_packages() {
        for package in ["", "ledare", "blocks.buffer", "type"] {
            assert_eq!(check_package("x.proto", package), Ok(()));
        }
    }
}
