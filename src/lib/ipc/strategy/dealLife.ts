/**
 * Deal life (mirrors src-tauri/src/app/deal_life.rs): what became of the
 * paper farm's DCA deals that stayed open this long, open ones included.
 */

import { devMock, inTauri, invoke } from "../bridge";
import type { StrategySide } from "./strategy";

export interface DealMark {
  side: string;
  hours: number;
  deals: number;
  profit: number;
  loss: number;
  open: number;
  enough: boolean;
}

export interface DealLife {
  dataEnd: string;
  firstMonth: string;
  marks: DealMark[];
}

/** The ages the server counts, in hours. */
export const DEAL_AGES = [24, 72, 168, 336];

export function dealLife(): Promise<DealLife> {
  if (inTauri()) return invoke<DealLife>("deal_life");
  return devMock(
    () => import("./dealLife.mock"),
    async (m) => m.dealLife(),
  );
}

/** The highest age this deal has passed; null in its first day. */
export function agePassed(ageMs: number): number | null {
  return DEAL_AGES.filter((h) => ageMs > h * 3_600_000).pop() ?? null;
}

export function markFor(life: DealLife, side: StrategySide, hours: number): DealMark | null {
  return life.marks.find((m) => m.side === side && m.hours === hours) ?? null;
}

/** Whole percents that add up to 100: the rounding goes to the largest share. */
export function shares(m: DealMark): { profit: number; loss: number; open: number } {
  const s = { profit: Math.round((m.profit / m.deals) * 100), loss: Math.round((m.loss / m.deals) * 100), open: Math.round((m.open / m.deals) * 100) };
  const top = (["profit", "loss", "open"] as const).reduce((a, b) => (m[b] > m[a] ? b : a));
  s[top] += 100 - s.profit - s.loss - s.open;
  return s;
}
