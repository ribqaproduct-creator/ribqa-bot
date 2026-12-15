#!/usr/bin/env node
/**
 * Fails when a release binary still names the builder's home folder:
 *
 *   node scripts/check-no-home-paths.cjs <file-or-folder>... [--home <path>]
 *
 * Counts every occurrence of the home folder path, in ASCII/UTF-8 and in
 * UTF-16LE (MSVC wide __FILE__), with either slash and any letter case.
 * Prints the count per file and a few samples. Exit 1 when any is left.
 * See scripts/tauri-release.cjs for how the paths are kept out.
 */
const fs = require("fs");
const os = require("os");
const path = require("path");

function needles(home) {
  const forms = new Set([home, home.replace(/\\/g, "/"), home.replace(/\//g, "\\")]);
  const out = [];
  for (const f of forms) {
    out.push(Buffer.from(f.toLowerCase(), "utf8"));
    out.push(Buffer.from(f.toLowerCase(), "utf16le"));
  }
  return out;
}

/** Pure: occurrences of `home` in `buf` and up to `max` samples. */
function scan(buf, home, max = 5) {
  const lower = Buffer.from(buf.toString("latin1").toLowerCase(), "latin1");
  let count = 0;
  const samples = [];
  for (const n of needles(home)) {
    let at = lower.indexOf(n);
    while (at !== -1) {
      count += 1;
      if (samples.length < max) {
        const wide = n.length > 1 && n[1] === 0;
        const raw = buf.subarray(at, at + (wide ? 240 : 120));
        samples.push((wide ? raw.toString("utf16le") : raw.toString("latin1")).split("\0")[0]);
      }
      at = lower.indexOf(n, at + n.length);
    }
  }
  return { count, samples };
}

function files(p) {
  const st = fs.statSync(p);
  if (!st.isDirectory()) return [p];
  return fs.readdirSync(p).flatMap((e) => files(path.join(p, e)));
}

function main() {
  const args = process.argv.slice(2);
  let home = os.homedir();
  const at = args.indexOf("--home");
  if (at !== -1) {
    home = args[at + 1];
    args.splice(at, 2);
  }
  if (args.length === 0) {
    console.error("usage: check-no-home-paths.cjs <file-or-folder>... [--home <path>]");
    process.exit(2);
  }
  let total = 0;
  for (const f of args.flatMap(files)) {
    const { count, samples } = scan(fs.readFileSync(f), home);
    total += count;
    console.log(`${count}\t${f}`);
    for (const s of samples) console.log(`\t  ${s}`);
  }
  console.log(`home folder paths: ${total}`);
  process.exit(total === 0 ? 0 : 1);
}

if (require.main === module) main();

module.exports = { scan };
