import { useCallback, useEffect, useRef, useState } from "react";
import { listApps, onAppsRefreshed, type Failure, type Library } from "../bindings";

export function useLibrary() {
  const [library, setLibrary] = useState<Library | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const newest = useRef<Promise<void> | null>(null);

  /** Ends when what is shown is up to date, also when a newer request took over. */
  const refresh = useCallback((): Promise<void> => {
    const run = async (): Promise<void> => {
      const found = await listApps().catch((error: Failure) => ({ error }));
      if (newest.current !== request) return newest.current ?? undefined;
      if ("error" in found) return setFailure(found.error);
      setLibrary(found);
      setFailure(null);
    };
    const request: Promise<void> = run();
    newest.current = request;
    return request;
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
