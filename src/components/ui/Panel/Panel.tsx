import type { ReactNode } from "react";
import { InfoTip } from "@/components/ui/InfoTip/InfoTip";
import "./Panel.css";

interface PanelProps {
  title?: string;
  /** Right side of the title row (a count, a link, a small action). */
  aside?: ReactNode;
  /** Frame tone: "live" marks a zone whose actions place real orders. */
  tone?: "default" | "danger" | "live";
  className?: string;
  /** An in-page jump target: the section takes focus after the scroll (tabIndex -1). */
  id?: string;
  children: ReactNode;
}

/** A titled section of a page or side panel. */
export function Panel({ title, aside, tone = "default", className, id, children }: PanelProps) {
  return (
    <section id={id} tabIndex={id ? -1 : undefined} className={`ae-panel${className ? ` ${className}` : ""}`} data-tone={tone}>
      {title || aside ? (
        <header className="ae-panel__head">
          {title ? <h2 className="ae-panel__title">{title}</h2> : <span />}
          {aside}
        </header>
      ) : null}
      {children}
    </section>
  );
}

export interface Fact {
  label: string;
  value: ReactNode;
  tone?: "up" | "down" | "warn" | "danger" | "muted";
  /** What the figure means: an InfoTip after the label. */
  info?: ReactNode;
}

/**
 * A value is prose, not a figure, when it is a string of several words and
 * longer than a figure ever gets ("1,234,567.89 USDT", "8 Dec 2026, 14:05").
 * Prose drops below its label, left-aligned and full width; figures stay
 * right-aligned beside it.
 */
export const FACT_TEXT_MIN_CHARS = 32;
export function isTextFact(value: ReactNode): boolean {
  return typeof value === "string" && value.length >= FACT_TEXT_MIN_CHARS && /\s/.test(value.trim());
}

/** Label / value rows, for side-panel readouts. */
export function FactList({ rows }: { rows: Fact[] }) {
  return (
    <dl className="ae-facts">
      {rows.map((r) => {
        const text = isTextFact(r.value);
        return (
          <div key={r.label} className="ae-facts__row" data-layout={text ? "text" : undefined}>
            <dt>
              {r.label}
              {r.info ? <InfoTip label={r.label} content={r.info} size="sm" placement="left" align="center" /> : null}
            </dt>
            <dd className={text ? undefined : "tabular"} data-tone={r.tone}>
              {r.value}
            </dd>
          </div>
        );
      })}
    </dl>
  );
}
