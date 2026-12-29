import { useCallback, useRef, useState } from "react";
import { openApp, type Failure } from "../bindings";

const saySoAfter = 1000;
const shortest = 250;

export type Opening = { step: "started" | "slow" } | { step: "failed"; failure: Failure };

export function useOpening(refresh: () => Promise<void>) {
  const [openings, setOpenings] = useState<Record<string, Opening>>({});
  const busy = useRef(new Set<string>());

  const forget = useCallback((id: string) => {
    setOpenings(({ [id]: _, ...others }) => others);
  }, []);

  const open = useCallback(
    async (id: string) => {
      if (busy.current.has(id)) return;
      busy.current.add(id);
      const set = (opening: Opening) => setOpenings((others) => ({ ...others, [id]: opening }));
      set({ step: "started" });
      const timer = setTimeout(() => set({ step: "slow" }), saySoAfter);
      const pause = new Promise((resolve) => setTimeout(resolve, shortest));
      try {
        await openApp(id);
        await pause;
        forget(id);
      } catch (error) {
        await Promise.all([pause, refresh()]);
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
