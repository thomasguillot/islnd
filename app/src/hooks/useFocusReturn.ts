import { useCallback, useLayoutEffect, useRef } from "react";

type Goal = { element: HTMLElement; index: number } | { app: string; index: number };

const gridItems = () => [...document.querySelectorAll<HTMLElement>(".grid > li")];

/**
 * Gives focus back once nothing covers the grid: to where it was, or to the icon that took its
 * place. `sendTo` sends it to an app instead.
 */
export function useFocusReturn(isCovered: boolean) {
  const goal = useRef<Goal | null>(null);

  const remember = useCallback((element: HTMLElement) => {
    const item = element.closest("li");
    goal.current = { element, index: item ? [...item.parentElement!.children].indexOf(item) : 0 };
  }, []);

  /** For what can also open on top of something else, which then has said already where focus goes. */
  const rememberFocused = useCallback(() => {
    if (!goal.current) remember(document.activeElement as HTMLElement);
  }, [remember]);

  const sendTo = useCallback((app: string) => {
    goal.current = { app, index: Math.max(0, gridItems().findIndex((item) => item.dataset.app === app)) };
  }, []);

  useLayoutEffect(() => {
    const wanted = goal.current;
    if (isCovered || !wanted) return;
    goal.current = null;
    // WebKit ignores focus() right after a dialog that had focus was removed, until the page is laid out.
    void document.body.offsetWidth;
    if ("element" in wanted && wanted.element.isConnected) return wanted.element.focus();
    const items = gridItems();
    const sentTo = "app" in wanted ? items.find((one) => one.dataset.app === wanted.app) : undefined;
    const item = sentTo ?? items[Math.min(wanted.index, items.length - 1)];
    item?.querySelector("button")?.focus();
  }, [isCovered]);

  return { remember, rememberFocused, sendTo };
}
