import { useEffect } from "react";
import { onSettingsWanted, takeWantedSettings } from "../bindings";

/** Runs with the ID of an app that asks for its settings, from its own menu bar. */
export function useWantedSettings(run: (id: string) => void) {
  useEffect(() => {
    const look = async () => {
      // Without an answer, islnd is at least in front.
      const id = await takeWantedSettings().catch(() => null);
      if (id !== null) run(id);
    };
    const listening = onSettingsWanted(() => void look()).catch(() => () => undefined);
    void listening.then(look);
    return () => void listening.then((stop) => stop());
  }, [run]);
}
