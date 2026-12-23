/**
 * Exchange-catalog IPC bridge (mirrors src-tauri/src/exchange). The catalog is
 * the single source of supported exchanges for the key form and the bot's
 * exchange picker, and it comes from Rust (`exchange_list`). The only copy in
 * TypeScript is the dev-only preview in exchange.mock.ts (`npm run dev`).
 */

import { devMock, inTauri, invoke } from "../bridge";

type Mock = typeof import("./exchange.mock");
const mock = <T>(run: (m: Mock) => Promise<T>) => devMock(() => import("./exchange.mock"), run);

/**
 * Where a venue stands for real money (Rust `caps::LiveState`).
 * `noTestNetwork`: price data and paper only, because the venue has no test
 * network for the dry run (Kraken Futures).
 * `notInRelease`: price data and paper only, because the venue is not in this
 * release's live target (WOO X; Rust `caps::NOT_IN_RELEASE`).
 */
export type VenueLive = "verified" | "notVerified" | "paperOnly" | "noTestNetwork" | "notInRelease";

/** What an order venue can do (Rust `caps::OrderView`). */
export interface OrderView {
  keyFields: "keySecret" | "keySecretPassphrase" | "walletAgentKey";
  stop: "closesPosition" | "reduceOnlyFullSize";
  stopMove: "stopBeside" | "inPlace" | "placeThenCancel";
  /** `accountSetting`: one setting for the whole account, read and never switched (Bybit). */
  isolated: "setMode" | "perOrder" | "viaLeverage" | "accountSetting" | "notOffered";
  /** The price the stop and take-profit fire on (Rust `caps::TriggerPrice`). */
  trigger: "last" | "mark";
  testnet: boolean;
}

/** One of the 14 venues (Rust `caps::VenueView`). */
export interface VenueView {
  /** Margin and settlement coin of its perpetuals: USDT, USDC or USD. */
  margin: string;
  live: VenueLive;
  /** Null on a price-data / paper venue: no order path, no key. */
  orders: OrderView | null;
}

export interface ExchangeInfo {
  id: string;
  name: string;
  supportsFutures: boolean;
  supportsSpot: boolean;
  /** Present for the 14 venues (9 order venues, 5 paper venues). */
  venue?: VenueView;
}

// The catalog is fixed for the process lifetime, so every caller shares one
// request. A failed request is forgotten so the next caller can retry.
let pending: Promise<ExchangeInfo[]> | null = null;

export function exchangeList(): Promise<ExchangeInfo[]> {
  if (!pending) {
    pending = (inTauri() ? invoke<ExchangeInfo[]>("exchange_list") : mock((m) => Promise.resolve(m.CATALOG))).catch(
      (e: unknown) => {
        pending = null;
        throw e;
      },
    );
  }
  return pending;
}

/** Display name for an exchange id, from a loaded catalog; the id itself
 *  while the catalog is not loaded (or the id is unknown). */
export function exchangeName(id: string, catalog: ExchangeInfo[] | null): string {
  return catalog?.find((e) => e.id === id)?.name ?? id;
}

export interface FuturesPosition {
  symbol: string;
  positionAmt: number;
  entryPrice: number;
  unrealizedPnl: number;
}

/** The connected exchange's USDT-M futures wallet: balance + open positions.
 * Read-only; the vaulted key never leaves the device (see src-tauri). */
export interface FuturesAccount {
  totalWalletBalance: number;
  availableBalance: number;
  totalUnrealizedPnl: number;
  positions: FuturesPosition[];
}

/** Fetches the connected exchange's futures account. */
export function exchangeAccount(exchangeId: string): Promise<FuturesAccount> {
  if (inTauri()) return invoke<FuturesAccount>("exchange_account", { exchangeId });
  return mock((m) => m.account());
}

/** The word the close dialogs make the user type; the backend checks it too. */
export const CLOSE_CONFIRMATION = "CLOSE";

/** Closes ONE open futures position at market (reduce-only). A REAL order on
 * the user's real account — user-initiated, gated behind the vaulted key. The
 * browser fallback is a no-op so `npm run dev` never touches an exchange. */
export function exchangeClosePosition(exchangeId: string, symbol: string, confirmation: string): Promise<void> {
  if (inTauri()) return invoke<void>("exchange_close_position", { exchangeId, symbol, confirmation });
  return mock(() => Promise.resolve());
}

/** Kill switch: closes EVERY open futures position at market. Resolves to the
 * number closed. Real orders (see above); dev fallback returns 0. */
export function exchangeCloseAll(exchangeId: string, confirmation: string): Promise<number> {
  if (inTauri()) return invoke<number>("exchange_close_all", { exchangeId, confirmation });
  return mock(() => Promise.resolve(0));
}

/** The exchange's tradable USDT symbols for one market (Binance today; empty
 * elsewhere or when the fetch fails). Browser fallback: a few majors. */
export function exchangeSymbols(exchangeId: string, futures: boolean): Promise<string[]> {
  if (inTauri()) return invoke<string[]>("exchange_symbols", { exchangeId, futures });
  return mock((m) => m.symbols(exchangeId));
}

/** The bot whose stored stop / take-profit id an exchange order carries (Rust `exchange_orders::OrderOwner`). */
export interface OrderOwner {
  botId: string;
  botName: string;
  /** A signal bot: `botId` is its kind. */
  signal: boolean;
  role: "stop" | "takeProfit" | "oldStop";
}

/** One resting order on the exchange, regular or conditional (algo) book. Read-only. */
export interface ExchangeOpenOrder {
  id: number;
  algo: boolean;
  symbol: string;
  side: string;
  orderType: string;
  trigger: number | null;
  price: number | null;
  /** Null on a closePosition order: it closes whatever is held. */
  qty: number | null;
  closePosition: boolean;
  reduceOnly: boolean;
  clientId: string | null;
  /** Null: no bot of this app holds this order's id. */
  owner: OrderOwner | null;
}

/** Every open and conditional order on the account (Binance only). The
 * browser preview has no exchange behind it, so it rejects (no order is
 * invented) unless the dev screenshot harness set its labelled sample. */
export function exchangeOpenOrders(exchangeId: string): Promise<ExchangeOpenOrder[]> {
  if (inTauri()) return invoke<ExchangeOpenOrder[]>("exchange_open_orders", { exchangeId });
  return mock((m) => m.openOrders());
}
