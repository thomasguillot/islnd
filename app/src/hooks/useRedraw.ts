import { useEffect, useRef } from "react";
import { appDetails, changeApp, type IconSet, type Library } from "../bindings";
import { drawnFor, readDesign, type Design } from "../icon/design";
import { drawnIcon } from "../icon/draw";
import { inTurn } from "../turns";

const marker = "icons-drawn-for";

async function specOf(design: Design | null) {
  if (design?.kind === "letter") return { kind: design.kind, letter: design.letter, color: design.color };
  if (design?.kind !== "symbol") return null;
  const { findSymbol } = await import("@islnd/ui/symbols");
  const symbol = findSymbol(design.name);
  return symbol ? { kind: design.kind, path: symbol.path, color: design.color } : null;
}

/** Says whether the icon was drawn again. */
async function redraw(id: string, set: IconSet): Promise<boolean> {
  const { app, iconDesign } = await appDetails(id);
  const design = readDesign(iconDesign, app.name ?? "");
  const spec = drawnFor(iconDesign) === set ? null : await specOf(design);
  if (!spec || !design || app.name === null || app.url === null) return false;
  const { name, url, toolbar, tabs, notifications, unreadCount, rejectCookies } = app;
  const icon = await drawnIcon(spec, design, set);
  const switches = { toolbar, tabs, notifications, unreadCount, blocking: null, rejectCookies };
  await changeApp(id, { token: id, name, url, ...switches, ...icon });
  return true;
}

/**
 * After macOS was updated, icons may have to be drawn in the other set. That happens once, quietly.
 * Apps that are open, need repair or fail are tried again the next time islnd starts.
 */
export function useRedraw(library: Library | null, refresh: () => Promise<void>) {
  const hasStarted = useRef(false);

  useEffect(() => {
    if (!library || hasStarted.current) return;
    hasStarted.current = true;
    const { apps, iconSet } = library;
    if (localStorage.getItem(marker) === iconSet) return;
    void (async () => {
      let isComplete = true;
      let hasChanged = false;
      for (const { id, status, open } of apps) {
        if (status === "damaged" || status === "unknown") continue;
        try {
          if (open || status !== "ok") isComplete = false;
          else hasChanged = (await inTurn(id, () => redraw(id, iconSet))) || hasChanged;
        } catch {
          isComplete = false;
        }
      }
      if (isComplete) localStorage.setItem(marker, iconSet);
      if (hasChanged) await refresh();
    })();
  }, [library, refresh]);
}
