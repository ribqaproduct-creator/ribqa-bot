// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import type { ExchangeOpenOrder } from "@/lib/ipc/exchange/exchange";
import { ExchangeOrders } from "./ExchangeOrders";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((query: string) =>
  ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

const order: ExchangeOpenOrder = {
  id: 7001,
  algo: false,
  symbol: "1000SATSUSDT",
  side: "SELL",
  orderType: "LIMIT",
  trigger: null,
  price: 0.000215,
  qty: 1234567890,
  closePosition: false,
  reduceOnly: false,
  clientId: null,
  owner: null,
};

vi.mock("@/lib/ipc/exchange/exchange", () => ({
  exchangeOpenOrders: () => Promise.resolve([order]),
}));

let root: Root | null = null;
let host: HTMLDivElement | null = null;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

// A 10-digit quantity was printed raw ("1234567890"): unreadable and wider
// than the grouped figure every other quantity column shows.
describe("exchange open orders", () => {
  it("groups a large quantity like the other quantity columns", async () => {
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<ExchangeOrders exchangeId="binance" />));
    const text = host.textContent ?? "";
    expect(text).toContain("1,234,567,890");
    expect(text).not.toContain("1234567890");
  });
});
