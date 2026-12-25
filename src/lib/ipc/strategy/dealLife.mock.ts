/**
 * DEV-ONLY browser preview. Unavailable outside the screenshot harness;
 * inside it (?shot=, "Sample data") an invented table.
 */

import type { DealLife } from "./dealLife";

export function dealLife(): DealLife {
  if (!new URLSearchParams(window.location.search).has("shot")) throw "liveUnavailable";
  return {
    dataEnd: "2027-03-01T00:00:00Z",
    firstMonth: "2027-01",
    marks: [
      { side: "long", hours: 24, deals: 200, profit: 150, loss: 10, open: 40, enough: true },
      { side: "long", hours: 72, deals: 100, profit: 60, loss: 10, open: 30, enough: true },
      { side: "short", hours: 24, deals: 12, profit: 10, loss: 1, open: 1, enough: false },
    ],
  };
}
