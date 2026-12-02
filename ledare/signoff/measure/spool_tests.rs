// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for [`crate::spool`]: lazy creation, anonymous unlinked files
//! with no name on disk after creation, collision avoidance, length queries,
//! repeated, interleaved, and multi-threaded concurrent positional copies
//! through a bounded buffer, discard semantics, in-memory mode, and plain
//! `std::io::Error` propagation.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::{Bytes, COPY_BUFFER_BYTES, Spool, SpoolFile, Writer};
use crate::pools_testing::Scratch;

/// Every entry name in `directory`, sorted.
fn entries(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .expect("read directory")
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// A deterministic byte pattern of `len` bytes spanning more than one copy
/// buffer so every offset produces distinct data.
fn pattern(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| ((i.wrapping_mul(31) ^ (i >> 7)) & 0xff) as u8)
        .collect()
}

/// `Spool::beside` uses the parent directory of a nested path and falls back
/// to `.` for bare filenames.
#[test]
fn beside_resolves_parent_or_current_directory() {
    assert_eq!(
        Spool::beside(Path::new("/a/b/out.binpb")).directory(),
        Path::new("/a/b")
    );
    assert_eq!(
        Spool::beside(Path::new("out.binpb")).directory(),
        Path::new(".")
    );
    assert_eq!(
        Spool::new(PathBuf::from("/x/y")).directory(),
        Path::new("/x/y")
    );
}

/// Creating a spooled `Writer` and writing empty slices never touches disk,
/// even when the target directory does not exist; only the first non-empty
/// write creates an anonymous file.
#[test]
fn lazy_creation_skips_disk_until_first_non_empty_write() {
    let scratch = Scratch::new("spool_lazy");
    let spool = Spool::new(scratch.0.join("does_not_exist"));

    let mut writer = Writer::spooled(spool.clone(), "empty");
    assert!(writer.is_empty());
    assert_eq!(writer.len(), 0);
    writer.append(b"").expect("empty write skips disk");
    assert!(writer.is_empty());
    assert_eq!(writer.in_memory_bytes(), 0);
    assert_eq!(spool.created_count(), 0);

    let finished = writer.finish();
    assert!(finished.is_empty());
    assert_eq!(finished.len(), 0);
    assert!(!finished.is_spooled());
    assert_eq!(spool.created_count(), 0);

    let mut out = Vec::new();
    finished.copy_to(&mut out).expect("copy empty");
    assert!(out.is_empty());
}

/// A spooled file has no directory entry immediately after creation, holds
/// zero bytes in memory, survives another file taking its former creation
/// name, and skips any pre-existing filename without overwriting or
/// unlinking it.
#[test]
fn anonymous_spool_leaves_no_name_on_disk_and_avoids_collisions() {
    let scratch = Scratch::new("spool_anon");
    let spool = Spool::new(scratch.0.clone());

    // Plant a pre-existing file at the first candidate name (as if a process
    // died in the short create-to-unlink window).
    let planted_name = spool.probe_name(0, "data");
    let planted_path = scratch.0.join(&planted_name);
    std::fs::write(&planted_path, b"pre-existing").expect("plant file");

    // The spool advances past offset 0 to offset 1, creates it, and unlinks
    // it immediately.
    let created_name = spool.probe_name(1, "data");
    let mut writer = Writer::spooled(spool.clone(), "data");
    writer.append(b"anonymous payload").expect("write");
    assert_eq!(spool.created_count(), 1);
    assert_eq!(writer.len(), b"anonymous payload".len() as u64);
    assert!(!writer.is_empty());
    assert_eq!(writer.in_memory_bytes(), 0);
    // Only the planted file exists; the spool itself has no name on disk.
    assert_eq!(entries(&scratch.0), vec![planted_name.clone()]);
    assert_eq!(
        std::fs::read(&planted_path).expect("planted intact"),
        b"pre-existing"
    );

    let bytes = writer.finish();
    assert!(bytes.is_spooled());
    assert_eq!(bytes.in_memory_bytes(), 0);
    assert_eq!(bytes.len(), b"anonymous payload".len() as u64);

    // Writing a regular file at the exact name the spool briefly occupied
    // neither corrupts the live anonymous spool nor gets deleted when the
    // spool drops.
    let reused_path = scratch.0.join(&created_name);
    std::fs::write(&reused_path, b"unrelated output").expect("write reused name");

    let mut copied = Vec::new();
    bytes.copy_to(&mut copied).expect("copy anonymous spool");
    assert_eq!(copied, b"anonymous payload");

    drop(bytes);
    assert_eq!(
        std::fs::read(&reused_path).expect("reused output survives drop"),
        b"unrelated output"
    );
    assert_eq!(
        std::fs::read(&planted_path).expect("planted survives drop"),
        b"pre-existing"
    );
}

/// A `Write` sink that records the largest chunk written to it and, on the
/// first chunk, performs a full nested copy from a second handle to the same
/// `Bytes` spool to prove positional reads do not interfere via a shared
/// cursor.
struct InterleavingWriter<'a> {
    out: Vec<u8>,
    max_chunk: usize,
    peer: Option<&'a Bytes>,
    peer_out: Vec<u8>,
}

impl Write for InterleavingWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.max_chunk = self.max_chunk.max(buf.len());
        self.out.extend_from_slice(buf);
        if let Some(peer) = self.peer.take() {
            peer.copy_to(&mut self.peer_out)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Multi-buffer spooled data reports its exact length without loading back,
/// copies through chunks no larger than `COPY_BUFFER_BYTES`, and produces
/// identical bytes across repeated, interleaved, and concurrent
/// multi-threaded copies from multiple cloned handles.
#[test]
fn repeated_interleaved_and_concurrent_copies_use_bounded_buffers() {
    let scratch = Scratch::new("spool_copy");
    let expected = pattern(3 * COPY_BUFFER_BYTES + 1379);

    let mut writer = Writer::spooled(Spool::new(scratch.0.clone()), "stream");
    // Exercise both `append` and the `std::io::Write` trait across chunks.
    writer.append(&expected[..100]).expect("append first chunk");
    writer
        .write_all(&expected[100..COPY_BUFFER_BYTES + 500])
        .expect("write middle chunk");
    writer
        .append(&expected[COPY_BUFFER_BYTES + 500..])
        .expect("append tail chunk");
    assert_eq!(writer.len(), expected.len() as u64);
    assert_eq!(writer.in_memory_bytes(), 0);
    assert!(entries(&scratch.0).is_empty());

    let first = writer.finish();
    let second = first.clone();
    assert!(first.is_spooled());
    assert_eq!(first.len(), expected.len() as u64);
    assert_eq!(first.in_memory_bytes(), 0);
    assert!(first.clone().into_memory().is_none());

    // Interleave a full copy of `second` midway through copying `first`.
    let mut sink = InterleavingWriter {
        out: Vec::new(),
        max_chunk: 0,
        peer: Some(&second),
        peer_out: Vec::new(),
    };
    first.copy_to(&mut sink).expect("interleaved copy");
    assert_eq!(sink.out, expected);
    assert_eq!(sink.peer_out, expected);
    assert!(sink.max_chunk > 0 && sink.max_chunk <= COPY_BUFFER_BYTES);

    // Copy concurrently from four threads at once via cloned `Bytes` handles.
    let barrier = std::sync::Barrier::new(4);
    let results: Vec<Vec<u8>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let handle = first.clone();
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    let mut buf = Vec::new();
                    let writer: &mut dyn Write = &mut buf;
                    handle.copy_to(writer).expect("concurrent copy");
                    buf
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("thread finished"))
            .collect()
    });
    for copied in results {
        assert_eq!(copied, expected);
    }

    // A subsequent copy from `first` starts cleanly at offset 0 again.
    let mut again = Vec::new();
    first.copy_to(&mut again).expect("repeated copy");
    assert_eq!(again, expected);
}

/// `discard` drops buffered bytes or closes an open anonymous spool so a
/// subsequent `finish` is empty and later writes start fresh; in-memory
/// writers report their byte counts and copy identically.
#[test]
fn discard_and_in_memory_writer() {
    let scratch = Scratch::new("spool_discard");

    let mut spooled = Writer::spooled(Spool::new(scratch.0.clone()), "discard");
    spooled.append(b"old bytes").expect("write old");
    assert_eq!(spooled.len(), 9);
    spooled.discard();
    assert!(spooled.is_empty());
    let empty = spooled.finish();
    assert!(empty.is_empty());
    assert!(!empty.is_spooled());

    spooled.append(b"fresh").expect("write fresh");
    let fresh = spooled.finish();
    assert!(fresh.is_spooled());
    assert_eq!(fresh.len(), 5);
    let mut out = Vec::new();
    fresh.copy_to(&mut out).expect("copy fresh");
    assert_eq!(out, b"fresh");

    let mut mem = Writer::default();
    mem.append(b"abc").expect("mem write");
    assert_eq!(mem.len(), 3);
    assert_eq!(mem.in_memory_bytes(), 3);
    mem.discard();
    assert_eq!(mem.in_memory_bytes(), 0);
    mem.append(b"hello").expect("mem write 2");
    let held = mem.finish();
    assert!(!held.is_spooled());
    assert_eq!(held.len(), 5);
    assert_eq!(held.in_memory_bytes(), 5);
    let mut mem_out = Vec::new();
    held.copy_to(&mut mem_out).expect("copy mem");
    assert_eq!(mem_out, b"hello");
    assert_eq!(held.into_memory(), Some(b"hello".to_vec()));
}

/// A `Write` sink that always fails with `BrokenPipe`.
struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "sink closed"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Spool errors are plain `std::io::Error`s: missing directory, non-directory
/// path, destination write error, and truncated anonymous file.
#[test]
fn io_errors_propagate_with_error_kind() {
    let scratch = Scratch::new("spool_errors");

    // Non-existent directory -> NotFound naming the path.
    let missing = scratch.0.join("missing_dir");
    let mut writer = Writer::spooled(Spool::new(missing.clone()), "err");
    let err = writer.append(b"data").expect_err("missing dir fails");
    assert_eq!(err.kind(), io::ErrorKind::NotFound);
    assert!(
        err.to_string().contains(&missing.display().to_string()),
        "{err}"
    );

    // Regular file in place of directory -> IO error.
    let not_a_dir = scratch.0.join("a_file");
    std::fs::write(&not_a_dir, b"x").expect("create file");
    let mut bad = Writer::spooled(Spool::new(not_a_dir), "err");
    assert!(bad.append(b"data").is_err());

    // Destination writer error propagates from `copy_to`.
    let mut good = Writer::spooled(Spool::new(scratch.0.clone()), "ok");
    good.append(b"payload").expect("write");
    let bytes = good.finish();
    let err = bytes
        .copy_to(&mut FailingWriter)
        .expect_err("destination fails");
    assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);

    // A truncated anonymous file fails with `UnexpectedEof`.
    let spool = Spool::new(scratch.0.clone());
    let mut file = spool.create_anonymous("trunc").expect("create");
    file.write_all(b"short").expect("write");
    let truncated = SpoolFile { file, len: 100 };
    let mut sink = Vec::new();
    let err = truncated
        .copy_to(&mut sink)
        .expect_err("truncated spool fails");
    assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
}
