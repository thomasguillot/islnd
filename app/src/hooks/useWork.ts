import { useEffect, useRef, useState } from "react";
import { quitApp, type Failure } from "../bindings";

const saySoAfter = 1000;

/** Runs one change to an app at a time. Once the app turns out to be open, the next try quits it first. */
export function useWork(id: string, change: () => Promise<void>) {
  const [isBusy, setBusy] = useState(false);
  const [isSlow, setSlow] = useState(false);
  const [failure, setFailure] = useState<Failure | null>(null);
  const running = useRef(false);
  const mustQuit = failure?.code === "app_open" || failure?.code === "still_open";

  useEffect(() => {
    if (!isBusy) return;
    const timer = setTimeout(() => setSlow(true), saySoAfter);
    return () => {
      clearTimeout(timer);
      setSlow(false);
    };
  }, [isBusy]);

  async function run() {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    try {
      if (mustQuit) await quitApp(id);
      await change();
    } catch (error) {
      setFailure(error as Failure);
    } finally {
      running.current = false;
      setBusy(false);
    }
  }

  return { run, isBusy, isSlow, mustQuit, failure: isBusy ? null : failure };
}
