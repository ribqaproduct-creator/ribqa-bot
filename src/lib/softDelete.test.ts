// One-click Delete with Undo (owner, 12 Dec 2026): the bot leaves the list at
// once, Rust is asked only after the Undo window, and a refusal stays visible.
import { afterEach, describe, expect, it, vi } from "vitest";
import { commitPendingDeletes, dismissDelete, flushDelete, pendingDeletes, resetPendingDeletes, softDelete, undoDelete, UNDO_MS } from "./softDelete";

afterEach(() => {
  resetPendingDeletes();
  vi.useRealTimers();
});

describe("soft delete", () => {
  it("gives at least 10 seconds to undo", () => {
    expect(UNDO_MS).toBeGreaterThanOrEqual(10_000);
  });

  it("commits after the window, not before", async () => {
    vi.useFakeTimers();
    const commit = vi.fn(async () => null);
    softDelete({ id: "a", name: "A", commit });
    expect(pendingDeletes().map((p) => p.id)).toEqual(["a"]);
    await vi.advanceTimersByTimeAsync(UNDO_MS - 100);
    expect(commit).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(200);
    expect(commit).toHaveBeenCalledTimes(1);
    expect(pendingDeletes()).toEqual([]);
  });

  it("Undo restores and never commits", async () => {
    vi.useFakeTimers();
    const commit = vi.fn(async () => null);
    const restore = vi.fn(async () => undefined);
    softDelete({ id: "b", name: "B", commit, restore });
    await undoDelete("b");
    await vi.advanceTimersByTimeAsync(UNDO_MS * 2);
    expect(restore).toHaveBeenCalledTimes(1);
    expect(commit).not.toHaveBeenCalled();
    expect(pendingDeletes()).toEqual([]);
  });

  it("a refused delete stays on screen with its reason", async () => {
    softDelete({ id: "c", name: "C", commit: async () => "The bot holds an open position." });
    await flushDelete("c");
    expect(pendingDeletes()).toEqual([expect.objectContaining({ id: "c", failed: "The bot holds an open position." })]);
  });

  // Review 12 Dec #1: once sent, the line says Deleting and Undo can no longer take it back.
  it("while the delete is in flight Undo and dismiss do nothing, and restore runs once on refusal", async () => {
    let answer!: (v: string | null) => void;
    const commit = vi.fn(() => new Promise<string | null>((r) => (answer = r)));
    const restore = vi.fn(async () => undefined);
    softDelete({ id: "d", name: "D", commit, restore });
    const sent = flushDelete("d");
    expect(pendingDeletes()[0].inFlight).toBe(true);
    await undoDelete("d");
    dismissDelete("d");
    expect(restore).not.toHaveBeenCalled();
    expect(pendingDeletes()).toHaveLength(1);
    await flushDelete("d"); // a second send while in flight is ignored
    answer("Refused.");
    await sent;
    expect(commit).toHaveBeenCalledTimes(1);
    expect(restore).toHaveBeenCalledTimes(1);
    expect(pendingDeletes()[0]).toEqual(expect.objectContaining({ id: "d", failed: "Refused.", inFlight: false }));
    await undoDelete("d");
    expect(restore).toHaveBeenCalledTimes(1);
  });

  it("a refusal for an entry that left the list while in flight still shows", async () => {
    let answer!: (v: string | null) => void;
    softDelete({ id: "e", name: "E", commit: () => new Promise<string | null>((r) => (answer = r)) });
    const sent = flushDelete("e");
    resetPendingDeletes();
    answer("Refused.");
    await sent;
    expect(pendingDeletes()).toEqual([expect.objectContaining({ id: "e", failed: "Refused." })]);
  });

  // Review 12 Dec #7: a confirmed quit sends what is still in its Undo window.
  it("commitPendingDeletes sends every pending delete now", async () => {
    const a = vi.fn(async () => null);
    const b = vi.fn(async () => null);
    softDelete({ id: "f", name: "F", commit: a });
    softDelete({ id: "g", name: "G", commit: b });
    await commitPendingDeletes();
    expect(a).toHaveBeenCalledTimes(1);
    expect(b).toHaveBeenCalledTimes(1);
    expect(pendingDeletes()).toEqual([]);
  });
});
