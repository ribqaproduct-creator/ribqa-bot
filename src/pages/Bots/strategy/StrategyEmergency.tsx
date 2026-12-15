import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { Button } from "@/components/ui/Button/Button";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog/ConfirmDialog";
import { errorMessage } from "@/lib/ipc/bridge";
import { isActive, strategyCloseAll } from "@/lib/ipc/strategy/strategy";
import { strategyErrorText } from "@/lib/strategyText";
import { refusalText } from "@/lib/botControl";
import { useStrategyLive } from "./useStrategyLive";

/**
 * Risk page emergency row for DCA / Grid: pause every bot (no new cycles)
 * and close every open cycle at market (strategy_close_all). A bot on real
 * money has its Binance position closed by the mirror on the next pass.
 */
export function StrategyEmergency() {
  const { t } = useTranslation();
  const { strategy } = useDeskContext();
  const strategyLive = useStrategyLive().anyLive;
  // Pause all is one click (nothing closes); Close all keeps its typed CLOSE.
  const [dialog, setDialog] = useState<"close" | null>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const bots = strategy.bots ?? [];
  const active = bots.filter(isActive);
  const open = bots.filter((b) => b.openCycle !== null);

  const run = async (what: "pause" | "close") => {
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      if (what === "pause") {
        const errs = (await Promise.all(active.map((b) => strategy.act(b.id, "stop")))).filter((e): e is string => !!e);
        if (errs.length) setError(refusalText(t, errs[0]));
        else setResult(t("strategy.emergency.paused", { count: active.length }));
      } else {
        const r = await strategyCloseAll("manual");
        await strategy.refresh();
        setResult(t("strategy.emergency.closed", { closed: r.closed, unpriced: r.unpriced }));
      }
    } catch (e) {
      setError(strategyErrorText(t, errorMessage(e, "priceUnavailable")));
    } finally {
      setBusy(false);
      setDialog(null);
    }
  };

  return (
    <>
      <div className="ae-toolbar">
        <Button variant="secondary" size="sm" disabled={busy || active.length === 0} onClick={() => void run("pause")}>
          {t("strategy.emergency.pauseAll", { count: active.length })}
        </Button>
        <Button variant="secondary" size="sm" disabled={busy || open.length === 0} onClick={() => setDialog("close")}>
          {t("strategy.emergency.closeAll", { count: open.length })}
        </Button>
      </div>
      <p className="ae-muted" role="status" aria-live="polite">
        {result}
      </p>
      {error ? <p className="ae-error" role="alert">{error}</p> : null}
      <ConfirmDialog
        open={dialog !== null}
        title={t("strategy.emergency.closeAll", { count: open.length })}
        body={
          <>
            <p>{t("strategy.confirm.closeAll.body")}</p>
            {strategyLive ? <p className="ae-error">{t("positions.closeAllPaper.strategyLiveNote")}</p> : null}
          </>
        }
        live={strategyLive}
        word="CLOSE"
        confirmLabel={t("strategy.emergency.closeAll", { count: open.length })}
        danger
        busy={busy}
        onConfirm={() => void run("close")}
        onCancel={() => setDialog(null)}
      />
    </>
  );
}
