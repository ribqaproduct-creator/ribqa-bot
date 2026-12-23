// @vitest-environment jsdom
// The venue dry run in Settings → Exchange keys → Venues (0.4.1): the column
// exists only when Rust says the build is TESTNET, Binance and paper venues
// get no button, a saved report shows its first failure, and a refusal from
// Rust is shown in the user's language.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import type { DryRunReport, DryRunStatus } from "@/lib/ipc/exchange/venueDryrun";

const status = vi.fn<() => Promise<DryRunStatus>>();
const run = vi.fn<(venue: string) => Promise<DryRunReport>>();
vi.mock("@/lib/ipc/exchange/venueDryrun", async (orig) => ({
  ...(await orig<typeof import("@/lib/ipc/exchange/venueDryrun")>()),
  venueDryrunStatus: () => status(),
  venueDryrunRun: (v: string) => run(v),
}));
vi.mock("@/lib/ipc/exchange/useExchangeCatalog", async () => {
  const { CATALOG } = await import("@/lib/ipc/exchange/exchange.mock");
  return { useExchangeCatalog: () => ({ exchanges: CATALOG, error: null }) };
});

const { VenueTable } = await import("./VenueTable");

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
let host: HTMLDivElement | null = null;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = host = null;
  status.mockReset();
  run.mockReset();
});

async function mount() {
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<VenueTable />));
}

const step = (n: number, id: string, passed: boolean) => ({
  n,
  id,
  passed,
  startedMs: 1_765_369_845_000,
  finishedMs: 1_765_369_846_000,
  orderIds: [`okx-${n}`],
  readBack: [["position", "0.02 BTC"]] as [string, string][],
  checks: [{ name: "stop rests on the exchange", passed, detail: passed ? "trigger 95000" : "missing" }],
  error: null,
});

const okxFailedAt8: DryRunReport = {
  venue: "okx",
  symbol: "BTCUSDT",
  appVersion: "0.4.1",
  startedMs: 1_765_369_845_000,
  finishedMs: 1_765_369_900_000,
  endpoint: { hosts: ["www.okx.com"], simulatedHeader: true, sandboxOption: false },
  qty: 0.02,
  priceAtStart: 100_000,
  passed: false,
  steps: [1, 2, 3, 4, 5, 6, 7].map((n) => step(n, "add", true)).concat([step(8, "secondCycle", false)]),
  cleanup: { ...step(0, "cleanup", true), checks: [] },
};

const buttons = () => [...host!.querySelectorAll("button")].filter((b) => b.textContent === "Run testnet check");

describe("venue dry run in the Venues table", () => {
  it("is absent outside the TESTNET build", async () => {
    status.mockResolvedValue({ available: false, running: false, reports: [] });
    await mount();
    expect(host!.textContent).not.toContain("Testnet check");
    expect(buttons()).toHaveLength(0);
  });

  it("offers the check on the six order venues, not Binance or paper venues", async () => {
    status.mockResolvedValue({ available: true, running: false, reports: [] });
    await mount();
    // bybit, okx, bitget, gate, bingx, deribit: the release preview's order venues besides Binance
    // (Hyperliquid and WOO X have their order path on the TESTNET build's own catalog only).
    expect(buttons()).toHaveLength(6);
    expect(host!.textContent).toContain("Not run");
  });

  it("shows a saved report's first failure and its steps", async () => {
    status.mockResolvedValue({ available: true, running: false, reports: [okxFailedAt8] });
    await mount();
    expect(host!.textContent).toContain("Failed at step 8");
    const details = host!.querySelector("details.ae-dryrun")!;
    expect(details.querySelector("summary")!.textContent).toContain("OKX: 7 of 10 steps passed");
    expect(details.textContent).toContain("8. Second cycle");
    expect(details.textContent).toContain("Cleanup");
    expect(details.textContent).toContain("okx-8");
  });

  it("runs a venue and shows a refusal in the user's language", async () => {
    status.mockResolvedValue({ available: true, running: false, reports: [] });
    run.mockRejectedValue("dryRunNotTestnet|okx: no x-simulated-trading header");
    await mount();
    const okx = [...host!.querySelectorAll("tr")].find((r) => r.textContent?.includes("OKX"))!;
    const button = [...okx.querySelectorAll("button")].find((b) => b.textContent === "Run testnet check")!;
    await act(async () => button.click());
    expect(run).toHaveBeenCalledWith("okx");
    const alert = host!.querySelector('[role="alert"]')!;
    expect(alert.textContent).toContain("OKX: Refused: the exchange client does not point at the test network");
  });
});

describe("venue rows (0.4.1, plan 4.6)", () => {
  const row = (name: string) => [...host!.querySelectorAll("tr")].find((r) => r.querySelector(".ae-venues__name")?.firstChild?.textContent === name)!;
  /** The row and its detail expander (narrow tables fold the trigger column there). */
  async function opened(name: string) {
    const r = row(name);
    const toggle = r.querySelector<HTMLButtonElement>("button[aria-expanded]");
    if (toggle) await act(async () => toggle.click());
    return `${r.textContent}${r.nextElementSibling?.textContent ?? ""}`;
  }

  it("says how far each venue is, with its margin coin next to the name", async () => {
    status.mockResolvedValue({ available: false, running: false, reports: [] });
    await mount();
    expect(row("Binance").textContent).toContain("Verified");
    expect(row("Bybit").textContent).toContain("Not verified: testnet check pending");
    expect(row("Kraken Futures").textContent).toContain("No test network: paper only");
    expect(row("HTX").textContent).toContain("Paper only");
    expect(row("HTX").textContent).not.toContain("No test network");
    // Out of the 0.4.1 live target: no pending check implied.
    expect(row("WOO X").textContent).toContain("Not in this release: paper only");
    expect(row("WOO X").textContent).not.toContain("testnet check pending");
    expect(row("Deribit").querySelector(".ae-venues__margin")?.textContent).toBe("USDC");
    expect(row("Kraken Futures").querySelector(".ae-venues__margin")?.textContent).toBe("USD");
    expect(row("Binance").querySelector(".ae-venues__margin")?.textContent).toBe("USDT");
    expect(host!.textContent).toMatch(/^.*14 venues: 7 with an order path, 7 with price data and paper trading only\./s);
  });

  it("shows the stop trigger the code sends, and none for a paper venue", async () => {
    status.mockResolvedValue({ available: false, running: false, reports: [] });
    await mount();
    expect(await opened("Bybit")).toContain("Last price");
    expect(await opened("Deribit")).toContain("Last price");
    expect(await opened("HTX")).not.toContain("Last price");
  });
});
