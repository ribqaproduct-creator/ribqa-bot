import { WORDMARK_PATH, WORDMARK_VIEWBOX } from "./wordmarkPath";
import "./Wordmark.css";

interface WordmarkProps {
  /** Rendered height in CSS px; the width follows the glyphs (about 2.57 x). */
  height?: number;
}

/**
 * The in-app brand wordmark: "ribqa" in lowercase, outlined, so it renders the
 * same without the font. Sits next to <LensMark>, which keeps its own running
 * and signature motion. The product name ("ribqa bot") is unchanged
 * everywhere else: window title, installer, locale sentences.
 */
export function Wordmark({ height = 12 }: WordmarkProps) {
  const [, , w, h] = WORDMARK_VIEWBOX.split(" ").map(Number);
  return (
    <svg
      className="ae-wordmark"
      role="img"
      aria-label="ribqa"
      viewBox={WORDMARK_VIEWBOX}
      height={height}
      width={+((height * w) / h).toFixed(2)}
    >
      <path d={WORDMARK_PATH} />
    </svg>
  );
}
