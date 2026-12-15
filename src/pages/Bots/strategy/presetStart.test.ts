// The New bot form and "Use preset" open valid for every template (owner,
// 12 Dec 2026): the budget is within the risk level's free room, at least the
// pair's real minimum, and the order count fits it. Runs over all 13
// templates against the dev stand-in of strategy_budget_floor (BTCUSDT's
// smallest order 92.66 USDT, ETHUSDT 21.55).
import { describe, expect, it } from "vitest";
import { strategyBudgetFloor, strategyPresets, strategyValidate } from "@/lib/ipc/strategy/strategy";
import { orderCount, saveMinimum } from "./budgetFloor";
import { openingConfig, presetStartConfig } from "./presetStart";

const ROOMS: (number | null)[] = [200, 1000, null];

describe("opening config over every template", () => {
  it("there are 13 templates", async () => {
    expect(await strategyPresets()).toHaveLength(13);
  });

  it.each(ROOMS)("room %s: every template opens valid, within the room, at or above its minimum", async (room) => {
    const rows: string[] = [];
    for (const p of await strategyPresets()) {
      const base = presetStartConfig(p, p.config.params.kind, null);
      const r = await openingConfig(base, room, strategyBudgetFloor);
      if (!r.cfg) {
        // Nothing fits: only when even the fewest orders need more than the
        // room, and the form then says that minimum with a Risk level link.
        expect(room, p.id).not.toBeNull();
        expect(r.smallest, p.id).toBeGreaterThan(room!);
        rows.push(`${p.id} ${base.symbol} NO FIT: smallest ${r.smallest}`);
        continue;
      }
      const cfg = r.cfg;
      const min = saveMinimum({ status: "ready", floor: await strategyBudgetFloor(cfg) });
      if (min !== null) expect(cfg.budget, p.id).toBeGreaterThanOrEqual(min - 1e-9);
      if (room !== null) expect(cfg.budget, p.id).toBeLessThanOrEqual(room + 1e-9);
      expect((await strategyValidate(cfg)).ok, p.id).toBe(true);
      rows.push(`${p.id} ${cfg.symbol} budget=${cfg.budget} orders=${orderCount(cfg)}/${orderCount(base)} min=${min}`);
    }
    if (process.env.PRINT_DEFAULTS) {
      const { appendFileSync } = await import("node:fs");
      appendFileSync(process.env.PRINT_DEFAULTS, `room ${room}\n${rows.join("\n")}\n`);
    }
  });

  it("never raises a budget beyond the room, and fits orders when the room is below the minimum", async () => {
    const p = (await strategyPresets()).find((x) => x.id === "dca_long_classic")!;
    const base = presetStartConfig(p, "dca", null);
    const r = await openingConfig(base, 100, strategyBudgetFloor);
    if (r.cfg) {
      expect(r.cfg.budget).toBeLessThanOrEqual(100);
      expect(r.fitted === null || r.fitted.to < r.fitted.from).toBe(true);
    } else {
      expect(r.smallest).toBeGreaterThan(100);
    }
  });
});
