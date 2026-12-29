import { useRef, useState, type MouseEvent } from "react";
import { quitApp, type Failure } from "../bindings";
import { inTurn } from "../turns";
import { useSlow } from "./useSlow";
import { useSteadyPress } from "./useSteadyPress";

type Options = {
  id: string;
  /** Whether the app is open as far as the page knows. It may turn out to be when the change is refused. */
  isOpen: boolean;
  change: () => Promise<void>;
};

/** Runs one change to an app at a time, and quits the app first when it is open. */
export function useWork({ id, isOpen, change }: Options) {
  const [isBusy, setBusy] = useState(false);
  const [failure, setFailure] = useState<Failure | null>(null);
  const running = useRef(false);
  const isSlow = useSlow(isBusy);
  const mustQuit = isOpen || failure?.code === "app_open" || failure?.code === "still_open";
  const isMeant = useSteadyPress(mustQuit);

  async function run() {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    try {
      if (mustQuit) await quitApp(id);
      await inTurn(id, change);
    } catch (error) {
      setFailure(error as Failure);
    } finally {
      running.current = false;
      setBusy(false);
    }
  }

  return {
    press: (event: MouseEvent) => void (isMeant(event) && run()),
    isBusy,
    isSlow,
    mustQuit,
    failure: isBusy ? null : failure,
    forgetFailure: () => setFailure(null),
  };
}

export type Work = ReturnType<typeof useWork>;
