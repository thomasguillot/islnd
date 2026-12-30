import { useEffect } from "react";
import { onHelpWanted } from "../bindings";

/** Runs when islnd Help is chosen in the menu bar. */
export function useHelpMenu(run: () => void) {
  useEffect(() => {
    // Without it, there is still the button in the title bar.
    const listening = onHelpWanted(run).catch(() => () => undefined);
    return () => void listening.then((stop) => stop());
  }, [run]);
}
