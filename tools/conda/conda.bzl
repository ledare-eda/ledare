"""Hermetic conda environments for Bazel, without a container runtime.

Bazel downloads every package listed in a lockfile (pinned by sha256, so they
land in Bazel's repository cache), and a pinned static micromamba binary
installs them offline into a directory inside the external repository. All
network access and pinning is owned by Bazel; micromamba only does the
conda-specific installation work (extraction, prefix rewriting, post-link
scripts).

Conda writes the absolute path of the install location into scripts and
binaries. This rule replaces that path afterwards (see `_relocate`), so that the
environment's files are the same on every machine and can be an ordinary Bazel
input: the tool wrappers find the environment in their runfiles, which makes
remote execution and cross-machine caching work.
"""

# Pinned micromamba binaries, keyed by conda platform.
_MICROMAMBA_VERSION = "2.9.0-0"
_MICROMAMBA = {
    "linux-64": "366cd9cd8be14df1ab8ed50352a82111082a36686b2d389fdb79a92c3fafb3e3",
}

# Replaces the install prefix where no runtime substitute exists, so that a use
# of it fails instead of reaching an install on the machine that ran the rule.
# It must be shorter than any real prefix, to fit in place in binaries.
_PLACEHOLDER = "/nonexistent-conda-prefix"

# Removed from the environment after installing: build-time files, docs, and
# terminfo, which libtinfo only finds through its compiled-in (now placeholder)
# path. Static libraries and directories named `doc` are removed as well.
_TRIMMED = [
    "conda-meta",
    "etc/conda/test-files",
    "include",
    "lib/cmake",
    "lib/pkgconfig",
    "lib/terminfo",
    "share/doc",
    "share/gir-1.0",
    "share/gtk-doc",
    "share/info",
    "share/man",
    "share/terminfo",
]

# Starlark has no while loop; this bounds the loops that stand in for one.
_MAX_ITERATIONS = 1000000

def _conda_platform(rctx):
    os = rctx.os.name.lower()
    arch = rctx.os.arch
    if os.startswith("linux") and arch in ("amd64", "x86_64"):
        return "linux-64"
    if os.startswith("mac") and arch in ("aarch64", "arm64"):
        return "osx-arm64"
    fail("Unsupported host platform: %s/%s" % (os, arch))

def _download_micromamba(rctx, platform):
    if platform not in _MICROMAMBA:
        fail("No pinned micromamba for platform %s" % platform)
    rctx.download(
        url = "https://github.com/mamba-org/micromamba-releases/releases/download/%s/micromamba-%s" % (_MICROMAMBA_VERSION, platform),
        output = "_micromamba/micromamba",
        sha256 = _MICROMAMBA[platform],
        executable = True,
    )
    return rctx.path("_micromamba/micromamba")

def _walk(root):
    """Lists the regular files and the symlinks below `root`.

    Symlinks, including those to directories, are listed but not followed.
    """
    files = []
    symlinks = []
    directories = [root]
    for _ in range(_MAX_ITERATIONS):
        if not directories:
            break
        directory = directories.pop()
        real = str(directory.realpath)
        for entry in directory.readdir():
            if not entry.exists:
                fail("%s is a dangling symlink" % entry)
            if str(entry.realpath) != real + "/" + entry.basename:
                symlinks.append(entry)
            elif entry.is_dir:
                directories.append(entry)
            else:
                files.append(entry)
    if directories:
        fail("%s has more than %d directories" % (root, _MAX_ITERATIONS))
    return files, symlinks

def _relocate_binary(content, prefix):
    """Replaces `prefix` in the NUL-terminated strings of a binary file.

    Each string keeps its length: it is padded with NULs, as conda does when it
    writes the prefix in place of a longer build-time placeholder. The result
    does not depend on `prefix`, since the padding then reaches up to the same
    offset as before.
    """
    parts = []
    start = 0
    for _ in range(content.count(prefix)):
        begin = content.find(prefix, start)
        if begin < 0:
            break
        end = content.find("\0", begin)
        if end < 0:
            return None
        string = content[begin:end]
        relocated = string.replace(prefix, _PLACEHOLDER)
        parts.append(content[start:begin])
        parts.append(relocated + "\0" * (len(string) - len(relocated)))
        start = end
    parts.append(content[start:])
    return "".join(parts)

def _relocate_text(path, content, prefix, variable):
    """Replaces `prefix` in a text file, with `variable` where the language allows."""
    if path.endswith(".tcl"):
        return content.replace(prefix, "$::env(%s)" % variable)
    if path.endswith(".py"):
        if "import os" not in content:
            return None
        for quote in ("'", '"'):
            content = content.replace(quote + prefix, 'os.environ["%s"] + %s' % (variable, quote))
        return None if prefix in content else content
    first_line = content.partition("\n")[0]
    if first_line.startswith("#!") and [
        word
        for word in first_line[2:].split(" ")
        if word.rpartition("/")[2] in ("bash", "sh")
    ]:
        return content.replace(prefix, "${%s:?}" % variable)
    return content.replace(prefix, _PLACEHOLDER)

def _relocate(rctx, root, variable):
    """Makes the environment at `root` independent of where it is.

    Files that contain the install prefix get, in its place:

    * shell scripts: `${<variable>:?}`,
    * Tcl: `$::env(<variable>)`,
    * Python: `os.environ["<variable>"]`,
    * binaries and other text files: `_PLACEHOLDER`.

    The tool wrappers set `<variable>`. Binaries can only get the placeholder,
    since a string compiled into one can't refer to anything at runtime;
    programs whose compiled-in paths matter take them from environment
    variables instead, set through the `environment` attribute.
    """

    # Longest first, since one can end with the other (e.g. with /home a
    # symlink to /data/home).
    prefixes = [str(root)]
    if str(root.realpath) != prefixes[0]:
        prefixes = sorted(prefixes + [str(root.realpath)], key = len, reverse = True)
    for prefix in prefixes:
        if len(prefix) < len(_PLACEHOLDER):
            fail("The install prefix %s is shorter than %s, which replaces it" % (prefix, _PLACEHOLDER))

    real_root = str(root.realpath) + "/"
    files, symlinks = _walk(root)
    for symlink in symlinks:
        if not str(symlink.realpath).startswith(real_root):
            fail("%s points outside the environment, to %s" % (symlink, symlink.realpath))

    for file in files:
        path = str(file)[len(str(root)) + 1:]
        content = rctx.read(file)
        if not [prefix for prefix in prefixes if prefix in content]:
            continue
        binary = "\0" in content
        for prefix in prefixes:
            if prefix not in content:
                continue
            if binary:
                content = _relocate_binary(content, prefix)
            else:
                content = _relocate_text(path, content, prefix, variable)
            if content == None:
                fail("Can't replace the install prefix in %s" % path)
        rctx.file(
            file,
            content,
            executable = content.startswith("#!") or content.startswith("\177ELF"),
        )

def _shell_word(word):
    """Double-quotes a word for the wrapper, keeping its `$` expansions."""
    for c in ('"', "\\", "`"):
        if c in word:
            fail("%r can't contain %r" % (word, c))
    return '"%s"' % word

_WRAPPER = """#!/bin/sh
# Generated by conda_env: runs {tool} from the conda environment of @{repo},
# which is in this script's runfiles.
set -eu
env="{env}"
if [ -d "$0.runfiles/$env" ]; then
    {variable}="$0.runfiles/$env"
elif [ -n "${{RUNFILES_DIR:-}}" ] && [ -d "$RUNFILES_DIR/$env" ]; then
    {variable}="$RUNFILES_DIR/$env"
else
    echo "$0: cannot find $env next to it or in RUNFILES_DIR" >&2
    exit 1
fi
{variable}="$(cd "${variable}" && pwd)"
export {variable}
PATH="${variable}/bin:$PATH"
export PATH
{exports}exec {command} "$@"
"""

def _conda_env_impl(rctx):
    platform = _conda_platform(rctx)
    lockfile = rctx.read(rctx.attr.lockfile)
    lock = json.decode(lockfile)
    if platform not in lock["platforms"]:
        fail("Lockfile %s has no packages for platform %s" % (rctx.attr.lockfile, platform))
    packages = lock["platforms"][platform]["packages"]

    micromamba = _download_micromamba(rctx, platform)

    # Fetch all packages through Bazel so that they are pinned and cached.
    explicit = ["@EXPLICIT"]
    for pkg in packages:
        output = "_pkgs/" + pkg["fn"]
        rctx.download(url = pkg["url"], output = output, sha256 = pkg["sha256"])
        explicit.append("file://%s" % rctx.path(output))
    rctx.file("_explicit.txt", "\n".join(explicit) + "\n")

    prefix = rctx.path("env")
    rctx.report_progress("Installing %d conda packages" % len(packages))
    result = rctx.execute(
        [
            micromamba,
            "create",
            "--yes",
            "--quiet",
            "--offline",
            "--no-rc",
            "--no-env",
            "--prefix",
            str(prefix),
            "--file",
            str(rctx.path("_explicit.txt")),
        ],
        environment = {
            "HOME": str(rctx.path("_home")),
            "MAMBA_ROOT_PREFIX": str(rctx.path("_mamba_root")),
        },
        timeout = 1800,
    )
    if result.return_code != 0:
        fail("micromamba failed:\n%s\n%s" % (result.stdout, result.stderr))

    # The package cache is only needed during installation. Files in the
    # environment are hardlinks or copies, so this is safe.
    rctx.delete("_pkgs")
    rctx.delete("_mamba_root")
    rctx.delete("_home")
    rctx.delete("_explicit.txt")

    for path in _TRIMMED:
        rctx.delete(prefix.get_child(path))
    files, symlinks = _walk(prefix)
    for file in files + symlinks:
        if file.basename.endswith(".a"):
            rctx.delete(file)
    for directory in {file.dirname: None for file in files}.keys():
        if directory.basename == "doc":
            rctx.delete(directory)

    rctx.report_progress("Relocating the conda environment")
    _relocate(rctx, prefix, rctx.attr.prefix_variable)

    exports = "".join([
        "%s=%s\nexport %s\n" % (name, _shell_word(value), name)
        for name, value in sorted(rctx.attr.environment.items())
    ])
    build = [
        'load("@rules_shell//shell:sh_binary.bzl", "sh_binary")',
        "",
        "filegroup(",
        '    name = "env",',
        '    srcs = glob(["env/**"]),',
        ")",
        "",
    ]
    for tool, command in sorted(rctx.attr.tools.items()):
        rctx.file("bin/" + tool, _WRAPPER.format(
            command = " ".join([_shell_word(word) for word in command]),
            env = rctx.name + "/env",
            exports = exports,
            repo = rctx.original_name,
            tool = tool,
            variable = rctx.attr.prefix_variable,
        ), executable = True)
        build.append("""sh_binary(
    name = "{tool}",
    srcs = ["bin/{tool}"],
    data = [":env"],
    visibility = ["//visibility:public"],
)
""".format(tool = tool))
    rctx.file("BUILD.bazel", "\n".join(build))

conda_env = repository_rule(
    implementation = _conda_env_impl,
    attrs = {
        "environment": attr.string_dict(
            doc = "Environment variables the tool wrappers set. Values can refer to `$<prefix_variable>`.",
        ),
        "lockfile": attr.label(mandatory = True, allow_single_file = True),
        "prefix_variable": attr.string(
            doc = "The environment variable through which the tools find the environment's root.",
            mandatory = True,
        ),
        "tools": attr.string_list_dict(
            doc = "Executable targets to generate: each one's command line, as words that can refer to `$<prefix_variable>`.",
        ),
    },
    doc = "Installs a locked conda environment and exposes selected tools as sh_binary targets.",
)

def _micromamba_repo_impl(rctx):
    _download_micromamba(rctx, _conda_platform(rctx))
    rctx.file("BUILD.bazel", 'exports_files(["_micromamba/micromamba"])\n')

micromamba_repo = repository_rule(
    implementation = _micromamba_repo_impl,
    doc = "The pinned micromamba binary for the host, used by the lockfile update tool.",
)

_env_tag = tag_class(
    doc = "A conda environment. Its tools find its root through `$<NAME>_PREFIX`, e.g. `$EDA_PREFIX` for `eda`.",
    attrs = {
        "environment": attr.string_dict(
            doc = "Environment variables the tools are run with. Values can refer to `$<NAME>_PREFIX`.",
        ),
        "lockfile": attr.label(mandatory = True),
        "name": attr.string(mandatory = True),
        "tools": attr.string_list_dict(
            doc = "Executable targets: each one's command line, as words that can refer to `$<NAME>_PREFIX`.",
        ),
    },
)

def _conda_impl(mctx):
    micromamba_repo(name = "micromamba")
    for mod in mctx.modules:
        for env in mod.tags.env:
            conda_env(
                name = env.name,
                environment = env.environment,
                lockfile = env.lockfile,
                prefix_variable = env.name.upper().replace("-", "_") + "_PREFIX",
                tools = env.tools,
            )
    return mctx.extension_metadata(reproducible = True)

conda = module_extension(
    implementation = _conda_impl,
    tag_classes = {"env": _env_tag},
)
