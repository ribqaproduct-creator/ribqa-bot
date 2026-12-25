// @vitest-environment jsdom
/**
 * TESTNET, 24 Dec 2026 (0.4.2): Before you trade blanked the whole window.
 * ribqa.com sent `news.lines: null` (no digest for 36 h) and nothing caught
 * the drawing error.
 */
import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { PageErrorBoundary } from "@/components/PageError/PageErrorBoundary";
import i18n from "@/i18n";
import coded from "@/lib/ipc/beforeYouTrade/beforeYouTrade.coded.fixture.json";
import { BeforeYouTradePage } from "@/pages/BeforeYouTrade/BeforeYouTradePage";

vi.mock("@/lib/ipc/beforeYouTrade/beforeYouTrade", async (orig) => ({
  ...(await orig<typeof import("@/lib/ipc/beforeYouTrade/beforeYouTrade")>()),
  beforeYouTrade: async () => ({
    payload: { ...coded, news: { ...coded.news, status: "unavailable", reason: "the latest digest is older than 36 h", reason_code: "news_digest_old", reason_args: { max_age_h: 36 }, lines_total: 0, lines: null } },
    fetchedAtMs: Date.now(),
    stale: false,
    error: null,
  }),
}));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((media: string) =>
  ({ matches: false, media, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

let root: Root;
let host: HTMLDivElement;
async function show(node: ReactNode) {
  await act(async () => root.render(node));
  await act(async () => void (await new Promise((r) => setTimeout(r, 60))));
}
beforeAll(async () => void (await i18n.changeLanguage("en")));
beforeEach(() => {
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host, { onCaughtError: () => undefined });
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
});

describe("a page that cannot be drawn", () => {
  it("Before you trade opens when ribqa.com has no news lines, and says so in one sentence", async () => {
    await show(<BeforeYouTradePage />);
    expect(host.querySelector('[data-testid="byt-news-none"]')!.textContent).toBe("No news summary is available right now.");
    // No line count, no language note, no word about an older digest.
    expect(host.querySelector("#byt-news")!.textContent).not.toMatch(/lines shown|previous digest|English/);
    expect(host.querySelector("#byt-listings")).not.toBeNull();
  });

  it("an error stays inside the page, and Try again draws it once more", async () => {
    let broken = true;
    const Page = () => {
      if (broken) throw new Error("boom");
      return <p>page is back</p>;
    };
    await show(
      <>
        <nav>menu</nav>
        <PageErrorBoundary>
          <Page />
        </PageErrorBoundary>
      </>,
    );
    expect(host.textContent).toContain("menu");
    expect(host.querySelector('[role="alert"]')!.textContent).toContain("This page could not be shown");
    expect(host.textContent).not.toContain("boom");
    broken = false;
    await act(async () => host.querySelector("button")!.click());
    expect(host.textContent).toContain("page is back");
  });
});
