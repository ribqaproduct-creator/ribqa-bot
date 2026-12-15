// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import "@/i18n";
import { TermsScreen } from "./TermsScreen";
import { termsCoverPage } from "./useTerms";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const open = vi.fn();
vi.mock("@/lib/ipc/app/about", () => ({ openHelpLink: (l: string) => open(l) }));

let root: Root | null = null;
let host: HTMLDivElement | null = null;

afterEach(() => {
  act(() => root?.unmount());
  host?.remove();
  root = null;
  host = null;
  open.mockReset();
});

async function mount(onAccept: () => Promise<string | null>) {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<TermsScreen onAccept={onAccept} />));
  return host;
}

describe("terms acceptance", () => {
  it("never covers Positions, waits for the local read, and shows until accepted", () => {
    expect(termsCoverPage("needed", "positions")).toBe("page");
    expect(termsCoverPage("loading", "positions")).toBe("page");
    expect(termsCoverPage("needed", "dashboard")).toBe("terms");
    expect(termsCoverPage("loading", "dashboard")).toBe("wait");
    expect(termsCoverPage("accepted", "dashboard")).toBe("page");
  });

  it("opens the three documents on ribqa.com and continues only with the box ticked", async () => {
    const accept = vi.fn(() => Promise.resolve(null));
    const el = await mount(accept);
    const links = [...el.querySelectorAll<HTMLButtonElement>(".ae-terms__docs button")];
    expect(links.map((b) => b.textContent)).toEqual(["Terms of Use", "Privacy Policy", "Trading risk notice"]);
    for (const b of links) await act(async () => b.click());
    expect(open.mock.calls.map((c) => c[0])).toEqual(["terms", "privacy", "riskNotice"]);

    const form = el.querySelector<HTMLFormElement>("form")!;
    const box = el.querySelector<HTMLInputElement>("input[type=checkbox]")!;
    expect(box.required).toBe(true);
    await act(async () => form.requestSubmit());
    expect(accept).not.toHaveBeenCalled();
    await act(async () => box.click());
    await act(async () => form.requestSubmit());
    expect(accept).toHaveBeenCalledTimes(1);
    expect(el.querySelector("a[href*='positions']")).not.toBeNull();
  });

  it("says so when the acceptance could not be saved", async () => {
    const el = await mount(() => Promise.resolve("storeWriteFailed"));
    await act(async () => el.querySelector<HTMLInputElement>("input[type=checkbox]")!.click());
    await act(async () => el.querySelector<HTMLFormElement>("form")!.requestSubmit());
    expect(el.querySelector("[role=alert]")).not.toBeNull();
  });
});
