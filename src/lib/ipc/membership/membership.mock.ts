/**
 * Dev-only in-memory membership that answers any login with "active, aleph";
 * reached only through `devMock` in ../bridge, which keeps it out of the
 * release bundle.
 */

import { ANONYMOUS, type MembershipView } from "./membership";

export const mock = (() => {
  let view: MembershipView = { ...ANONYMOUS };
  let email = "";
  const open = () => {
    view = {
      authenticated: true,
      active: true,
      state: "active",
      email,
      displayName: email.split("@")[0],
      tier: "aleph",
      cancelAtPeriodEnd: false,
      billingStatus: "active",
      checkedAtMs: Date.now(),
    };
    return Promise.resolve(view);
  };
  return {
    status: () => Promise.resolve(view),
    /** An address starting with "2fa" walks the code step; 123456 is right. */
    login(address: string) {
      email = address;
      if (!address.startsWith("2fa")) return open();
      view = { ...ANONYMOUS, twoFactorPending: true };
      return Promise.resolve(view);
    },
    loginCode(code: string) {
      return code.trim() === "123456" ? open() : Promise.reject(new Error("twoFactorWrongCode"));
    },
    cancelCode() {
      view = { ...view, twoFactorPending: false };
      return Promise.resolve(view);
    },
    logout() {
      view = { ...ANONYMOUS };
      return Promise.resolve(view);
    },
  };
})();
