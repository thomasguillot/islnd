import { useCallback, useLayoutEffect, useRef } from "react";

/** Gives focus back once nothing covers the grid: to where it was, or to the icon that took its place. */
export function useFocusReturn(isCovered: boolean) {
  const from = useRef<{ element: HTMLElement; index: number } | null>(null);

  const remember = useCallback((element: HTMLElement) => {
    const item = element.closest("li");
    from.current = { element, index: item ? [...item.parentElement!.children].indexOf(item) : 0 };
  }, []);

  useLayoutEffect(() => {
    if (isCovered || !from.current) return;
    const { element, index } = from.current;
    from.current = null;
    if (element.isConnected) return element.focus();
    const items = document.querySelectorAll<HTMLElement>(".grid > li");
    items[Math.min(index, items.length - 1)]?.querySelector("button")?.focus();
  }, [isCovered]);

  return remember;
}
