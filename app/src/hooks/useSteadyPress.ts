import { useLayoutEffect, useRef, type MouseEvent } from "react";

const settleTime = 500;

/**
 * Tells a press meant for what a button does now from one meant for what it did, or what was in its
 * place, a moment ago.
 */
export function useSteadyPress(meaning: string, isNew = false) {
  const last = useRef({ meaning, changedAt: -Infinity });
  useLayoutEffect(() => {
    if (isNew) last.current.changedAt = performance.now();
  }, []);
  useLayoutEffect(() => {
    if (last.current.meaning !== meaning) last.current = { meaning, changedAt: performance.now() };
  }, [meaning]);
  return ({ detail }: MouseEvent) => detail <= 1 && performance.now() - last.current.changedAt >= settleTime;
}
