/**
 * Crash replay results of this window, keyed by the settings (name and
 * template id left out, as Rust's settings hash does). The create page, the
 * bot detail and the Live check line read the same entry, so a replay run
 * before Start is not run again before Go live. Nothing here blocks Start.
 */

import { useCallback, useSyncExternalStore } from "react";
import { errorMessage } from "@/lib/ipc/bridge";
import { crashReplay, type CrashReplayDto } from "@/lib/ipc/strategy/backtest";
import type { StrategyConfig } from "@/lib/ipc/strategy/strategy";

export type CrashEntry =
  | { status: "running" }
  | { status: "done"; dto: CrashReplayDto }
  | { status: "error"; error: string };

/** JSON with sorted keys, so the same settings give the same key whatever their source. */
function stable(v: unknown): string {
  if (Array.isArray(v)) return `[${v.map(stable).join(",")}]`;
  if (v && typeof v === "object") {
    const o = v as Record<string, unknown>;
    return `{${Object.keys(o)
      .filter((k) => o[k] !== undefined)
      .sort()
      .map((k) => `${JSON.stringify(k)}:${stable(o[k])}`)
      .join(",")}}`;
  }
  return JSON.stringify(v ?? null);
}

/** The replay key of `cfg`: every setting except its name and template id. */
export function crashKey(cfg: StrategyConfig): string {
  return stable({ ...cfg, name: "", presetId: null });
}

const entries = new Map<string, CrashEntry>();
const subs = new Set<() => void>();
let version = 0;

function put(key: string, e: CrashEntry) {
  entries.set(key, e);
  version += 1;
  for (const f of subs) f();
}

export const crashStore = {
  get: (key: string): CrashEntry | null => entries.get(key) ?? null,
  version: () => version,
  subscribe(cb: () => void): () => void {
    subs.add(cb);
    return () => {
      subs.delete(cb);
    };
  },
  /** Runs the replay for `cfg` unless one for the same settings is running. */
  async run(cfg: StrategyConfig): Promise<void> {
    const key = crashKey(cfg);
    if (entries.get(key)?.status === "running") return;
    put(key, { status: "running" });
    try {
      put(key, { status: "done", dto: await crashReplay(cfg) });
    } catch (e) {
      put(key, { status: "error", error: errorMessage(e, "historyNetwork") });
    }
  },
};

/** Tests only. */
export function resetCrashStore() {
  entries.clear();
  version = 0;
}

/** The replay entry of `cfg` (null: not run) and a starter. */
export function useCrashReplay(cfg: StrategyConfig | null): { entry: CrashEntry | null; run: () => void } {
  useSyncExternalStore(crashStore.subscribe, crashStore.version);
  const entry = cfg ? crashStore.get(crashKey(cfg)) : null;
  const run = useCallback(() => {
    if (cfg) void crashStore.run(cfg);
  }, [cfg]);
  return { entry, run };
}
