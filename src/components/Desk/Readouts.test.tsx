// @vitest-environment jsdom
// The risk readout names which bots each limit covers; it sits in the Risk &
// safety summary panel (it was mounted nowhere before 12 Dec 2026).
import { act } from "react";
import { createRoot } from "react-dom/client";
import { beforeAll, expect, it } from "vitest";
import { DeskContextProvider } from "@/app/DeskProvider";
import { SAMPLE_DESK_CONTEXT } from "@/dev/shot/shot.mock";
import i18n from "@/i18n";
import { RiskReadout } from "./Readouts";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});

it("names the scope of each limit and links nowhere on the Risk page itself", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () =>
    root.render(
      <DeskContextProvider value={SAMPLE_DESK_CONTEXT}>
        <RiskReadout link={false} />
      </DeskContextProvider>,
    ),
  );
  expect(host.textContent).toContain("Max open positions per bot (TradingView, Pine, New trade)");
  expect(host.textContent).toContain("Daily stop (TradingView, Pine, New trade)");
  expect(host.textContent).toContain("DCA/Grid budget cap");
  expect(host.querySelector("a")).toBeNull();
  await act(async () => root.unmount());
});
