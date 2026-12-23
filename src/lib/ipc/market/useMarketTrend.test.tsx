// @vitest-environment jsdom
// A failed refresh drops the old BTC reading: a past state is never shown as now.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const read = vi.hoisted(() => vi.fn());
vi.mock("./trend", () => ({ marketTrend: read }));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

beforeEach(() => void vi.useFakeTimers({ now: 1_000_000_000 }));
afterEach(() => void vi.useRealTimers());

it("shows a reading, drops it when the refresh fails, and reads again within minutes", async () => {
  const { useMarketTrend } = await import("./useMarketTrend");
  const View = () => {
    const { trend, error } = useMarketTrend();
    return <p>{trend ? `gap ${trend.gapPct}` : error ? "unavailable" : "loading"}</p>;
  };
  const good = (gapPct: number) => ({ gapPct, checkedAtMs: Date.now() });
  read.mockImplementation(async () => good(-5));
  const host = document.createElement("div");
  const root = createRoot(host);
  await act(async () => root.render(<View />));
  expect(host.textContent).toBe("gap -5");

  read.mockImplementation(async () => Promise.reject("trendUnavailable"));
  await act(async () => vi.advanceTimersByTimeAsync(15 * 60_000));
  expect(host.textContent).toBe("unavailable");

  // A view opened during the outage starts without the old reading too.
  const second = document.createElement("div");
  const root2 = createRoot(second);
  await act(async () => root2.render(<View />));
  expect(second.textContent).toBe("unavailable");

  read.mockImplementation(async () => good(3));
  await act(async () => vi.advanceTimersByTimeAsync(5 * 60_000 + 1_000));
  expect(host.textContent).toBe("gap 3");
  await act(async () => {
    root.unmount();
    root2.unmount();
  });
});
