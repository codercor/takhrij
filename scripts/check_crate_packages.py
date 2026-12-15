#!/usr/bin/env python3
"""Verify standalone crates.io packaging for takhrij-core and takhrij-cli.

Unlike `--no-verify` + `--list` alone, this script:
  1. Clears stale `target/package/tmp-registry` artifacts that can cause Cargo's
     local workspace packaging registry to report `no hash listed` on reuse.
  2. Packages BOTH `takhrij-core` and `takhrij-cli` via `cargo package --workspace`
     with full verification (ZERO `--no-verify`!).
  3. Audits `takhrij-cli` file list for zero dev-fixture / benchmark leakage.
  4. Extracts BOTH `.crate` tarballs into an isolated temporary directory outside
     the workspace, verifies matching compatible crate versions in the packaged
     manifests, and runs `cargo test --offline` on the unpacked `takhrij-cli`
     crate patched ONLY against the unpacked `takhrij-core` crate.

Supports `--clean-cargo-home` to verify packaging against an isolated temporary
`CARGO_HOME` seeded only with offline crates.io registry cache/index/src
(excluding any stale local `takhrij-*` entries).
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FORBIDDEN_CLI_FILES = (
    "dev-questions-bundle",
    "acceptance_fixture",
    "perf_bench",
    "v2_dev_fixture_tests",
)


def run(cmd: list[str], *, cwd: Path = ROOT, env: dict[str, str] | None = None) -> str:
    proc = subprocess.run(cmd, cwd=cwd, env=env, text=True, capture_output=True)
    if proc.returncode != 0:
        sys.stderr.write(f"FAIL ({proc.returncode}): {' '.join(cmd)}\n")
        if proc.stdout:
            sys.stderr.write(proc.stdout + "\n")
        if proc.stderr:
            sys.stderr.write(proc.stderr + "\n")
        raise SystemExit(proc.returncode)
    return proc.stdout


def _build_clean_cargo_home(dest: Path) -> Path:
    src_home = Path(os.environ.get("CARGO_HOME", str(Path.home() / ".cargo")))
    reg_src = src_home / "registry"
    reg_dst = dest / "registry"
    reg_dst.mkdir(parents=True, exist_ok=True)
    for sub in ("index", "cache", "src"):
        s = reg_src / sub
        if not s.exists():
            continue
        d = reg_dst / sub
        d.mkdir(parents=True, exist_ok=True)
        for child in s.iterdir():
            # Mirror registry buckets while omitting any stale takhrij-* entries
            if child.is_dir():
                c_dst = d / child.name
                c_dst.mkdir(parents=True, exist_ok=True)
                for item in child.iterdir():
                    if item.name.startswith("takhrij-"):
                        continue
                    target = c_dst / item.name
                    if not target.exists():
                        os.symlink(item, target)
            else:
                target = d / child.name
                if not target.exists():
                    os.symlink(child, target)
    return dest


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Verify standalone takhrij-core & takhrij-cli crate packaging.")
    parser.add_argument(
        "--clean-cargo-home",
        action="store_true",
        help="Run packaging & unpacked tests using an isolated temporary CARGO_HOME seeded from offline registry caches.",
    )
    args = parser.parse_args(argv)

    ws_toml = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    version = ws_toml["workspace"]["package"]["version"]
    cli_toml = tomllib.loads((ROOT / "crates/takhrij-cli/Cargo.toml").read_text(encoding="utf-8"))
    dep_ver = cli_toml["dependencies"]["takhrij-core"]["version"]
    if dep_ver != version:
        sys.stderr.write(
            f"FAIL: takhrij-cli depends on takhrij-core {dep_ver!r}, expected workspace version {version!r}\n"
        )
        return 1

    # Remove stale Cargo local temp registry & unpacked package directories before packaging.
    pkg_dir = ROOT / "target" / "package"
    for stale in (
        pkg_dir / "tmp-registry",
        pkg_dir / f"takhrij-core-{version}",
        pkg_dir / f"takhrij-cli-{version}",
    ):
        if stale.exists():
            shutil.rmtree(stale)

    with tempfile.TemporaryDirectory(prefix="takhrij-pkg-verify-") as tmp_str:
        tmp = Path(tmp_str)
        env = dict(os.environ)
        cache_mode = "existing-cargo-home"
        if args.clean_cargo_home:
            clean_home = _build_clean_cargo_home(tmp / "cargo-home")
            env["CARGO_HOME"] = str(clean_home)
            cache_mode = "clean-cargo-home"

        # 1. Full verified workspace packaging using Cargo's local temporary registry (ZERO --no-verify!)
        run(
            [
                "cargo",
                "package",
                "--offline",
                "--locked",
                "--allow-dirty",
                "--workspace",
                "--exclude",
                "takhrij-wasm",
            ],
            env=env,
        )
        # 2. Audit takhrij-cli package file list for zero dev-fixture leakage
        listed = run(
            ["cargo", "package", "--offline", "--locked", "--allow-dirty", "--list", "-p", "takhrij-cli"],
            env=env,
        )
        for forbidden in FORBIDDEN_CLI_FILES:
            if forbidden in listed:
                sys.stderr.write(f"FAIL: dev artifact leaked into takhrij-cli package: {forbidden}\n")
                return 1

        core_crate = pkg_dir / f"takhrij-core-{version}.crate"
        cli_crate = pkg_dir / f"takhrij-cli-{version}.crate"
        if not core_crate.is_file() or not cli_crate.is_file():
            sys.stderr.write(f"FAIL: missing packaged archives {core_crate} / {cli_crate}\n")
            return 1

        # 3. Extract both archives outside the workspace and compile+test the exact packaged CLI against packaged core
        extract_dir = tmp / "unpacked"
        extract_dir.mkdir(parents=True, exist_ok=True)
        with tarfile.open(core_crate, "r:gz") as tf:
            tf.extractall(extract_dir, filter="data")
        with tarfile.open(cli_crate, "r:gz") as tf:
            tf.extractall(extract_dir, filter="data")

        core_dir = extract_dir / f"takhrij-core-{version}"
        cli_dir = extract_dir / f"takhrij-cli-{version}"

        packed_core_meta = tomllib.loads((core_dir / "Cargo.toml").read_text(encoding="utf-8"))
        packed_cli_meta = tomllib.loads((cli_dir / "Cargo.toml").read_text(encoding="utf-8"))
        packed_core_ver = packed_core_meta["package"]["version"]
        packed_cli_dep = packed_cli_meta["dependencies"]["takhrij-core"]["version"]
        if packed_core_ver != version or packed_cli_dep != version:
            sys.stderr.write(
                f"FAIL: packaged manifest version mismatch core={packed_core_ver!r} cli_dep={packed_cli_dep!r}\n"
            )
            return 1

        test_out = run(
            [
                "cargo",
                "test",
                "--offline",
                "--manifest-path",
                str(cli_dir / "Cargo.toml"),
                "--target-dir",
                str(tmp / "target"),
                "--config",
                f'patch.crates-io.takhrij-core.path="{core_dir}"',
            ],
            cwd=tmp,
            env=env,
        )
        print(
            f"CRATE_PACKAGES_OK: mode={cache_mode} version={version} core={core_crate.name} "
            f"cli={cli_crate.name} unpacked_cli_files={len(listed.splitlines())}"
        )
        for line in test_out.splitlines():
            if "test result:" in line:
                print(" ", line.strip())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
