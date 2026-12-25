import { useCallback, useState, type ReactNode } from "react";

/**
 * A button whose action can fail with nothing else to show for it (a link or
 * a folder that did not open, a setting that was not saved): the failure is
 * said next to the button, in the caller's words, until the next press.
 *
 *   const link = useAction();
 *   <Button onClick={() => link.run(() => openHelpLink("support"), t("states.linkFailed"))}>…</Button>
 *   {link.error}
 */
export function useAction(): { run: (call: () => Promise<unknown>, failed: string | ((e: unknown) => string)) => void; error: ReactNode } {
  const [text, setText] = useState<string | null>(null);
  const run = useCallback((call: () => Promise<unknown>, failed: string | ((e: unknown) => string)) => {
    setText(null);
    void (async () => {
      try {
        await call();
      } catch (e) {
        setText(typeof failed === "string" ? failed : failed(e));
      }
    })();
  }, []);
  return {
    run,
    error: text ? (
      <p className="ae-error" role="alert">
        {text}
      </p>
    ) : null,
  };
}
