import { createRequire } from "node:module";
import { describe, expect, it } from "vitest";

/**
 * A release binary must not name the builder's home folder
 * (scripts/tauri-release.cjs keeps it out, scripts/check-no-home-paths.cjs
 * checks the result). v0.4: the 0.3.26 exe carried 1,440 such paths.
 */
const require = createRequire(import.meta.url);
const { releaseEnv, releaseTargets } = require("../../scripts/tauri-release.cjs") as {
  releaseEnv: (a: {
    env: Record<string, string | undefined>;
    home: string;
    cargoHome: string;
    sysroot: string | null;
    root: string;
    platform: string;
    targets?: string[];
  }) => { env: Record<string, string>; cflag: string | null };
  releaseTargets: (platform: string, host: string | null) => string[];
};
const { scan } = require("../../scripts/check-no-home-paths.cjs") as {
  scan: (buf: Buffer, home: string) => { count: number; samples: string[] };
};

const HOME = "C:\\Users\\builder";

describe("release build environment", () => {
  const base = { home: HOME, cargoHome: `${HOME}\\.cargo`, sysroot: `${HOME}\\.rustup\\toolchains\\stable`, root: "D:\\src\\app" };

  it("remaps the home folder last-wins after the specific folders, one argument each", () => {
    const { env } = releaseEnv({ ...base, env: { RUSTFLAGS: "-C target-cpu=native" }, platform: "win32" });
    expect(env.CARGO_ENCODED_RUSTFLAGS.split("\x1f")).toEqual([
      "-C",
      "target-cpu=native",
      `--remap-path-prefix=${HOME}=~`,
      `--remap-path-prefix=${HOME}\\.cargo=/cargo`,
      `--remap-path-prefix=${HOME}\\.rustup\\toolchains\\stable=/rustc`,
      "--remap-path-prefix=D:\\src\\app=/build",
    ]);
  });

  it("trims C paths through CFLAGS and the per-target variable rquickjs-sys cannot overwrite", () => {
    const { env } = releaseEnv({ ...base, env: { CFLAGS: "/O2" }, platform: "win32", targets: ["x86_64-pc-windows-msvc"] });
    expect(env.CFLAGS).toBe(`/O2 /d1trimfile:${HOME}\\`);
    expect(env.CFLAGS_x86_64_pc_windows_msvc).toBe(`/d1trimfile:${HOME}\\`);
    expect(env.CXXFLAGS_x86_64_pc_windows_msvc).toBe(`/d1trimfile:${HOME}\\`);
  });

  it("uses clang's prefix map on macOS, for both Mac targets", () => {
    const targets = releaseTargets("darwin", "aarch64-apple-darwin");
    expect(targets).toEqual(["aarch64-apple-darwin", "x86_64-apple-darwin"]);
    const { env } = releaseEnv({ ...base, home: "/Users/builder", env: {}, platform: "darwin", targets });
    expect(env.CFLAGS_x86_64_apple_darwin).toBe("-ffile-prefix-map=/Users/builder=~");
  });

  it("gives C no flag when the home folder has a space (cc splits on spaces)", () => {
    const r = releaseEnv({ ...base, home: "C:\\Users\\Jo Doe", env: {}, platform: "win32" });
    expect(r.cflag).toBeNull();
    expect(r.env.CFLAGS).toBeUndefined();
  });
});

describe("home path check", () => {
  it("counts ASCII and UTF-16 paths, either slash, any case", () => {
    const buf = Buffer.concat([
      Buffer.from(`panic at ${HOME}\\.cargo\\registry\\x.rs\0`, "latin1"),
      Buffer.from("c:/users/BUILDER/proj/a.rs\0", "latin1"),
      Buffer.from(`${HOME}\\target\\quickjs.c\0`, "utf16le"),
      Buffer.from("~/.cargo/registry/y.rs\0", "latin1"),
    ]);
    expect(scan(buf, HOME).count).toBe(3);
  });
});
