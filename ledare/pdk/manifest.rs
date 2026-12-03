// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reader and path resolver for `ledare.PdkManifest` (ledare/pdk/manifest.proto).
//!
//! Build actions pass an `EXEC_PATH` manifest whose paths are relative to the
//! Bazel execution root; tests and `bazel run` invocations pass an
//! `RLOCATION_PATH` manifest whose paths are canonical runfiles keys resolved
//! through `runfiles::Runfiles`.

use std::fmt;
use std::path::{Path, PathBuf};

use buffa::Message;
use manifest_rust_proto::ledare::PdkManifest;
use manifest_rust_proto::ledare::pdk_manifest::PathKind;

/// Errors produced while loading or resolving a `PdkManifest`.
#[derive(Debug)]
pub enum Error {
    Io(PathBuf, std::io::Error),
    Decode(PathBuf, String),
    MissingField { pdk: String, field: &'static str },
    NotFound(String),
    RunfilesIo(std::io::Error),
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(path, error) => write!(f, "{}: {error}", path.display()),
            Error::Decode(path, error) => {
                write!(f, "{}: invalid PdkManifest: {error}", path.display())
            }
            Error::MissingField { pdk, field } => {
                write!(f, "PDK manifest for '{pdk}' has no {field}")
            }
            Error::RunfilesIo(error) => write!(f, "runfiles: {error}"),
            Error::NotFound(words) | Error::Other(words) => f.write_str(words),
        }
    }
}

fn map_runfiles_error(error: runfiles::RunfilesError) -> Error {
    match error {
        runfiles::RunfilesError::RunfilesManifestIoError(io_err)
        | runfiles::RunfilesError::RunfilesDirIoError(io_err)
        | runfiles::RunfilesError::RepoMappingIoError(io_err)
        | runfiles::RunfilesError::RunfileIoError(io_err) => Error::RunfilesIo(io_err),
        runfiles::RunfilesError::RunfilesDirNotFound => {
            Error::NotFound("runfiles: runfiles directory was not found".to_string())
        }
        other => Error::Other(format!("runfiles: {other}")),
    }
}

fn create_runfiles() -> runfiles::Result<runfiles::Runfiles> {
    if std::env::var_os("RUNFILES_MANIFEST_FILE")
        .filter(|v| !v.is_empty())
        .is_some()
    {
        return runfiles::Runfiles::create();
    }
    for name in ["RUNFILES_DIR", "TEST_SRCDIR"] {
        if let Some(dir) = std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
        {
            return runfiles::Runfiles::builder().directory(dir).build();
        }
    }
    runfiles::Runfiles::create()
}

fn lookup_in(rf: &runfiles::Runfiles, raw: &str) -> Option<PathBuf> {
    if raw.is_empty() {
        return None;
    }
    if raw.starts_with('/') {
        return Some(PathBuf::from(raw));
    }
    let mut prefix = raw;
    loop {
        if let Some(base) = rf.rlocation_from(prefix, "") {
            let rest = &raw[prefix.len()..];
            return Some(match rest.strip_prefix('/') {
                Some(tail) if !tail.is_empty() => base.join(tail),
                _ => base,
            });
        }
        prefix = &prefix[..prefix.rfind('/')?];
    }
}

/// Derives the Bazel execution root by stripping `self_exec_path` (the
/// manifest's own `File.path`) from the canonicalized `manifest_path`. Works
/// identically under `bazel run`, standalone binaries, and build actions
/// without reading environment variables or searching for `bazel-out`.
fn execroot_from_manifest(manifest_path: &Path, self_exec_path: &str) -> Option<PathBuf> {
    if self_exec_path.is_empty() {
        return None;
    }
    let suffix = Path::new(self_exec_path);
    if suffix.is_absolute() {
        return None;
    }
    let suffix_parts: Vec<_> = suffix.components().collect();
    if suffix_parts.is_empty() {
        return None;
    }
    let resolved = std::fs::canonicalize(manifest_path).ok()?;
    let resolved_parts: Vec<_> = resolved.components().collect();
    if resolved_parts.len() > suffix_parts.len()
        && resolved_parts[resolved_parts.len() - suffix_parts.len()..] == suffix_parts[..]
    {
        let mut root = PathBuf::new();
        for part in &resolved_parts[..resolved_parts.len() - suffix_parts.len()] {
            root.push(part.as_os_str());
        }
        return Some(root);
    }
    None
}

/// A decoded `PdkManifest` ready to resolve individual PDK file paths on demand.
pub struct LoadedManifest {
    manifest: PdkManifest,
    runfiles: Option<runfiles::Runfiles>,
    execroot: Option<PathBuf>,
}

impl LoadedManifest {
    /// Decodes a binary `PdkManifest` from `path`.
    pub fn load(path: &Path) -> Result<Self, Error> {
        let bytes = std::fs::read(path).map_err(|error| Error::Io(path.to_path_buf(), error))?;
        let manifest = PdkManifest::decode_from_slice(&bytes)
            .map_err(|error| Error::Decode(path.to_path_buf(), error.to_string()))?;
        let kind = manifest.path_kind.as_known().ok_or_else(|| {
            Error::Other(format!(
                "{}: unknown PdkManifest.path_kind {}",
                path.display(),
                manifest.path_kind.to_i32()
            ))
        })?;
        let (runfiles, execroot) = match kind {
            PathKind::EXEC_PATH => (
                None,
                execroot_from_manifest(path, &manifest.manifest_exec_path),
            ),
            PathKind::RLOCATION_PATH => {
                (Some(create_runfiles().map_err(map_runfiles_error)?), None)
            }
            PathKind::PATH_KIND_UNSPECIFIED => {
                return Err(Error::Other(format!(
                    "{}: PdkManifest.path_kind must be EXEC_PATH or RLOCATION_PATH",
                    path.display()
                )));
            }
        };
        Ok(Self {
            manifest,
            runfiles,
            execroot,
        })
    }

    /// The PDK's short name (`PdkManifest.name`).
    pub fn name(&self) -> &str {
        &self.manifest.name
    }

    /// Resolves a single file field from the manifest and verifies it exists.
    pub fn resolve(&self, raw: &str, field: &'static str) -> Result<PathBuf, Error> {
        if raw.is_empty() {
            return Err(Error::MissingField {
                pdk: self.manifest.name.clone(),
                field,
            });
        }
        match &self.runfiles {
            None => {
                let path = PathBuf::from(raw);
                match path.try_exists() {
                    Ok(true) => Ok(path),
                    Ok(false) => {
                        if !path.is_absolute()
                            && let Some(execroot) = &self.execroot
                        {
                            let candidate = execroot.join(&path);
                            return match candidate.try_exists() {
                                Ok(true) => Ok(candidate),
                                Ok(false) => Err(Error::NotFound(format!(
                                    "{raw} ({field} of '{}') does not exist",
                                    self.manifest.name
                                ))),
                                Err(error) => Err(Error::Io(candidate, error)),
                            };
                        }
                        Err(Error::NotFound(format!(
                            "{raw} ({field} of '{}') does not exist",
                            self.manifest.name
                        )))
                    }
                    Err(error) => Err(Error::Io(path, error)),
                }
            }
            Some(rf) => match lookup_in(rf, raw) {
                Some(found) => match found.try_exists() {
                    Ok(true) => Ok(found),
                    Ok(false) => Err(Error::NotFound(format!(
                        "{raw} ({field} of '{}') is not in the runfiles; is the PDK file a dependency?",
                        self.manifest.name
                    ))),
                    Err(error) => Err(Error::Io(found, error)),
                },
                None => Err(Error::NotFound(format!(
                    "{raw} ({field} of '{}') is not in the runfiles; is the PDK file a dependency?",
                    self.manifest.name
                ))),
            },
        }
    }

    /// Resolves the compiled `ledare.Pdk` descriptor `.binpb`.
    pub fn descriptor_path(&self) -> Result<PathBuf, Error> {
        self.resolve(&self.manifest.descriptor, "descriptor")
    }

    /// Resolves `PDK_ROOT` (the parent directory of the `root` marker file).
    pub fn root_dir(&self) -> Result<PathBuf, Error> {
        let marker = self.resolve(&self.manifest.root, "root")?;
        marker.parent().map(Path::to_path_buf).ok_or_else(|| {
            Error::Other(format!(
                "{}: root marker has no parent directory",
                marker.display()
            ))
        })
    }

    /// Resolves the compiled `ledare.ModelBins` `.binpb`.
    pub fn model_bins_path(&self) -> Result<PathBuf, Error> {
        self.resolve(&self.manifest.model_bins, "model_bins")
    }

    /// Resolves the compiled `ledare.Signoff` `.binpb`.
    pub fn signoff_path(&self) -> Result<PathBuf, Error> {
        self.resolve(&self.manifest.signoff, "signoff")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ledare_pdk_manifest_test_{}_{}",
            std::process::id(),
            label
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn exec_path_resolves_descriptor_root_and_model_bins() {
        let dir = temp_dir("exec_ok");
        let pdk_root = dir.join("pdk");
        std::fs::create_dir_all(&pdk_root).expect("pdk dir");
        let root_marker = pdk_root.join("PDK_ROOT");
        let descriptor = dir.join("custom.binpb");
        let model_bins = dir.join("custom_model_bins.binpb");
        std::fs::write(&root_marker, b"").expect("root marker");
        std::fs::write(&descriptor, b"desc").expect("descriptor");
        std::fs::write(&model_bins, b"bins").expect("bins");

        let manifest = PdkManifest {
            name: "custom".into(),
            path_kind: PathKind::EXEC_PATH.into(),
            descriptor: descriptor.to_string_lossy().into_owned(),
            root: root_marker.to_string_lossy().into_owned(),
            model_bins: model_bins.to_string_lossy().into_owned(),
            ..Default::default()
        };
        let manifest_path = dir.join("custom_manifest.binpb");
        std::fs::write(&manifest_path, manifest.encode_to_vec()).expect("write manifest");

        let loaded = LoadedManifest::load(&manifest_path).expect("load manifest");
        assert_eq!(loaded.name(), "custom");
        assert_eq!(loaded.descriptor_path().expect("descriptor"), descriptor);
        assert_eq!(loaded.root_dir().expect("root"), pdk_root);
        assert_eq!(loaded.model_bins_path().expect("bins"), model_bins);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unspecified_path_kind_and_missing_fields() {
        let dir = temp_dir("errors");
        let bad_kind_path = dir.join("bad_kind.binpb");
        std::fs::write(
            &bad_kind_path,
            PdkManifest {
                name: "x".into(),
                ..Default::default()
            }
            .encode_to_vec(),
        )
        .expect("write");
        let err = LoadedManifest::load(&bad_kind_path)
            .err()
            .expect("error")
            .to_string();
        assert!(err.contains("path_kind"), "{err}");

        let empty_fields_path = dir.join("empty.binpb");
        std::fs::write(
            &empty_fields_path,
            PdkManifest {
                name: "x".into(),
                path_kind: PathKind::EXEC_PATH.into(),
                ..Default::default()
            }
            .encode_to_vec(),
        )
        .expect("write");
        let loaded = LoadedManifest::load(&empty_fields_path).expect("load");
        assert!(
            loaded
                .descriptor_path()
                .unwrap_err()
                .to_string()
                .contains("no descriptor")
        );
        assert!(
            loaded
                .root_dir()
                .unwrap_err()
                .to_string()
                .contains("no root")
        );
        assert!(
            loaded
                .model_bins_path()
                .unwrap_err()
                .to_string()
                .contains("no model_bins")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exec_path_resolves_against_execroot_from_manifest_location() {
        use std::os::unix::fs::symlink;

        let dir = temp_dir("execroot_from_manifest");
        let execroot = dir.join("execroot");
        let bin = execroot.join("out").join("cfg").join("bin");
        let manifest_dir = bin.join("pdks").join("custom");
        let descriptor = bin.join("ledare").join("pdk").join("custom.binpb");
        let pdk_root = execroot.join("external").join("custom_repo");
        let root_marker = pdk_root.join("PDK_ROOT");
        std::fs::create_dir_all(&manifest_dir).expect("manifest dir");
        std::fs::create_dir_all(descriptor.parent().unwrap()).expect("descriptor dir");
        std::fs::create_dir_all(&pdk_root).expect("pdk root");
        std::fs::write(&descriptor, b"desc").expect("descriptor");
        std::fs::write(&root_marker, b"").expect("root marker");

        let self_exec = "out/cfg/bin/pdks/custom/custom_manifest.binpb";
        let manifest = PdkManifest {
            name: "custom".into(),
            path_kind: PathKind::EXEC_PATH.into(),
            manifest_exec_path: self_exec.into(),
            descriptor: "out/cfg/bin/ledare/pdk/custom.binpb".into(),
            root: "external/custom_repo/PDK_ROOT".into(),
            ..Default::default()
        };
        let real_manifest = manifest_dir.join("custom_manifest.binpb");
        std::fs::write(&real_manifest, manifest.encode_to_vec()).expect("write manifest");

        // Follow a symlinked `bazel-bin`-style path without any environment
        // variable or "bazel-out" segment in the path.
        let workspace = dir.join("workspace");
        std::fs::create_dir_all(&workspace).expect("workspace");
        symlink(&bin, workspace.join("bazel-bin")).expect("symlink bazel-bin");
        let via_symlink = workspace
            .join("bazel-bin")
            .join("pdks")
            .join("custom")
            .join("custom_manifest.binpb");

        let loaded = LoadedManifest::load(&via_symlink).expect("load via symlink");
        assert_eq!(
            loaded.descriptor_path().expect("descriptor"),
            std::fs::canonicalize(&descriptor).expect("canon descriptor")
        );
        assert_eq!(
            loaded.root_dir().expect("root"),
            std::fs::canonicalize(&pdk_root).expect("canon pdk_root")
        );

        // A manifest whose `manifest_exec_path` does not match its location
        // does not guess an execroot and fails cleanly on relative paths.
        let mismatched = PdkManifest {
            manifest_exec_path: "other/dir/custom_manifest.binpb".into(),
            ..manifest
        };
        let bad_path = dir.join("elsewhere.binpb");
        std::fs::write(&bad_path, mismatched.encode_to_vec()).expect("write mismatched");
        let loaded_bad = LoadedManifest::load(&bad_path).expect("load mismatched");
        let err = loaded_bad
            .descriptor_path()
            .expect_err("relative path must not resolve without matching execroot");
        assert!(err.to_string().contains("does not exist"), "{err}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
