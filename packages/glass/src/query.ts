import { useSyncExternalStore } from "react";

export const still = "(prefers-reduced-motion: reduce)";
export const solid = "(prefers-reduced-transparency: reduce), (prefers-contrast: more)";

/** Whether a media query matches, also when that changes. */
export const useQuery = (query: string) =>
  useSyncExternalStore(
    (listener) => {
      const list = matchMedia(query);
      list.addEventListener("change", listener);
      return () => list.removeEventListener("change", listener);
    },
    () => matchMedia(query).matches,
    () => false,
  );
