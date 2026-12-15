import { useCountTo } from "@/lib/motionHooks";

interface AnimatedNumberProps {
  value: number;
  /** Renders the (possibly mid-count) number to a display string. */
  format: (n: number) => string;
}

/**
 * A figure that counts to its new value when it changes (a fill, a closed
 * cycle): 450 ms, --ease-out. Pair with `tabular-nums` on the parent so
 * digits do not jitter. With motion Reduced or Off, under the OS reduce
 * setting, or while the window is hidden, the new value shows at once.
 */
export function AnimatedNumber({ value, format }: AnimatedNumberProps) {
  return <>{format(useCountTo(value))}</>;
}
