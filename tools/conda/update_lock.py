"""Solves a conda environment spec and writes a lockfile for conda_env.

The spec is a JSON file with "channels", "specs" and "platforms". The lockfile
lists, per platform, every package with its URL and sha256.
"""

import json
import os
import subprocess
import sys
import tempfile


def solve(micromamba, spec, platform, root):
    command = [
        micromamba,
        "create",
        "--dry-run",
        "--json",
        "--yes",
        "--no-rc",
        "--no-env",
        "--override-channels",
        "--platform",
        platform,
        "--prefix",
        os.path.join(root, "solve-" + platform),
    ]
    for channel in spec["channels"]:
        command += ["-c", channel]
    command += spec["specs"]
    env = dict(os.environ, MAMBA_ROOT_PREFIX=os.path.join(root, "mamba_root"))
    result = subprocess.run(command, env=env, capture_output=True, text=True)
    if result.returncode != 0:
        sys.exit(
            "Solving for %s failed:\n%s\n%s" % (platform, result.stdout, result.stderr)
        )
    packages = json.loads(result.stdout)["actions"]["LINK"]
    return [
        {
            "name": p["name"],
            "version": p["version"],
            "build": p["build_string"],
            "channel": p["channel"],
            "fn": p["fn"],
            "url": p["url"],
            "sha256": p["sha256"],
        }
        for p in sorted(packages, key=lambda p: p["name"])
    ]


def main():
    micromamba, spec_path, lock_path = sys.argv[1:]
    with open(spec_path) as f:
        spec = json.load(f)
    with tempfile.TemporaryDirectory() as root:
        lock = {
            "spec": spec,
            "platforms": {
                platform: {"packages": solve(micromamba, spec, platform, root)}
                for platform in spec["platforms"]
            },
        }
    with open(lock_path, "w") as f:
        json.dump(lock, f, indent=2)
        f.write("\n")
    for platform, entry in lock["platforms"].items():
        print("%s: %d packages" % (platform, len(entry["packages"])))


if __name__ == "__main__":
    main()
