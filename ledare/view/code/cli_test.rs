// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end tests of the `code_view` CLI binary.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env::var("CODE_VIEW_BIN").expect("CODE_VIEW_BIN env"))
}

fn formats_binpb() -> String {
    env::var("FORMATS_BINPB").expect("FORMATS_BINPB env")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env::var("TEST_TMPDIR").expect("TEST_TMPDIR env")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn writes_standalone_page_and_creates_parent_directories() {
    let dir = temp_dir("standalone");
    let output = dir.join("nested/out.html");
    let status = Command::new(bin())
        .arg(format!("--formats={}", formats_binpb()))
        .arg(env::var("SAMPLE_BUILD").expect("SAMPLE_BUILD env"))
        .arg(format!("--output={}", output.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .status()
        .expect("run code_view");
    assert!(status.success());

    let html = fs::read_to_string(&output).expect("read output");
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains(r#"data-language="starlark""#));
    assert!(html.contains(r#"<span class="badge">Starlark</span>"#));
    assert!(html.contains("<a-k>load</a-k>"));
    assert!(html.contains("<a-f>rust_library</a-f>"));
}

#[test]
fn default_formats_uses_cwd_and_explicit_formats_uses_workdir() {
    let dir = temp_dir("workdir");
    fs::write(
        dir.join("block.stk"),
        "row = nmos(\"core\")\nt := track(wire(net(\"a\"), free_end(\"right\")))\n",
    )
    .expect("write input");

    // Place a corrupt file at the same relative path inside workdir to verify
    // it cannot shadow `--default-formats` (which resolves against CWD).
    let shadowed = dir.join(formats_binpb());
    fs::create_dir_all(shadowed.parent().unwrap()).expect("create parent");
    fs::write(&shadowed, b"not a valid proto").expect("write bogus workdir file");

    // Simulates `bazel run`: CWD holds the `data` formats file (`FORMATS_BINPB`),
    // while input and output are relative to `BUILD_WORKING_DIRECTORY`.
    let status = Command::new(bin())
        .args([
            &format!("--default-formats={}", formats_binpb()),
            "block.stk",
            "--output=out/block.fragment.html",
            "--fragment",
            "--id=stk-1",
            "--height=300",
            "--no-line-numbers",
            "--no-header",
        ])
        .env("BUILD_WORKING_DIRECTORY", &dir)
        .status()
        .expect("run code_view");
    assert!(status.success());

    let html = fs::read_to_string(dir.join("out/block.fragment.html")).expect("read fragment");
    assert!(html.starts_with(
        r#"<div id="stk-1" class="ledare-view code-view" data-language="python" style="display:block;height:300px"><template shadowrootmode="open">"#
    ));
    assert!(html.contains("<a-o>:=</a-o>"));
    assert!(!html.contains(r#"class="bar""#));
    assert!(!html.contains(r#"class="ln""#));

    let with_header = Command::new(bin())
        .args([
            &format!("--default-formats={}", formats_binpb()),
            "block.stk",
            "--output=out/block.html",
            "--fragment",
        ])
        .env("BUILD_WORKING_DIRECTORY", &dir)
        .status()
        .expect("run code_view");
    assert!(with_header.success());
    let header_html = fs::read_to_string(dir.join("out/block.html")).expect("read output");
    assert!(header_html.contains(r#"<span class="badge">Stick Diagram</span>"#));

    // Explicit `--formats` resolves strictly against `BUILD_WORKING_DIRECTORY`:
    // remove the bogus file and verify it does NOT fall back to CWD's runfile.
    fs::remove_file(&shadowed).expect("remove bogus file");
    let missing_explicit = Command::new(bin())
        .args([
            &format!("--default-formats={}", formats_binpb()),
            &format!("--formats={}", formats_binpb()),
            "block.stk",
            "--output=out/should_fail.html",
        ])
        .env("BUILD_WORKING_DIRECTORY", &dir)
        .output()
        .expect("run code_view");
    assert!(
        !missing_explicit.status.success(),
        "explicit --formats must not fall back to CWD runfile"
    );
}

#[test]
fn explicit_language_skips_loading_formats_table() {
    let dir = temp_dir("explicit_language");
    fs::write(dir.join("snippet.txt"), "def f():\n    return 1\n").expect("write input");
    let output = dir.join("out.html");
    let status = Command::new(bin())
        .arg("--formats=does_not_exist.binpb")
        .arg("--language=python")
        .arg(dir.join("snippet.txt"))
        .arg(format!("--output={}", output.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .status()
        .expect("run code_view");
    assert!(status.success());

    let html = fs::read_to_string(&output).expect("read output");
    assert!(html.contains(r#"data-language="python""#));
    assert!(html.contains("<a-k>def</a-k>"));
}

#[test]
fn refuses_to_overwrite_input_file_including_links() {
    let dir = temp_dir("no_overwrite");
    let original = "x = 1\n";
    let input = dir.join("source.py");
    fs::write(&input, original).expect("write input");

    // Same path directly.
    let same = Command::new(bin())
        .arg("--language=python")
        .arg(&input)
        .arg(format!("--output={}", input.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .output()
        .expect("run code_view");
    assert!(!same.status.success());
    assert_eq!(fs::read_to_string(&input).unwrap(), original);

    #[cfg(unix)]
    {
        // Symlink to input.
        let symlink = dir.join("sym.py");
        std::os::unix::fs::symlink(&input, &symlink).expect("create symlink");
        let via_sym = Command::new(bin())
            .arg("--language=python")
            .arg(&input)
            .arg(format!("--output={}", symlink.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .output()
            .expect("run code_view");
        assert!(!via_sym.status.success());
        assert_eq!(fs::read_to_string(&input).unwrap(), original);

        // Hard link to input.
        let hardlink = dir.join("hard.py");
        fs::hard_link(&input, &hardlink).expect("create hard link");
        let via_hard = Command::new(bin())
            .arg("--language=python")
            .arg(&input)
            .arg(format!("--output={}", hardlink.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .output()
            .expect("run code_view");
        assert!(!via_hard.status.success());
        assert_eq!(fs::read_to_string(&input).unwrap(), original);
    }
}

#[test]
fn refuses_to_overwrite_formats_table_including_links() {
    let dir = temp_dir("no_overwrite_formats");
    let input = dir.join("source.py");
    fs::write(&input, "x = 1\n").expect("write input");

    let table_bytes = fs::read(formats_binpb()).expect("read formats.binpb");
    let table_copy = dir.join("table.binpb");
    fs::write(&table_copy, &table_bytes).expect("write writable formats copy");

    // Same path directly.
    let same = Command::new(bin())
        .arg(format!("--formats={}", table_copy.display()))
        .arg(&input)
        .arg(format!("--output={}", table_copy.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .output()
        .expect("run code_view");
    assert!(!same.status.success());
    assert_eq!(fs::read(&table_copy).unwrap(), table_bytes);

    #[cfg(unix)]
    {
        // Symlink to formats table.
        let symlink = dir.join("sym.binpb");
        std::os::unix::fs::symlink(&table_copy, &symlink).expect("create symlink");
        let via_sym = Command::new(bin())
            .arg(format!("--formats={}", table_copy.display()))
            .arg(&input)
            .arg(format!("--output={}", symlink.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .output()
            .expect("run code_view");
        assert!(!via_sym.status.success());
        assert_eq!(fs::read(&table_copy).unwrap(), table_bytes);

        // Hard link to formats table.
        let hardlink = dir.join("hard.binpb");
        fs::hard_link(&table_copy, &hardlink).expect("create hard link");
        let via_hard = Command::new(bin())
            .arg(format!("--formats={}", table_copy.display()))
            .arg(&input)
            .arg(format!("--output={}", hardlink.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .output()
            .expect("run code_view");
        assert!(!via_hard.status.success());
        assert_eq!(fs::read(&table_copy).unwrap(), table_bytes);
    }
}

#[test]
fn overwrites_existing_longer_output_and_accepts_dev_null() {
    let dir = temp_dir("overwrite_existing");
    let input = dir.join("small.txt");
    fs::write(&input, "hi\n").expect("write input");

    let output = dir.join("out.html");
    fs::write(&output, "X".repeat(65_536)).expect("write longer existing output");

    let status = Command::new(bin())
        .arg("--language=plain")
        .arg("--fragment")
        .arg(&input)
        .arg(format!("--output={}", output.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .status()
        .expect("run code_view");
    assert!(status.success());
    let html = fs::read_to_string(&output).expect("read output");
    assert!(!html.contains("XXXXXXXX"));
    assert!(html.ends_with("</div>"));

    #[cfg(unix)]
    {
        let dev_null = Command::new(bin())
            .arg("--language=plain")
            .arg(&input)
            .arg("--output=/dev/null")
            .env_remove("BUILD_WORKING_DIRECTORY")
            .status()
            .expect("run code_view");
        assert!(dev_null.success());

        // Symlink to an unrelated regular file updates the target while
        // preserving the symlink.
        let real_target = dir.join("real.html");
        fs::write(&real_target, "old target").expect("write target");
        let link = dir.join("link.html");
        std::os::unix::fs::symlink(&real_target, &link).expect("symlink");
        let via_link = Command::new(bin())
            .arg("--language=plain")
            .arg("--fragment")
            .arg(&input)
            .arg(format!("--output={}", link.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .status()
            .expect("run code_view");
        assert!(via_link.success());
        assert!(
            fs::symlink_metadata(&link)
                .expect("lstat")
                .file_type()
                .is_symlink()
        );
        assert!(
            fs::read_to_string(&real_target)
                .expect("read target")
                .ends_with("</div>")
        );

        // Replacing a private (0600) output preserves its mode, both directly
        // and through a symlink, even under a permissive umask (022).
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let priv_dir = temp_dir("private_mode");
        let priv_out = priv_dir.join("private.html");
        fs::write(&priv_out, "old secret").expect("write private");
        fs::set_permissions(&priv_out, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
        let priv_status = Command::new("/bin/sh")
            .args(["-c", "umask 022 && exec \"$@\"", "--"])
            .arg(bin())
            .arg("--language=plain")
            .arg("--fragment")
            .arg(&input)
            .arg(format!("--output={}", priv_out.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .status()
            .expect("run private code_view");
        assert!(priv_status.success());
        assert_eq!(
            fs::metadata(&priv_out).expect("stat").mode() & 0o777,
            0o600,
            "direct private output must preserve 0600 mode"
        );

        let priv_link = priv_dir.join("private_link.html");
        std::os::unix::fs::symlink(&priv_out, &priv_link).expect("symlink private");
        let priv_link_status = Command::new("/bin/sh")
            .args(["-c", "umask 022 && exec \"$@\"", "--"])
            .arg(bin())
            .arg("--language=plain")
            .arg("--fragment")
            .arg(&input)
            .arg(format!("--output={}", priv_link.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .status()
            .expect("run private link code_view");
        assert!(priv_link_status.success());
        assert_eq!(
            fs::metadata(&priv_out).expect("stat").mode() & 0o777,
            0o600,
            "symlinked private output must preserve 0600 mode"
        );

        // Under a small file-size limit with default SIGXFSZ disposition, a
        // failing write must leave an existing output intact with no extra
        // files created.
        let limited_dir = temp_dir("fsize_limit");
        let existing = limited_dir.join("existing.html");
        let previous = "previous valid render\n";
        fs::write(&existing, previous).expect("write existing");
        let res = Command::new("/bin/sh")
            .args(["-c", "ulimit -f 2 && exec \"$@\"", "--"])
            .arg(bin())
            .arg("--language=plain")
            .arg(&input)
            .arg(format!("--output={}", existing.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .output()
            .expect("run limited code_view");
        assert_eq!(res.status.code(), Some(1), "expected clean exit code 1");
        assert_eq!(
            fs::read_to_string(&existing).expect("read existing"),
            previous
        );
        let entries: Vec<_> = fs::read_dir(&limited_dir)
            .expect("read dir")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(entries, vec!["existing.html"]);

        // Dangling symlink under the same file-size limit must not leave a
        // partial target file or temporary file behind; without the limit it
        // populates the target while preserving the symlink.
        let dangling_dir = temp_dir("dangling_symlink");
        let missing_target = dangling_dir.join("new.html");
        let dangling_link = dangling_dir.join("link.html");
        std::os::unix::fs::symlink(&missing_target, &dangling_link).expect("dangling symlink");
        let dangling_fail = Command::new("/bin/sh")
            .args(["-c", "ulimit -f 2 && exec \"$@\"", "--"])
            .arg(bin())
            .arg("--language=plain")
            .arg(&input)
            .arg(format!("--output={}", dangling_link.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .output()
            .expect("run limited dangling code_view");
        assert_eq!(dangling_fail.status.code(), Some(1));
        assert!(!missing_target.exists());
        let dangling_entries: Vec<_> = fs::read_dir(&dangling_dir)
            .expect("read dir")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(dangling_entries, vec!["link.html"]);

        let dangling_ok = Command::new(bin())
            .arg("--language=plain")
            .arg("--fragment")
            .arg(&input)
            .arg(format!("--output={}", dangling_link.display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .status()
            .expect("run dangling code_view");
        assert!(dangling_ok.success());
        assert!(
            fs::symlink_metadata(&dangling_link)
                .expect("lstat")
                .file_type()
                .is_symlink()
        );
        assert!(
            fs::read_to_string(&missing_target)
                .expect("read created target")
                .ends_with("</div>")
        );

        // Long relative symlink chains using `<200-char>/../` components must
        // resolve natively via the OS kernel without hitting ENAMETOOLONG.
        let chain_dir = temp_dir("long_symlink_chain");
        let long_seg = "d".repeat(200);
        fs::create_dir(chain_dir.join(&long_seg)).expect("create long dir");
        let chain_target = chain_dir.join("final.html");
        fs::write(&chain_target, "old").expect("write chain target");
        let mut prev = "final.html".to_owned();
        for hop in (0..5).rev() {
            let link_name = format!("hop_{hop}.html");
            let rel = format!("{long_seg}/../{prev}");
            std::os::unix::fs::symlink(&rel, chain_dir.join(&link_name)).expect("chain symlink");
            prev = link_name;
        }
        let chain_status = Command::new(bin())
            .arg("--language=plain")
            .arg("--fragment")
            .arg(&input)
            .arg(format!("--output={}", chain_dir.join(&prev).display()))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .status()
            .expect("run chain code_view");
        assert!(chain_status.success());
        assert!(
            fs::read_to_string(&chain_target)
                .expect("read chain target")
                .ends_with("</div>")
        );

        // Pipe output through `/dev/fd/1` (and `/proc/self/fd/1` on Linux) must
        // work directly as a non-regular file even under a small file limit.
        let fd_path = if cfg!(target_os = "linux") {
            "/proc/self/fd/1"
        } else {
            "/dev/fd/1"
        };
        let pipe_out = Command::new("/bin/sh")
            .args(["-c", "ulimit -f 2 && \"$@\" | cat", "--"])
            .arg(bin())
            .arg("--language=plain")
            .arg("--fragment")
            .arg(&input)
            .arg(format!("--output={fd_path}"))
            .env_remove("BUILD_WORKING_DIRECTORY")
            .output()
            .expect("run piped code_view");
        assert!(
            pipe_out.status.success(),
            "pipe stderr: {}",
            String::from_utf8_lossy(&pipe_out.stderr)
        );
        let piped_html = String::from_utf8(pipe_out.stdout).expect("utf8 stdout");
        assert!(piped_html.ends_with("</div>"));

        // Redirected `/dev/fd/1` (macOS) and `/proc/self/fd/1` (Linux) share
        // stdout's non-zero file offset and `O_APPEND` flag; writing must
        // preserve any existing prefix rather than truncating it, and count
        // the prefix toward `RLIMIT_FSIZE`.
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            use std::io::{self, Seek as _};
            use std::os::fd::AsRawFd;
            use std::os::unix::process::CommandExt;
            use std::process::Stdio;

            let fd_1 = fd_path;
            let fd_3 = if cfg!(target_os = "linux") {
                "/proc/self/fd/3"
            } else {
                "/dev/fd/3"
            };

            let fd_dir = temp_dir("dev_fd_regular");
            let fd_file = fd_dir.join("stdout.txt");
            let status = Command::new("/bin/sh")
                .args(["-c", "(printf 'prefix'; \"$@\") > \"$OUT\"", "--"])
                .arg(bin())
                .arg("--language=plain")
                .arg("--fragment")
                .arg(&input)
                .arg(format!("--output={fd_1}"))
                .env("OUT", &fd_file)
                .env_remove("BUILD_WORKING_DIRECTORY")
                .status()
                .expect("run redirected fd_1 code_view");
            assert!(status.success());
            let combined = fs::read(&fd_file).expect("read combined");
            assert!(
                combined.starts_with(b"prefix<div "),
                "unexpected prefixed {fd_1} output: {:?}",
                String::from_utf8_lossy(&combined[..combined.len().min(32)])
            );
            assert!(!combined.contains(&0));

            // Append redirection (`>>`) and a symlink pointing to `fd_1` must
            // also preserve earlier bytes on both macOS and Linux.
            let append_file = fd_dir.join("stdout_append.txt");
            fs::write(&append_file, b"earlier:").expect("write append prefix");
            let fd_link = fd_dir.join("stdout_link");
            std::os::unix::fs::symlink(fd_1, &fd_link).expect("symlink to fd_1");
            let append_status = Command::new("/bin/sh")
                .args(["-c", "\"$@\" >> \"$OUT\"", "--"])
                .arg(bin())
                .arg("--language=plain")
                .arg("--fragment")
                .arg(&input)
                .arg(format!("--output={}", fd_link.display()))
                .env("OUT", &append_file)
                .env_remove("BUILD_WORKING_DIRECTORY")
                .status()
                .expect("run append fd_1 symlink code_view");
            assert!(append_status.success());
            let appended = fs::read(&append_file).expect("read appended");
            assert!(appended.starts_with(b"earlier:<div "));
            assert!(!appended.contains(&0));

            // Directory symlink to the process fd directory (`/dev/fd` on macOS,
            // `/proc/thread-self/fd` on Linux) must also duplicate the inherited
            // descriptor rather than reopening at offset 0.
            let fd_dir_target = if cfg!(target_os = "linux") {
                "/proc/thread-self/fd"
            } else {
                "/dev/fd"
            };
            let fds_link = fd_dir.join("fds_alias");
            std::os::unix::fs::symlink(fd_dir_target, &fds_link).expect("symlink to fd dir");
            let alias_file = fd_dir.join("stdout_alias.txt");
            let alias_status = Command::new("/bin/sh")
                .args(["-c", "(printf 'prefix'; \"$@\") > \"$OUT\"", "--"])
                .arg(bin())
                .arg("--language=plain")
                .arg("--fragment")
                .arg(&input)
                .arg(format!("--output={}", fds_link.join("1").display()))
                .env("OUT", &alias_file)
                .env_remove("BUILD_WORKING_DIRECTORY")
                .status()
                .expect("run redirected fds_alias/1 code_view");
            assert!(alias_status.success());
            let alias_combined = fs::read(&alias_file).expect("read alias combined");
            assert!(alias_combined.starts_with(b"prefix<div "));
            assert!(!alias_combined.contains(&0));

            // Nonexistent procfs task directories and invalid directory
            // suffixes on fd paths (`/.`, `/`) must fail cleanly rather than
            // silently duplicating stdout and overwriting whatever stdout points to.
            let untouched_file = fd_dir.join("stdout_untouched.txt");
            let bad_stdout_link = fd_dir.join("stdout_slash_link");
            std::os::unix::fs::symlink("/dev/stdout/", &bad_stdout_link)
                .expect("symlink to /dev/stdout/");
            for bad_fd_path in [
                "/proc/self/task/2147483647/fd/1".to_owned(),
                format!("{fd_1}/."),
                format!("{fd_1}/"),
                "/dev/stdout/.".to_owned(),
                "/dev/stdout/".to_owned(),
                bad_stdout_link.display().to_string(),
            ] {
                fs::write(&untouched_file, b"untouched").expect("write untouched file");
                let stdout_handle = fs::OpenOptions::new()
                    .write(true)
                    .open(&untouched_file)
                    .expect("open untouched file");
                let bad_res = Command::new(bin())
                    .arg("--language=plain")
                    .arg("--fragment")
                    .arg(&input)
                    .arg(format!("--output={bad_fd_path}"))
                    .stdout(Stdio::from(stdout_handle))
                    .env_remove("BUILD_WORKING_DIRECTORY")
                    .output()
                    .expect("run invalid fd path code_view");
                assert_eq!(
                    bad_res.status.code(),
                    Some(1),
                    "invalid fd path `{bad_fd_path}` must fail"
                );
                assert_eq!(
                    fs::read(&untouched_file).expect("read untouched file"),
                    b"untouched",
                    "stdout target must remain untouched for invalid fd path `{bad_fd_path}`"
                );
            }

            // With `RLIMIT_FSIZE` set to the exact HTML length, adding a
            // non-empty prefix pushes past the limit and must leave the prefix
            // untouched without shell block-size assumptions.
            let html_len = combined.len() - b"prefix".len();
            let limited_file = fd_dir.join("stdout_limited.txt");
            fs::write(&limited_file, b"prefix").expect("write limited prefix");
            let mut out_handle = fs::OpenOptions::new()
                .write(true)
                .open(&limited_file)
                .expect("open limited file");
            out_handle.seek(io::SeekFrom::End(0)).expect("seek end");
            let limit_bytes = html_len as libc::rlim_t;
            let mut limited_cmd = Command::new(bin());
            limited_cmd
                .arg("--language=plain")
                .arg("--fragment")
                .arg(&input)
                .arg(format!("--output={fd_1}"))
                .stdout(Stdio::from(out_handle))
                .env_remove("BUILD_WORKING_DIRECTORY");
            // SAFETY: `setrlimit` is async-signal-safe and updates only the
            // child process's `RLIMIT_FSIZE`.
            unsafe {
                limited_cmd.pre_exec(move || {
                    let rl = libc::rlimit {
                        rlim_cur: limit_bytes,
                        rlim_max: limit_bytes,
                    };
                    if libc::setrlimit(libc::RLIMIT_FSIZE, &rl) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let limited = limited_cmd
                .output()
                .expect("run limited redirected fd_1 code_view");
            assert_eq!(limited.status.code(), Some(1));
            assert_eq!(fs::read(&limited_file).expect("read limited"), b"prefix");

            // Writing via a shell-held fd 3 must serialize concurrent children
            // behind a POSIX record lock and release the lock on exit so a
            // subsequent render to the same pathname does not hang.
            let fd3_file = fd_dir.join("fd3.html");
            let lock_file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&fd3_file)
                .expect("create fd3 file");
            #[allow(clippy::unnecessary_cast)]
            let wrlck = libc::flock {
                l_start: 0,
                l_len: 0,
                l_pid: 0,
                l_type: libc::F_WRLCK as libc::c_short,
                l_whence: libc::SEEK_SET as libc::c_short,
            };
            // SAFETY: `lock_file` owns a valid open fd and `&wrlck` is valid.
            assert_eq!(
                unsafe { libc::fcntl(lock_file.as_raw_fd(), libc::F_SETLK, &wrlck) },
                0,
                "acquire parent record lock"
            );

            let mut concurrent = Command::new("/bin/sh")
                .args([
                    "-c",
                    "exec 3<>\"$OUT\"; \"$@\" --id=a --output=\"$FD3\" & p1=$!; \
                     \"$@\" --id=b --output=\"$FD3\" & p2=$!; \
                     wait \"$p1\" && wait \"$p2\" && \"$@\" --id=c --output=\"$OUT\"",
                    "--",
                ])
                .arg(bin())
                .arg("--language=plain")
                .arg("--fragment")
                .arg(&input)
                .env("OUT", &fd3_file)
                .env("FD3", fd_3)
                .env_remove("BUILD_WORKING_DIRECTORY")
                .spawn()
                .expect("spawn locked fd3 code_view");

            // While the parent holds the POSIX record lock, the children must
            // wait rather than overwriting the locked file.
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert!(
                concurrent.try_wait().expect("try_wait").is_none(),
                "code_view must block while a POSIX write lock is held"
            );
            assert_eq!(
                lock_file.metadata().expect("stat locked file").len(),
                0,
                "locked file must not be written before lock release"
            );

            // Release the lock and verify both shared-fd children and the
            // follow-up pathname render finish cleanly without hanging.
            drop(lock_file);
            assert!(concurrent.wait().expect("wait concurrent").success());
            let final_fd3 = fs::read_to_string(&fd3_file).expect("read fd3 output");
            assert!(final_fd3.contains(r#"id="c""#));
            assert!(final_fd3.ends_with("</div>"));

            // Also verify two concurrent children sharing fd 3 produce two
            // intact fragments with zero NUL bytes.
            let shared_file = fd_dir.join("fd3_shared.html");
            let shared_lock = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&shared_file)
                .expect("create shared fd3 file");
            // SAFETY: `shared_lock` owns a valid open fd and `&wrlck` is valid.
            assert_eq!(
                unsafe { libc::fcntl(shared_lock.as_raw_fd(), libc::F_SETLK, &wrlck) },
                0
            );
            let mut shared_children = Command::new("/bin/sh")
                .args([
                    "-c",
                    "exec 3<>\"$OUT\"; \"$@\" --id=a --output=\"$FD3\" & p1=$!; \
                     \"$@\" --id=b --output=\"$FD3\" & p2=$!; wait \"$p1\" && wait \"$p2\"",
                    "--",
                ])
                .arg(bin())
                .arg("--language=plain")
                .arg("--fragment")
                .arg(&input)
                .env("OUT", &shared_file)
                .env("FD3", fd_3)
                .env_remove("BUILD_WORKING_DIRECTORY")
                .spawn()
                .expect("spawn shared fd3 children");
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert!(shared_children.try_wait().expect("try_wait").is_none());
            drop(shared_lock);
            assert!(shared_children.wait().expect("wait shared").success());
            let shared_bytes = fs::read(&shared_file).expect("read shared output");
            assert!(
                !shared_bytes.contains(&0),
                "unexpected NUL bytes in shared fd3 output"
            );
            let shared_html = String::from_utf8(shared_bytes).expect("utf8 shared");
            assert!(shared_html.contains(r#"id="a""#));
            assert!(shared_html.contains(r#"id="b""#));
            assert_eq!(
                shared_html
                    .matches(r#"class="ledare-view code-view""#)
                    .count(),
                2
            );
        }

        // Replacing an existing file preserves its inode (and therefore ACLs)
        // without inheriting newly added parent-directory ACLs.
        #[cfg(target_os = "macos")]
        {
            let acl_dir = temp_dir("macos_acl");
            let priv_file = acl_dir.join("private.html");
            fs::write(&priv_file, "old secret").expect("write priv");
            fs::set_permissions(&priv_file, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
            let orig_ino = fs::metadata(&priv_file).expect("stat").ino();

            let deny_file = acl_dir.join("deny.html");
            fs::write(&deny_file, "old denied").expect("write deny");
            let chmod_parent = Command::new("/bin/chmod")
                .args(["+a", "everyone allow read,file_inherit"])
                .arg(&acl_dir)
                .status()
                .expect("chmod +a parent");
            let chmod_deny = Command::new("/bin/chmod")
                .args(["+a", "everyone deny read"])
                .arg(&deny_file)
                .status()
                .expect("chmod +a deny");
            if chmod_parent.success() && chmod_deny.success() {
                let st1 = Command::new(bin())
                    .arg("--language=plain")
                    .arg("--fragment")
                    .arg(&input)
                    .arg(format!("--output={}", priv_file.display()))
                    .env_remove("BUILD_WORKING_DIRECTORY")
                    .status()
                    .expect("run priv acl code_view");
                assert!(st1.success());
                assert_eq!(fs::metadata(&priv_file).expect("stat").ino(), orig_ino);
                let ls_priv = Command::new("/bin/ls")
                    .args(["-le"])
                    .arg(&priv_file)
                    .output()
                    .expect("ls -le priv");
                assert!(
                    !String::from_utf8_lossy(&ls_priv.stdout).contains("everyone"),
                    "private output inherited parent ACL:\n{}",
                    String::from_utf8_lossy(&ls_priv.stdout)
                );

                let st2 = Command::new(bin())
                    .arg("--language=plain")
                    .arg("--fragment")
                    .arg(&input)
                    .arg(format!("--output={}", deny_file.display()))
                    .env_remove("BUILD_WORKING_DIRECTORY")
                    .status()
                    .expect("run deny acl code_view");
                assert!(st2.success());
                let ls_deny = Command::new("/bin/ls")
                    .args(["-le"])
                    .arg(&deny_file)
                    .output()
                    .expect("ls -le deny");
                assert!(
                    String::from_utf8_lossy(&ls_deny.stdout).contains("everyone deny read"),
                    "deny ACL was dropped:\n{}",
                    String::from_utf8_lossy(&ls_deny.stdout)
                );
            }
        }
    }
}

#[test]
fn falls_back_to_plain_without_formats_flag() {
    let dir = temp_dir("no_formats");
    fs::write(dir.join("block.stk"), "x = 1\n").expect("write input");
    let output = dir.join("out.html");
    let status = Command::new(bin())
        .arg(dir.join("block.stk"))
        .arg(format!("--output={}", output.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .status()
        .expect("run code_view");
    assert!(status.success());

    let html = fs::read_to_string(&output).expect("read output");
    assert!(html.contains(r#"data-language="plain""#));
    assert!(html.contains(r#"<span class="badge">Plain</span>"#));
}

#[cfg(unix)]
#[test]
fn handles_non_utf8_filenames_without_panicking() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let dir = temp_dir("non_utf8");
    let bad_arg = OsStr::from_bytes(b"missing_\xff.py");
    let output = dir.join("out.html");
    let res = Command::new(bin())
        .arg(dir.join(bad_arg))
        .arg(format!("--output={}", output.display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .output()
        .expect("run code_view");
    // Should exit cleanly with normal CLI failure (1), never Rust panic (101).
    assert_eq!(res.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&res.stderr).contains("panicked"));
}

#[test]
fn exits_nonzero_on_invalid_arguments_or_missing_file() {
    let dir = temp_dir("errors");
    let bad_flag = Command::new(bin())
        .arg("--bogus")
        .env_remove("BUILD_WORKING_DIRECTORY")
        .output()
        .expect("run code_view");
    assert!(!bad_flag.status.success());
    assert!(
        String::from_utf8_lossy(&bad_flag.stderr).contains("usage: code_view"),
        "{}",
        String::from_utf8_lossy(&bad_flag.stderr)
    );

    let missing = Command::new(bin())
        .arg(dir.join("missing.stk"))
        .arg(format!("--output={}", dir.join("out.html").display()))
        .env_remove("BUILD_WORKING_DIRECTORY")
        .output()
        .expect("run code_view");
    assert!(!missing.status.success());
}
