// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An append-only byte spool backed by an anonymous file, so a caller can
//! accumulate large byte streams on disk without keeping them in memory and
//! copy them out again through a bounded buffer:
//!
//! - [`Spool`] names the directory in which anonymous files are created.
//!   Each file is opened with `create_new` under a per-process, per-spool
//!   name and unlinked immediately while its handle stays open, leaving no
//!   named file on disk outside the short create-to-unlink window to collide
//!   with an output or require cleanup on exit. An empty named file can be
//!   left only by a kill inside that window or by an unlink that fails, which
//!   is returned as an error.
//! - [`Writer`] appends bytes either in memory ([`Writer::memory`]) or to a
//!   lazily created anonymous spool ([`Writer::spooled`]), opening the file
//!   only on the first non-empty write, and finalises them into a shared
//!   [`Bytes`] handle ([`Writer::finish`]).
//! - [`Bytes`] knows its length without reading a spooled file back and
//!   streams its bytes to any [`std::io::Write`] through a bounded
//!   [`COPY_BUFFER_BYTES`] buffer using positional reads
//!   ([`std::os::unix::fs::FileExt::read_at`]), so several holders can copy
//!   from the same spool repeatedly or concurrently without sharing a cursor.
//!
//! All failures are reported as plain [`std::io::Error`] values.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Bounded buffer size used when copying spooled bytes to a writer.
pub const COPY_BUFFER_BYTES: usize = 64 * 1024;

/// Monotonic identifier distinguishing [`Spool`] instances in one process.
static INSTANCE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Temporary filename used during the short create-to-unlink window.
fn creation_name(pid: u32, id: u64, seq: u64, tag: &str) -> String {
    format!(".ledare_spool.{pid}.{id}.{seq}.{tag}")
}

/// A directory in which anonymous spool files are created.
///
/// Each file is opened with `create_new` and unlinked immediately while the
/// open handle is kept, so no named file remains on disk outside that short
/// window, and after a successful unlink closing the last handle lets the
/// OS reclaim the inode whether the action succeeds or fails. A failed
/// unlink (`remove_file`) leaves the empty named file and returns its error,
/// which fails the action.
#[derive(Clone, Debug)]
pub struct Spool {
    directory: PathBuf,
    id: u64,
    next: Arc<AtomicU64>,
    #[cfg(test)]
    created: Arc<AtomicU64>,
}

impl Spool {
    /// A spool that creates its anonymous files in `directory`.
    pub fn new(directory: PathBuf) -> Spool {
        Spool {
            directory,
            id: INSTANCE_COUNTER.fetch_add(1, Ordering::Relaxed),
            next: Arc::new(AtomicU64::new(0)),
            #[cfg(test)]
            created: Arc::new(AtomicU64::new(0)),
        }
    }

    /// A spool that creates its anonymous files in the same directory as
    /// `path`, or `.` when `path` has no parent directory.
    pub fn beside(path: &Path) -> Spool {
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Spool::new(directory.to_path_buf())
    }

    /// The directory in which anonymous files are created.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Opens a fresh anonymous read/write file in `self.directory`, advancing
    /// past any pre-existing filename (for example from a run killed in the
    /// short create-to-unlink window) and unlinking the path immediately.
    fn create_anonymous(&self, tag: &str) -> io::Result<File> {
        let pid = std::process::id();
        let mut last = None;
        for _ in 0..10_000 {
            let seq = self.next.fetch_add(1, Ordering::Relaxed);
            let path = self.directory.join(creation_name(pid, self.id, seq, tag));
            match OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => {
                    if let Err(error) = std::fs::remove_file(&path) {
                        return Err(annotate(&path, error));
                    }
                    #[cfg(test)]
                    self.created.fetch_add(1, Ordering::Relaxed);
                    return Ok(file);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    last = Some((path, error));
                }
                Err(error) => return Err(annotate(&path, error)),
            }
        }
        let (path, error) = last.expect("at least one attempt");
        Err(annotate(&path, error))
    }

    /// Number of anonymous spool files created through this spool so far.
    #[cfg(test)]
    pub(crate) fn created_count(&self) -> u64 {
        self.created.load(Ordering::Relaxed)
    }

    /// Temporary filename this spool will try `offset` steps from now for
    /// `tag` before unlinking it.
    #[cfg(test)]
    pub(crate) fn probe_name(&self, offset: u64, tag: &str) -> String {
        let seq = self.next.load(Ordering::Relaxed) + offset;
        creation_name(std::process::id(), self.id, seq, tag)
    }
}

/// Attaches `path` to `error` while preserving its [`io::ErrorKind`].
fn annotate(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// An open anonymous spool file being appended to by position so bytes do
/// not stay buffered in user-space memory after `append`.
struct OpenSpool {
    file: File,
    label: String,
    len: u64,
}

impl OpenSpool {
    /// Appends `bytes` at `self.len` directly to the underlying file.
    fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file
            .write_all_at(bytes, self.len)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", self.label)))?;
        self.len += bytes.len() as u64;
        Ok(())
    }

    /// Hands the open handle to an immutable [`SpoolFile`] for positional
    /// reading.
    fn finish(self) -> SpoolFile {
        SpoolFile {
            file: self.file,
            len: self.len,
        }
    }
}

/// A finished anonymous spool file whose byte length is known without
/// loading it back. Multiple holders across threads may copy from it
/// repeatedly or concurrently because every copy reads by explicit offset
/// (`read_at`).
#[derive(Debug)]
struct SpoolFile {
    file: File,
    len: u64,
}

impl SpoolFile {
    /// Streams all `self.len` bytes into `out` through a bounded buffer,
    /// reading from offset 0 with [`FileExt::read_at`].
    fn copy_to(&self, out: &mut (impl Write + ?Sized)) -> io::Result<()> {
        if self.len == 0 {
            return Ok(());
        }
        let capacity = usize::try_from(self.len.min(COPY_BUFFER_BYTES as u64))
            .expect("copy buffer fits in usize");
        let mut buffer = vec![0u8; capacity];
        let mut offset: u64 = 0;
        while offset < self.len {
            let remaining = (self.len - offset).min(buffer.len() as u64) as usize;
            let read = match self.file.read_at(&mut buffer[..remaining], offset) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        format!(
                            "anonymous spool ended early (expected {} bytes, read {})",
                            self.len, offset
                        ),
                    ));
                }
                Ok(n) => n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            out.write_all(&buffer[..read])?;
            offset += read as u64;
        }
        Ok(())
    }
}

/// Internal backing for [`Writer`].
enum WriterInner {
    Memory(Vec<u8>),
    Spooled {
        spool: Spool,
        tag: &'static str,
        open: Option<OpenSpool>,
    },
}

/// An append-only byte writer backed either by memory or by a lazily opened
/// anonymous spool file.
pub struct Writer(WriterInner);

impl Default for Writer {
    fn default() -> Writer {
        Writer::memory()
    }
}

impl Writer {
    /// A writer that accumulates appended bytes in memory.
    pub fn memory() -> Writer {
        Writer(WriterInner::Memory(Vec::new()))
    }

    /// A writer that lazily creates an anonymous spool file tagged `tag` in
    /// `spool` on its first non-empty write.
    pub fn spooled(spool: Spool, tag: &'static str) -> Writer {
        Writer(WriterInner::Spooled {
            spool,
            tag,
            open: None,
        })
    }

    /// Appends `bytes`, creating and unlinking the anonymous spool file on
    /// the first non-empty write when spooled.
    pub fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        match &mut self.0 {
            WriterInner::Memory(buffer) => {
                buffer.extend_from_slice(bytes);
                Ok(())
            }
            WriterInner::Spooled { spool, tag, open } => {
                let target = match open {
                    Some(target) => target,
                    None => {
                        let file = spool.create_anonymous(tag)?;
                        open.insert(OpenSpool {
                            file,
                            label: format!("{} ({tag} spool)", spool.directory().display()),
                            len: 0,
                        })
                    }
                };
                target.append(bytes)
            }
        }
    }

    /// Number of bytes appended since creation or the last `discard`/`finish`.
    pub fn len(&self) -> u64 {
        match &self.0 {
            WriterInner::Memory(buffer) => buffer.len() as u64,
            WriterInner::Spooled { open, .. } => open.as_ref().map_or(0, |o| o.len),
        }
    }

    /// Whether no bytes are currently held by this writer.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Discards all bytes written so far, freeing memory or closing the
    /// anonymous spool handle so the OS reclaims its space immediately.
    pub fn discard(&mut self) {
        match &mut self.0 {
            WriterInner::Memory(buffer) => *buffer = Vec::new(),
            WriterInner::Spooled { open, .. } => *open = None,
        }
    }

    /// Finalises the bytes written so far into a cheaply cloneable [`Bytes`]
    /// handle and resets the writer to empty.
    pub fn finish(&mut self) -> Bytes {
        match &mut self.0 {
            WriterInner::Memory(buffer) => Bytes::memory(std::mem::take(buffer)),
            WriterInner::Spooled { open, .. } => match open.take() {
                Some(open) => Bytes(BytesInner::Spooled(Arc::new(open.finish()))),
                None => Bytes::default(),
            },
        }
    }

    /// Number of written bytes currently held in memory (always 0 when
    /// spooled).
    pub fn in_memory_bytes(&self) -> usize {
        match &self.0 {
            WriterInner::Memory(buffer) => buffer.len(),
            WriterInner::Spooled { .. } => 0,
        }
    }
}

impl Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.append(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Internal backing for [`Bytes`].
#[derive(Clone, Debug)]
enum BytesInner {
    Memory(Arc<Vec<u8>>),
    Spooled(Arc<SpoolFile>),
}

/// Shared, immutable bytes backed either by memory or by an anonymous spool
/// file whose length is known without reading it back.
#[derive(Clone, Debug)]
pub struct Bytes(BytesInner);

impl Default for Bytes {
    fn default() -> Bytes {
        Bytes(BytesInner::Memory(Arc::new(Vec::new())))
    }
}

impl Bytes {
    /// An in-memory byte buffer holding `bytes`.
    pub fn memory(bytes: Vec<u8>) -> Bytes {
        Bytes(BytesInner::Memory(Arc::new(bytes)))
    }

    /// Length in bytes, without reading a spooled file back.
    pub fn len(&self) -> u64 {
        match &self.0 {
            BytesInner::Memory(bytes) => bytes.len() as u64,
            BytesInner::Spooled(spool) => spool.len,
        }
    }

    /// Whether the byte buffer has length 0.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether these bytes live in an anonymous spool file rather than in
    /// memory.
    pub fn is_spooled(&self) -> bool {
        matches!(self.0, BytesInner::Spooled(_))
    }

    /// Number of bytes held in memory (0 when spooled).
    pub fn in_memory_bytes(&self) -> usize {
        match &self.0 {
            BytesInner::Memory(bytes) => bytes.len(),
            BytesInner::Spooled(_) => 0,
        }
    }

    /// Unwraps an in-memory byte buffer without copying when unshared;
    /// returns `None` if backed by an anonymous spool file.
    pub fn into_memory(self) -> Option<Vec<u8>> {
        match self.0 {
            BytesInner::Memory(bytes) => {
                Some(Arc::try_unwrap(bytes).unwrap_or_else(|arc| (*arc).clone()))
            }
            BytesInner::Spooled(_) => None,
        }
    }

    /// Copies the bytes into `out`, streaming a spooled file through a
    /// bounded [`COPY_BUFFER_BYTES`] buffer with positional reads.
    pub fn copy_to(&self, out: &mut (impl Write + ?Sized)) -> io::Result<()> {
        match &self.0 {
            BytesInner::Memory(bytes) => out.write_all(bytes),
            BytesInner::Spooled(spool) => spool.copy_to(out),
        }
    }
}

#[cfg(test)]
#[path = "spool_tests.rs"]
mod tests;
