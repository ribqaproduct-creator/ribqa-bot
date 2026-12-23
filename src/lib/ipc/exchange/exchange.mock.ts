/**
 * DEV-ONLY browser preview for the exchange IPC (no Rust in `npm run dev`).
 * Reached through `devMock`, so the released bundle drops this module. The
 * preview has no exchange behind it: no balance or position is invented.
 */

import type { ExchangeInfo, ExchangeOpenOrder, FuturesAccount } from "./exchange";

type O = NonNullable<NonNullable<ExchangeInfo["venue"]>["orders"]>;
const order = (over: Partial<O> = {}, margin = "USDT", live: "verified" | "notVerified" = "notVerified"): ExchangeInfo["venue"] => ({
  margin,
  live,
  orders: { keyFields: "keySecret", stop: "reduceOnlyFullSize", stopMove: "placeThenCancel", isolated: "setMode", trigger: "last", testnet: true, ...over },
});
const paper = (margin = "USDT", live: "paperOnly" | "noTestNetwork" | "notInRelease" = "paperOnly"): ExchangeInfo["venue"] => ({ margin, live, orders: null });
const ex = (id: string, name: string, venue?: ExchangeInfo["venue"], supportsSpot = true): ExchangeInfo => ({ id, name, supportsFutures: true, supportsSpot, venue });

/** Mirrors src-tauri exchange/venue/caps.rs + providers::CATALOG (dev preview only). */
export const CATALOG: ExchangeInfo[] = [
  ex("binance", "Binance", order({ stop: "closesPosition", stopMove: "stopBeside" }, "USDT", "verified")),
  ex("bybit", "Bybit", order({ stop: "closesPosition", stopMove: "inPlace", isolated: "accountSetting" })),
  ex("okx", "OKX", order({ keyFields: "keySecretPassphrase", stop: "closesPosition", stopMove: "inPlace", isolated: "perOrder" })),
  ex("bitget", "Bitget", order({ keyFields: "keySecretPassphrase", stop: "closesPosition", stopMove: "inPlace" })),
  ex("gate", "Gate", order({ isolated: "viaLeverage" })),
  ex("htx", "HTX", paper()),
  ex("bingx", "BingX", order({ stop: "closesPosition" })),
  ex("phemex", "Phemex", paper(), false),
  ex("coinex", "CoinEx", paper()),
  // Order venues on the TESTNET build only (Rust `caps::TESTNET_ONLY`); the release preview shows them paper only.
  // WOO X is out of the 0.4.1 live target (Rust `caps::NOT_IN_RELEASE`).
  ex("woo", "WOO X", paper("USDT", "notInRelease")),
  ex("hyperliquid", "Hyperliquid", paper("USDC"), false),
  ex("krakenfutures", "Kraken Futures", paper("USD", "noTestNetwork"), false),
  ex("deribit", "Deribit", order({ isolated: "notOffered" }, "USDC"), false),
  ex("bitfinex", "Bitfinex", paper()),
  ex("mexc", "MEXC"),
  { id: "coindcx", name: "CoinDCX", supportsFutures: false, supportsSpot: true },
  { id: "bitso", name: "Bitso", supportsFutures: false, supportsSpot: true },
];

let sampleAccount: FuturesAccount | null = null;
let sampleOrders: ExchangeOpenOrder[] | null = null;

/**
 * Dev screenshot harness only (?shot=, every screen labelled "Sample data"):
 * the sample account and open orders its Exchange screens show.
 */
export function setSampleExchange(account: FuturesAccount, orders: ExchangeOpenOrder[]): void {
  sampleAccount = account;
  sampleOrders = orders;
}

export function account(): Promise<FuturesAccount> {
  if (sampleAccount) return Promise.resolve(structuredClone(sampleAccount));
  return Promise.reject("No exchange in the browser preview.");
}

/** Outside the harness no order is invented. */
export function openOrders(): Promise<ExchangeOpenOrder[]> {
  if (sampleOrders) return Promise.resolve(structuredClone(sampleOrders));
  return Promise.reject("No exchange in the browser preview.");
}

export function symbols(exchangeId: string): Promise<string[]> {
  return Promise.resolve(
    exchangeId === "binance" ? ["ADAUSDT", "BNBUSDT", "BTCUSDT", "DOGEUSDT", "ETHUSDT", "SOLUSDT", "XRPUSDT"] : [],
  );
}
