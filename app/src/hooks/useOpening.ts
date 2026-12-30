import { useCallback, useEffect, useRef, useState } from "react";
import { openApp, type App, type Failure } from "../bindings";
import { keepsFromOpening } from "../problems";
import { pause, saySoAfter, shortest } from "../timing";

export type Opening = { step: "started" | "slow" } | { step: "failed"; failure: Failure };

export function useOpening(apps: App[] | undefined, refresh: () => Promise<void>) {
  const [openings, setOpenings] = useState<Record<string, Opening>>({});
  const busy = useRef(new Set<string>());

  const forget = useCallback((id: string) => {
    setOpenings(({ [id]: _, ...others }) => others);
  }, []);

  // A problem explains the failure better, and once it is repaired the failure is out of date.
  useEffect(() => {
    for (const app of apps ?? []) {
      if (openings[app.id]?.step === "failed" && keepsFromOpening(app)) forget(app.id);
    }
  }, [apps, openings, forget]);

  const open = useCallback(
    async (id: string) => {
      if (busy.current.has(id)) return;
      busy.current.add(id);
      const set = (opening: Opening) => setOpenings((others) => ({ ...others, [id]: opening }));
      set({ step: "started" });
      const timer = setTimeout(() => set({ step: "slow" }), saySoAfter);
      const shown = pause(shortest);
      try {
        await openApp(id);
        await shown;
        forget(id);
      } catch (error) {
        await Promise.all([shown, refresh()]);
        set({ step: "failed", failure: error as Failure });
      } finally {
        clearTimeout(timer);
        busy.current.delete(id);
      }
    },
    [forget, refresh],
  );

  return { openings, open, forget };
}
