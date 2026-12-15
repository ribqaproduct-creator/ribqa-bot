// Mac review, 0.4.0: "Check failed (Could not fetch a valid release JSON…)"
// read like a fault. An unreachable or empty feed means there is no update
// information yet; a bad signature stays an error.
import { describe, expect, it } from "vitest";
import { feedUnavailable } from "./update";

describe("update feed unavailable", () => {
  it("an unreachable or invalid feed is no information yet", () => {
    expect(feedUnavailable("Could not fetch a valid release JSON from the remote")).toBe(true);
    expect(feedUnavailable("error sending request for url (https://ribqa.com/edge/latest.json)")).toBe(true);
    expect(feedUnavailable("Network error: connection refused")).toBe(true);
  });
  it("a signature or install fault is still an error", () => {
    expect(feedUnavailable("The signature verification failed")).toBe(false);
    expect(feedUnavailable("updateInstallFailed")).toBe(false);
  });
});
