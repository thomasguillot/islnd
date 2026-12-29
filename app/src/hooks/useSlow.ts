import { useEffect, useState } from "react";
import { saySoAfter } from "../timing";

/** True once something has been going on for a second. */
export function useSlow(isBusy: boolean) {
  const [isSlow, setSlow] = useState(false);
  useEffect(() => {
    if (!isBusy) return;
    const timer = setTimeout(() => setSlow(true), saySoAfter);
    return () => {
      clearTimeout(timer);
      setSlow(false);
    };
  }, [isBusy]);
  return isSlow;
}
