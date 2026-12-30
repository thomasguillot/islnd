import { useEffect, useRef, useState } from "react";
import { longestWait } from "../timing";
import type { SiteLook } from "./useSite";

/** Holds something up until the site has answered, for a short time at most. */
export function useAnswer({ looked, isAsking }: SiteLook) {
  const [isWaiting, setWaiting] = useState(false);
  const finish = useRef<((goesOn: boolean) => void) | null>(null);

  useEffect(() => {
    if (!looked?.isLooking) finish.current?.(true);
  }, [looked]);
  useEffect(() => () => finish.current?.(false), []);

  return {
    isWaiting,
    /** Says whether to go on. */
    wait(): Promise<boolean> {
      if (!looked?.isLooking && !isAsking()) return Promise.resolve(true);
      return new Promise((resolve) => {
        const timer = setTimeout(() => finish.current?.(true), longestWait);
        finish.current = (goesOn) => {
          clearTimeout(timer);
          finish.current = null;
          setWaiting(false);
          resolve(goesOn);
        };
        setWaiting(true);
      });
    },
    callOff: () => finish.current?.(false),
  };
}

export type Answer = ReturnType<typeof useAnswer>;
