import { useLayoutEffect, useRef, useState } from "react";
import { createMenuController, GlassMenu, GlassMenuContent, GlassMenuItem, GlassMenuTrigger } from "./kit.js";

export type MenuEntry = { label: string; isDelete?: boolean; run: () => void };
export type MenuState = {
  label: string;
  /** Where it grows from, in the window. */
  from: { left: number; top: number; size: number };
  byKeyboard: boolean;
  entries: MenuEntry[];
};

/** A menu that grows out of a place in the window and back into it. It is drawn until its glass is gone. */
export function Menu({ menu, onClose }: { menu: MenuState | null; onClose: () => void }) {
  const [shown, setShown] = useState(menu);
  const [controller] = useState(createMenuController);
  const list = useRef<HTMLDivElement>(null);
  const isOpen = menu !== null;
  if (menu && menu !== shown) setShown(menu);

  useLayoutEffect(() => {
    if (menu) controller.open({ focus: menu.byKeyboard ? "first" : "popup" });
    else if (shown) controller.close();
  }, [isOpen, menu?.from.left, menu?.from.top]);

  useLayoutEffect(() => {
    if (isOpen && !list.current?.contains(document.activeElement)) list.current?.focus({ preventScroll: true });
  }, [menu?.entries.map(({ label }) => label).join()]);

  useLayoutEffect(() => {
    if (!isOpen) return;
    window.addEventListener("resize", onClose);
    return () => window.removeEventListener("resize", onClose);
  }, [isOpen, onClose]);

  if (!shown) return null;
  const { left, top, size } = shown.from;
  return (
    <GlassMenu
      controller={controller}
      onOpenChange={(isNowOpen) => !isNowOpen && onClose()}
      onOpenChangeComplete={(isNowOpen) => !isNowOpen && setShown(null)}
    >
      <GlassMenuTrigger
        className="glass-menu-root"
        style={{ left, top, width: size, height: size }}
        tabIndex={-1}
        aria-hidden
        aria-label={shown.label}
      />
      <GlassMenuContent
        ref={list}
        className="glass-menu"
        aria-label={shown.label}
        finalFocus="none"
        onKeyDown={(event) => {
          if (event.key !== "Tab") return;
          // Or the same key moves on from what gets focus back.
          event.preventDefault();
          onClose();
        }}
      >
        {shown.entries.map(({ label, isDelete, run }) => (
          <GlassMenuItem key={label} className={isDelete ? "is-delete" : ""} onSelect={run}>
            {label}
          </GlassMenuItem>
        ))}
      </GlassMenuContent>
    </GlassMenu>
  );
}
