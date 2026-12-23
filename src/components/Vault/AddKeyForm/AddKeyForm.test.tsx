// @vitest-environment jsdom
import { setTestnetWording } from "@/i18n/testnetWording";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AddCredentialInput } from "@/lib/ipc/vault/vault";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

vi.mock("@/lib/ipc/exchange/useExchangeCatalog", async () => {
  const { CATALOG } = await import("@/lib/ipc/exchange/exchange.mock");
  // As a TESTNET build lists it: Hyperliquid with its order path.
  const exchanges = CATALOG.map((x) =>
    x.id === "hyperliquid"
      ? {
          ...x,
          venue: {
            margin: "USDC",
            live: "notVerified" as const,
            orders: { keyFields: "walletAgentKey" as const, stop: "closesPosition" as const, stopMove: "inPlace" as const, isolated: "viaLeverage" as const, trigger: "mark" as const, testnet: true },
          },
        }
      : x,
  );
  return { useExchangeCatalog: () => ({ exchanges, error: null, retry: () => undefined }) };
});

const { AddKeyForm } = await import("./AddKeyForm");

let root: Root | null = null;
let host: HTMLDivElement | null = null;

async function mount(onAdd: (input: AddCredentialInput) => Promise<void>) {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<AddKeyForm onAdd={onAdd} busy={false} error={null} />));
  return host;
}

afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

/** The input whose label starts with `label`. */
function field(el: HTMLElement, label: string): HTMLInputElement {
  const l = [...el.querySelectorAll("label")].find((x) => x.textContent?.startsWith(label));
  return el.querySelector(`#${CSS.escape(l!.htmlFor)}`) as HTMLInputElement;
}

async function type(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function choose(select: HTMLSelectElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value")!.set!;
  await act(async () => {
    setter.call(select, value);
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

const submit = (el: HTMLElement) => [...el.querySelectorAll("button")].find((b) => b.textContent === "Add key") as HTMLButtonElement;
const exchange = (el: HTMLElement) => el.querySelector("select.ae-field__input") as HTMLSelectElement;
const region = (el: HTMLElement) => el.querySelector('[data-testid="okx-region"]') as HTMLSelectElement;

describe("AddKeyForm on OKX", () => {
  it("needs a passphrase and an accepted site, and sends the passphrase exactly as typed", async () => {
    const onAdd = vi.fn().mockResolvedValue(undefined);
    const el = await mount(onAdd);
    await choose(exchange(el), "okx");
    expect(region(el)).not.toBeNull();
    expect(field(el, "Passphrase").labels?.[0]?.textContent).toBe("Passphrase *");

    await type(field(el, "API key"), " okx-key ");
    await type(field(el, "API secret"), "okx-secret");
    expect(submit(el).disabled).toBe(true);
    await type(field(el, "Passphrase"), "  pass phrase ");
    expect(submit(el).disabled).toBe(true);

    await choose(region(el), "global");
    expect(submit(el).disabled).toBe(false);
    await act(async () => submit(el).click());

    expect(onAdd).toHaveBeenCalledTimes(1);
    const sent = onAdd.mock.calls[0][0] as AddCredentialInput;
    expect(sent).toMatchObject({ exchangeId: "okx", apiKey: "okx-key", apiSecret: "okx-secret", region: "global", keyType: "hmac" });
    // Never trimmed: OKX signs with the passphrase byte for byte.
    expect(sent.passphrase).toBe("  pass phrase ");
  });

  it("keeps submit closed for a site the vault refuses, and says why", async () => {
    const el = await mount(vi.fn());
    await choose(exchange(el), "okx");
    await type(field(el, "API key"), "k");
    await type(field(el, "API secret"), "s");
    await type(field(el, "Passphrase"), "p");
    for (const refused of ["eea", "us_au", "tr"]) {
      await choose(region(el), refused);
      expect(submit(el).disabled, refused).toBe(true);
      expect(el.querySelector('.ae-okxregion [role="note"]')?.textContent, refused).toBeTruthy();
    }
    await choose(region(el), "global_tr");
    expect(submit(el).disabled).toBe(false);
  });

  it("takes an EEA demo key in the TESTNET build, and still refuses the other sites", async () => {
    setTestnetWording(true);
    try {
      const el = await mount(vi.fn());
      await choose(exchange(el), "okx");
      await type(field(el, "API key"), "k");
      await type(field(el, "API secret"), "s");
      await type(field(el, "Passphrase"), "p");
      await choose(region(el), "eea");
      expect(submit(el).disabled).toBe(false);
      expect(el.querySelector('.ae-okxregion [role="note"]')).toBeNull();
      for (const refused of ["us_au", "tr"]) {
        await choose(region(el), refused);
        expect(submit(el).disabled, refused).toBe(true);
      }
    } finally {
      setTestnetWording(false);
    }
  });

  it("sends no region and no passphrase requirement for a key-and-secret venue", async () => {
    const onAdd = vi.fn().mockResolvedValue(undefined);
    const el = await mount(onAdd);
    await choose(exchange(el), "bybit");
    expect(region(el)).toBeNull();
    await type(field(el, "API key"), "k");
    await type(field(el, "API secret"), "s");
    expect(submit(el).disabled).toBe(false);
    await act(async () => submit(el).click());
    const sent = onAdd.mock.calls[0][0] as AddCredentialInput;
    expect(sent.exchangeId).toBe("bybit");
    expect("region" in sent).toBe(false);
    expect(sent.passphrase).toBeUndefined();
  });

  it("names the venue's own permissions to tick where the app has them (BingX)", async () => {
    const el = await mount(async () => undefined);
    const help = () => [...el.querySelectorAll("p.ae-subtle")].map((p) => p.textContent ?? "");
    await choose(exchange(el), "bingx");
    expect(help().some((t) => t.includes("Perpetual Futures Trading") && t.includes("Withdraw"))).toBe(true);
    await choose(exchange(el), "bybit");
    expect(help().some((t) => t.startsWith("BingX"))).toBe(false);
  });
});

describe("AddKeyForm key help (0.4.1, plan 4.6)", () => {
  const help = (el: HTMLElement) => {
    const id = field(el, "API key").getAttribute("aria-describedby")!;
    return el.querySelector(`#${CSS.escape(id)}`)?.textContent ?? "";
  };

  it("asks Bybit and Gate for key and secret only, and Bitget for a passphrase too", async () => {
    const el = await mount(vi.fn());
    const hasPassphrase = () => [...el.querySelectorAll("label")].some((l) => l.textContent?.startsWith("Passphrase"));
    for (const [venue, want] of [["bybit", false], ["gate", false], ["binance", false], ["bitget", true], ["okx", true]] as const) {
      await choose(exchange(el), venue);
      expect(hasPassphrase(), venue).toBe(want);
    }
    await choose(exchange(el), "bitget");
    expect(field(el, "Passphrase").labels?.[0]?.textContent).toBe("Passphrase *");
  });

  it("reads the venue's permissions and its key expiry rule with the key field", async () => {
    const el = await mount(vi.fn());
    await choose(exchange(el), "bybit");
    expect(help(el)).toContain("Orders and Positions");
    expect(help(el)).toContain("expires after 90 days");
    await choose(exchange(el), "okx");
    expect(help(el)).toContain("14 days without use");
    expect(help(el)).toContain("Demo trading keys do not expire");
    await choose(exchange(el), "gate");
    expect(help(el)).toContain("valid for 90 days");
    await choose(exchange(el), "bitget");
    expect(help(el)).toContain("Transfer and Withdraw off");
    expect(help(el)).not.toContain("days");
    // Every venue keeps the trade-only rule.
    expect(help(el)).toContain("Only trade-only keys are accepted");
  });
});

describe("AddKeyForm on Hyperliquid", () => {
  it("asks for the wallet address and the API wallet key, no passphrase, and says to approve it first", async () => {
    const onAdd = vi.fn().mockResolvedValue(undefined);
    const el = await mount(onAdd);
    await choose(exchange(el), "hyperliquid");
    expect(field(el, "Wallet address").labels?.[0]?.textContent).toBe("Wallet address *");
    expect(field(el, "API wallet private key")).not.toBeNull();
    expect([...el.querySelectorAll("label")].some((l) => l.textContent?.startsWith("Passphrase"))).toBe(false);
    expect(el.textContent).toContain("authorize an API wallet on hyperliquid.xyz");
    expect(el.textContent).toContain("Never paste your main wallet's key");

    await type(field(el, "Wallet address"), " 0x1719884eb866cb12b2287399b15f7db5e7d775ea ");
    await type(field(el, "API wallet private key"), "0xabc");
    await act(async () => submit(el).click());
    const sent = onAdd.mock.calls[0][0] as AddCredentialInput;
    expect(sent).toMatchObject({ exchangeId: "hyperliquid", apiKey: "0x1719884eb866cb12b2287399b15f7db5e7d775ea", apiSecret: "0xabc" });
    expect(sent.passphrase).toBeUndefined();
  });
});
