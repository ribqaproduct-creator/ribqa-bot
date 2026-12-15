#!/usr/bin/env node
/**
 * `tauri build` for a release, with the builder's home folder kept out of
 * the binary. Windows and macOS:
 *
 *   npm run tauri:release -- --bundles nsis [--config ...]
 *   npm run tauri:release -- --bundles app ...        (build-macos.sh)
 *
 * Without it, a release exe carries about 1,400 absolute source paths of
 * the builder's machine (panic locations): every crate under
 * ~/.cargo/registry, the Rust library under ~/.rustup, the path crates
 * under the project folder, and the C asserts of rquickjs-sys under the
 * target folder. Each one names the builder's user folder.
 *
 * What it adds to the environment of that one command:
 *  - rustc `--remap-path-prefix` for the home folder ("~"), then the more
 *    specific CARGO_HOME ("/cargo"), the Rust sysroot ("/rustc") and the
 *    project root ("/build"). rustc applies the last flag that matches, so
 *    the specific ones win and the home folder catches the rest. They go in
 *    CARGO_ENCODED_RUSTFLAGS, so a path with spaces stays one argument; an
 *    existing RUSTFLAGS or CARGO_ENCODED_RUSTFLAGS is kept in front.
 *  - for C code built by the cc crate: MSVC `/d1trimfile:<home>\` on
 *    Windows, `-ffile-prefix-map=<home>=~` with clang on macOS, appended to
 *    CFLAGS and CXXFLAGS and set in CFLAGS_<target> / CXXFLAGS_<target> for
 *    each target triple: rquickjs-sys overwrites CFLAGS in its build script,
 *    and cc (1.2) adds the per-target variable on top of it. cc splits those
 *    on spaces, so a home folder with a space gets no C flag and the build
 *    says so (the check below then fails if a C path is left).
 *
 * Cargo's own `trim-paths` profile option would do this, but it still needs
 * nightly on cargo 1.97. Check the result with
 * `node scripts/check-no-home-paths.cjs <binary>`.
 */
const { spawnSync } = require("child_process");
const os = require("os");
const path = require("path");

const ROOT = path.resolve(__dirname, "..");

/** Pure: the extra environment for a release build. */
function releaseEnv({ env, home, cargoHome, sysroot, root, platform, targets = [] }) {
  const remaps = [
    [home, "~"],
    [cargoHome, "/cargo"],
    [sysroot, "/rustc"],
    [root, "/build"],
  ].filter(([from]) => from);
  const flags = remaps.map(([from, to]) => `--remap-path-prefix=${from}=${to}`);
  const before = env.CARGO_ENCODED_RUSTFLAGS
    ? env.CARGO_ENCODED_RUSTFLAGS.split("\x1f")
    : (env.RUSTFLAGS || "").split(/\s+/).filter(Boolean);
  const out = { CARGO_ENCODED_RUSTFLAGS: [...before, ...flags].join("\x1f") };

  let cflag = null;
  if (!/\s/.test(home)) {
    cflag = platform === "win32" ? `/d1trimfile:${home.replace(/[\\/]+$/, "")}\\` : `-ffile-prefix-map=${home}=~`;
    for (const name of ["CFLAGS", "CXXFLAGS"]) {
      out[name] = [env[name], cflag].filter(Boolean).join(" ");
      for (const t of targets) {
        const key = `${name}_${t.replace(/-/g, "_")}`;
        out[key] = [env[key], cflag].filter(Boolean).join(" ");
      }
    }
  }
  return { env: out, cflag };
}

function rustSysroot() {
  const r = spawnSync("rustc", ["--print", "sysroot"], { encoding: "utf8", shell: false });
  return r.status === 0 ? r.stdout.trim() : null;
}

function hostTriple() {
  const r = spawnSync("rustc", ["-vV"], { encoding: "utf8", shell: false });
  const m = r.status === 0 ? /^host: (\S+)$/m.exec(r.stdout) : null;
  return m ? m[1] : null;
}

/** Target triples a release on this machine builds for. */
function releaseTargets(platform, host) {
  const out = new Set(host ? [host] : []);
  if (platform === "darwin") {
    out.add("aarch64-apple-darwin");
    out.add("x86_64-apple-darwin");
  }
  return [...out];
}

function main() {
  const home = os.homedir();
  const cargoHome = process.env.CARGO_HOME || path.join(home, ".cargo");
  const { env, cflag } = releaseEnv({
    env: process.env,
    home,
    cargoHome,
    sysroot: rustSysroot(),
    root: ROOT,
    platform: process.platform,
    targets: releaseTargets(process.platform, hostTriple()),
  });
  if (!cflag) {
    console.warn("tauri-release: the home folder has a space; C sources get no path flag.");
  }
  const childEnv = { ...process.env, ...env };
  delete childEnv.RUSTFLAGS; // folded into CARGO_ENCODED_RUSTFLAGS
  const cli = require.resolve("@tauri-apps/cli/tauri.js", { paths: [ROOT] });
  const r = spawnSync(process.execPath, [cli, "build", ...process.argv.slice(2)], {
    cwd: ROOT,
    env: childEnv,
    stdio: "inherit",
  });
  process.exit(r.status === null ? 1 : r.status);
}

if (require.main === module) main();

module.exports = { releaseEnv, releaseTargets };
