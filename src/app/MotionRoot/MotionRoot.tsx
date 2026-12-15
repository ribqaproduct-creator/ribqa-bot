import { useEffect, type ReactNode } from "react";
import { MotionConfig, MotionGlobalConfig } from "framer-motion";
import { useMotion } from "@/lib/motionHooks";
import { motionStore } from "@/lib/motionPolicy";

/**
 * Applies the motion level everywhere: `data-motion` on <html> for CSS, and
 * framer-motion's own switches. Full follows the OS ("user"); Reduced keeps
 * opacity fades but drops transforms and layout ("always"); Off skips every
 * framer animation to its end state.
 */
export function MotionRoot({ children }: { children: ReactNode }) {
  const { level } = useMotion();
  useEffect(() => {
    motionStore.syncDocument();
    MotionGlobalConfig.skipAnimations = level === "off";
  }, [level]);
  return <MotionConfig reducedMotion={level === "full" ? "user" : "always"}>{children}</MotionConfig>;
}
