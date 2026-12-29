import { useCallback, useEffect, useRef, useState } from "react";
import { listApps, onAppsRefreshed, type Failure, type Library } from "../bindings";

export function useLibrary() {
  const [library, setLibrary] = useState<Library | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const latest = useRef(0);

  const refresh = useCallback(async () => {
    const request = ++latest.current;
    try {
      const found = await listApps();
      if (request !== latest.current) return;
      setLibrary(found);
      setFailure(null);
    } catch (error) {
      if (request === latest.current) setFailure(error as Failure);
    }
  }, []);

  const remove = useCallback((id: string) => {
    setLibrary((before) => before && { ...before, apps: before.apps.filter((app) => app.id !== id) });
  }, []);

  useEffect(() => {
    let isGone = false;
    let stopListening: (() => void) | undefined;
    const again = () => void refresh();
    void (async () => {
      try {
        const stop = await onAppsRefreshed(again);
        if (isGone) stop();
        else stopListening = stop;
      } catch {
        // The apps can still be shown without hearing about updates.
      }
      if (!isGone) again();
    })();
    window.addEventListener("focus", again);
    return () => {
      isGone = true;
      stopListening?.();
      window.removeEventListener("focus", again);
    };
  }, [refresh]);

  return { library, failure, refresh, remove };
}
