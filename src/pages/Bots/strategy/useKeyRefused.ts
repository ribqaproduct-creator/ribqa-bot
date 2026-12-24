import { useEffect, useState } from "react";
import { exchangeAccount } from "@/lib/ipc/exchange/exchange";

/**
 * Whether `venue` refuses the stored key right now. The vault only remembers
 * the check made when the key was saved; a key deleted or changed on the
 * exchange since then still reads "trade only" there. One signed account
 * read, repeated when the user comes back to the window. Only the exchange's
 * own refusal counts: offline or rate limited is not a refused key.
 * `keyId` changes when the key is replaced; "" = nothing to check.
 */
export function useKeyRefused(venue: string, keyId: string): boolean {
  const [refused, setRefused] = useState("");
  const id = keyId ? `${venue}:${keyId}` : "";
  useEffect(() => {
    if (!id) return;
    let alive = true;
    const read = () =>
      exchangeAccount(venue)
        .then(() => alive && setRefused(""))
        .catch((e: unknown) => {
          // The raw code: errorMessage() would hand back the translated sentence.
          const raw = typeof e === "string" ? e : e instanceof Error ? e.message : "";
          if (alive && raw.startsWith("binanceKeyRejected")) setRefused(id);
        });
    void read();
    window.addEventListener("focus", read);
    return () => {
      alive = false;
      window.removeEventListener("focus", read);
    };
  }, [id, venue]);
  return id !== "" && refused === id;
}
