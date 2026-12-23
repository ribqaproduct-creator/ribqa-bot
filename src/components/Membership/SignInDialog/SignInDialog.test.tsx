// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { useMembership, STATUS_POLL_MS, RESUME_RETRY_MS, type MembershipController } from "@/components/Membership/useMembership";
import { closeSignIn, openSignIn } from "@/lib/signIn";
import { isDeskOpen } from "@/components/Workspace/Workspace";
import type { VaultController } from "@/components/Vault/useVault";
import { ANONYMOUS, type MembershipView } from "@/lib/ipc/membership/membership";
import { SignInDialog } from "./SignInDialog";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

// jsdom has no modal dialogs: the two calls the component makes, and close.
HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
  this.open = true;
};
HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
  if (!this.open) return;
  this.open = false;
  this.dispatchEvent(new Event("close"));
};

const SIGNED_IN: MembershipView = { ...ANONYMOUS, authenticated: true, active: true, state: "active", email: "a@example.test" };
const ipc = vi.hoisted(() => ({ login: vi.fn(), code: vi.fn(), cancel: vi.fn(), restore: vi.fn(), status: vi.fn(), refresh: vi.fn(), link: vi.fn() }));
vi.mock("@/lib/ipc/app/about", async (orig) => ({ ...(await orig<object>()), openHelpLink: ipc.link }));
vi.mock("@/lib/ipc/membership/membership", async (orig) => ({
  ...(await orig<object>()),
  membershipRestore: ipc.restore,
  membershipStatus: ipc.status,
  membershipRefresh: ipc.refresh,
  membershipCancelCode: ipc.cancel,
  membershipLogin: ipc.login,
  membershipLoginCode: ipc.code,
}));

let ctl: MembershipController;
function Harness() {
  ctl = useMembership();
  return (
    <>
      <button type="button" onClick={openSignIn}>
        opener
      </button>
      <SignInDialog membership={ctl} />
    </>
  );
}

let root: Root;
let host: HTMLDivElement;
beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(async () => {
  ipc.login.mockReset().mockResolvedValue({ ...ANONYMOUS, twoFactorPending: true });
  ipc.code.mockReset();
  ipc.cancel.mockReset().mockResolvedValue(ANONYMOUS);
  ipc.restore.mockReset().mockResolvedValue(ANONYMOUS);
  ipc.status.mockReset().mockResolvedValue(SIGNED_IN);
  ipc.refresh.mockReset();
  ipc.link.mockReset().mockResolvedValue(undefined);
  closeSignIn();
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root.render(<Harness />));
  await act(async () => openSignIn());
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
});

const input = (name: string) => host.querySelector<HTMLInputElement>(`input[name="${name}"]`);
async function type(name: string, value: string) {
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input(name)!, value);
    input(name)!.dispatchEvent(new Event("input", { bubbles: true }));
  });
}
const submit = () => act(async () => host.querySelector("form")!.requestSubmit());
async function toCodeStep() {
  await type("email", "a@example.test");
  await type("password", "secret");
  await submit();
}

const dialog = () => host.querySelector("dialog");

describe("two-factor sign-in", () => {
  it("asks for the code after the password, focused and ready for autofill", async () => {
    await toCodeStep();
    expect(input("password")).toBeNull();
    expect(input("one-time-code")!.autocomplete).toBe("one-time-code");
    expect(document.activeElement).toBe(input("one-time-code"));
  });

  it("a right code signs in and closes the dialog", async () => {
    ipc.code.mockResolvedValue({ ...ANONYMOUS, authenticated: true, active: true, state: "active" });
    await toCodeStep();
    await type("one-time-code", "123456");
    await submit();
    expect(ipc.code).toHaveBeenCalledWith("123456");
    expect(input("one-time-code")).toBeNull();
    expect(dialog()).toBeNull();
    expect(ctl.view.active).toBe(true);
  });

  it("a wrong code stays on the step and says so", async () => {
    ipc.code.mockRejectedValue("twoFactorWrongCode");
    await toCodeStep();
    await type("one-time-code", "000000");
    await submit();
    expect(host.querySelector("[role=alert]")!.textContent).toBe(i18n.t("errors.twoFactorWrongCode"));
    expect(input("one-time-code")!.value).toBe("");
    expect(input("one-time-code")!.getAttribute("aria-invalid")).toBe("true");
  });

  it("an ended sign-in goes back to the password with the reason", async () => {
    ipc.code.mockRejectedValue("twoFactorExpired");
    await toCodeStep();
    await type("one-time-code", "123456");
    await submit();
    expect(input("password")).not.toBeNull();
    expect(host.querySelector("[role=alert]")!.textContent).toBe(i18n.t("errors.twoFactorExpired"));
  });

  it("Back returns to the password step", async () => {
    await toCodeStep();
    const back = [...host.querySelectorAll("button")].find((b) => b.textContent === i18n.t("membership.codeBack"))!;
    await act(async () => back.click());
    expect(input("password")).not.toBeNull();
    expect(host.querySelector("[role=alert]")).toBeNull();
    // Rust forgets the pending sign-in too.
    expect(ipc.cancel).toHaveBeenCalledTimes(1);
  });
});

describe("the sign-in dialog", () => {
  it("can be dismissed at either step and comes back at the password", async () => {
    await act(async () => dialog()!.close());
    expect(dialog()).toBeNull();
    await act(async () => openSignIn());
    await toCodeStep();
    await act(async () => host.querySelector<HTMLButtonElement>(".ae-signin__close")!.click());
    expect(dialog()).toBeNull();
    await act(async () => openSignIn());
    expect(input("password")).not.toBeNull();
  });

  it("does not keep an old error after it is closed", async () => {
    ipc.login.mockRejectedValue("wrong");
    await toCodeStep();
    expect(host.querySelector("[role=alert]")).not.toBeNull();
    await act(async () => dialog()!.close());
    await act(async () => openSignIn());
    expect(host.querySelector("[role=alert]")).toBeNull();
  });

  it("links to the sign-up and forgot-password pages, and says when a link fails", async () => {
    const press = (text: string) => act(async () => [...host.querySelectorAll("button")].find((b) => b.textContent === text)!.click());
    await press("Create a free account");
    await press("Forgot password?");
    expect(ipc.link.mock.calls).toEqual([["register"], ["forgotPassword"]]);
    ipc.link.mockRejectedValue("openFailed");
    await press("Forgot password?");
    expect(host.querySelector("[role=alert]")!.textContent).toBe(i18n.t("membership.linkFailed"));
  });
});

describe("the desk without an account", () => {
  const vault = (state: string) => ({ initializing: false, status: { state } }) as unknown as VaultController;

  it("opens once the vault is unlocked, signed out, inactive or signed in", () => {
    for (const view of [ANONYMOUS, { ...SIGNED_IN, active: false, state: "inactive" as const }, SIGNED_IN]) {
      expect(isDeskOpen({ ...ctl, view }, vault("unlocked"))).toBe(true);
      expect(isDeskOpen({ ...ctl, view }, vault("locked"))).toBe(false);
      expect(isDeskOpen({ ...ctl, view }, vault("absent"))).toBe(false);
    }
    expect(isDeskOpen({ ...ctl, initializing: true }, vault("unlocked"))).toBe(false);
  });

  it("someone who never signed in gets no notice", () => {
    expect(ctl.sessionNotice).toBeNull();
  });
});

describe("a session the server ended", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("is noticed in the background, said once and can be dismissed", async () => {
    ipc.login.mockResolvedValue(SIGNED_IN);
    await toCodeStep();
    expect(ctl.view.authenticated).toBe(true);
    ipc.status.mockResolvedValue({ ...ANONYMOUS, sessionEnded: true });
    await act(async () => vi.advanceTimersByTimeAsync(STATUS_POLL_MS));
    expect(ctl.view.authenticated).toBe(false);
    expect(ctl.sessionNotice).toBe("ended");
    await act(async () => ctl.dismissNotice());
    expect(ctl.sessionNotice).toBeNull();
    // Signed out: nothing is polled any more.
    const calls = ipc.status.mock.calls.length;
    await act(async () => vi.advanceTimersByTimeAsync(10 * STATUS_POLL_MS));
    expect(ipc.status.mock.calls.length).toBe(calls);
    expect(ctl.sessionNotice).toBeNull();
  });

  it("a saved session is resumed once ribqa.com answers", async () => {
    await act(async () => root.unmount());
    ipc.restore.mockResolvedValue({ ...ANONYMOUS, resumePending: true });
    root = createRoot(host);
    await act(async () => root.render(<Harness />));
    expect(ctl.sessionNotice).toBe("resuming");
    ipc.restore.mockResolvedValue(SIGNED_IN);
    await act(async () => vi.advanceTimersByTimeAsync(RESUME_RETRY_MS));
    expect(ctl.view.active).toBe(true);
    expect(ctl.sessionNotice).toBeNull();
  });
});
