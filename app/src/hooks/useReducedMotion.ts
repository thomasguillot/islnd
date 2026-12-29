import { useSyncExternalStore } from "react";

const query = () => window.matchMedia("(prefers-reduced-motion: reduce)");

function subscribe(run: () => void) {
  const setting = query();
  setting.addEventListener("change", run);
  return () => setting.removeEventListener("change", run);
}

export const useReducedMotion = () => useSyncExternalStore(subscribe, () => query().matches);
