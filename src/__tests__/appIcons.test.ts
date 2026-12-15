import { describe, expect, it } from "vitest";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath, URL } from "node:url";

/**
 * Every icon a Tauri config names must exist and have the size its name or
 * format promises: a missing or wrong file only shows up at bundle time, on
 * the build machine. Also checks the tray icon set the tray code reads.
 */
const TAURI = fileURLToPath(new URL("../../src-tauri/", import.meta.url));

function config(name: string): { bundle?: { icon?: string[] } } {
  return JSON.parse(readFileSync(TAURI + name, "utf8"));
}

function pngSize(buf: Buffer): [number, number] {
  expect(buf.subarray(1, 4).toString("latin1")).toBe("PNG");
  return [buf.readUInt32BE(16), buf.readUInt32BE(20)];
}

function icoSizes(buf: Buffer): number[] {
  expect(buf.readUInt16LE(2)).toBe(1);
  const n = buf.readUInt16LE(4);
  return Array.from({ length: n }, (_, i) => buf.readUInt8(6 + i * 16) || 256).sort((a, b) => a - b);
}

function checkIcon(rel: string) {
  const path = TAURI + rel;
  expect(existsSync(path), `${rel} exists`).toBe(true);
  const buf = readFileSync(path);
  if (rel.endsWith(".png")) {
    const [w, h] = pngSize(buf);
    expect(w, `${rel} is square`).toBe(h);
    const m = /(\d+)x(\d+)(@2x)?\.png$/.exec(rel);
    if (m) expect(w, `${rel} size`).toBe(Number(m[1]) * (m[3] ? 2 : 1));
  } else if (rel.endsWith(".ico")) {
    expect(icoSizes(buf), `${rel} sizes`).toEqual(expect.arrayContaining([16, 24, 32, 48, 256]));
  } else if (rel.endsWith(".icns")) {
    expect(buf.subarray(0, 4).toString("latin1")).toBe("icns");
    expect(buf.readUInt32BE(4), `${rel} length header`).toBe(buf.length);
  } else {
    throw new Error(`unknown icon type: ${rel}`);
  }
}

describe("app icons", () => {
  for (const name of ["tauri.conf.json", "tauri.testnet.conf.json"]) {
    it(`${name}: every bundle.icon exists with the right size`, () => {
      const icons = config(name).bundle?.icon ?? [];
      expect(icons.length).toBeGreaterThan(0);
      icons.forEach(checkIcon);
    });
  }

  it("TESTNET uses its own icon set", () => {
    const main = config("tauri.conf.json").bundle?.icon ?? [];
    const testnet = config("tauri.testnet.conf.json").bundle?.icon ?? [];
    expect(testnet.every((p) => p.startsWith("icons/testnet/"))).toBe(true);
    for (const p of testnet) {
      const twin = main.find((m) => m.split("/").pop() === p.split("/").pop());
      if (twin) expect(readFileSync(TAURI + p).equals(readFileSync(TAURI + twin)), `${p} differs from ${twin}`).toBe(false);
    }
  });

  it("tray icons exist at 16 and 32 px", () => {
    for (const [file, size] of [
      ["tray-light-16.png", 16],
      ["tray-light-32.png", 32],
      ["tray-dark-16.png", 16],
      ["tray-dark-32.png", 32],
      ["trayTemplate.png", 16],
      ["trayTemplate@2x.png", 32],
      ["tray-tile-16.png", 16],
      ["tray-tile-32.png", 32],
    ] as const) {
      const path = `${TAURI}icons/tray/${file}`;
      expect(existsSync(path), file).toBe(true);
      expect(pngSize(readFileSync(path))).toEqual([size, size]);
    }
  });

  it("Windows and Linux use the light-tile tray icon, which reads on light and dark taskbars (8 Dec 2026)", () => {
    const tray = readFileSync(`${TAURI}src/app/tray.rs`, "utf8");
    expect(tray).toContain('include_image!("icons/tray/tray-tile-32.png")');
    expect(tray).not.toContain('include_image!("icons/tray/tray-dark-32.png")');
    expect(tray).not.toContain('.tooltip("ribqa bot")');
  });
});
