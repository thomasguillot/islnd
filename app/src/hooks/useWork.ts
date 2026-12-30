import { useRef, useState, type MouseEvent } from "react";
import { quitApp, type Failure } from "../bindings";
import { inTurn } from "../turns";
import { useSlow } from "./useSlow";
import { useSteadyPress } from "./useSteadyPress";

type Options = {
  id: string;
  /** Whether the app is open as far as the page knows. It may turn out to be when the change is refused. */
  isOpen: boolean;
  /** Whether the app is running at all, also when this change doesn't need it to quit. */
  isRunning?: boolean;
  /** Set where a press may still be meant for what was there before: the step, when it matters. */
  step?: string;
  /** Told whether the app was quit for it, also when that was for an earlier try. */
  change: (hasQuit: boolean) => Promise<void>;
};

/** Runs one change to an app at a time, and quits the app first when it is open. */
export function useWork({ id, isOpen, isRunning = isOpen, step, change }: Options) {
  const [isBusy, setBusy] = useState(false);
  const [failure, setFailure] = useState<Failure | null>(null);
  const running = useRef(false);
  // It was asked to quit for this change, and then did. Opening it by hand starts that over.
  const [quit, setQuit] = useState<"no" | "asked" | "done">("no");
  const [wasRunning, setWasRunning] = useState(isRunning);
  // It may quit later, once a page of its own has been answered.
  if (wasRunning !== isRunning) {
    setWasRunning(isRunning);
    if (!isRunning && failure?.code === "still_open") setFailure(null);
    if (isRunning) setQuit("no");
    else if (quit === "asked") setQuit("done");
  }
  const isSlow = useSlow(isBusy);
  const mustQuit = isOpen || failure?.code === "app_open" || failure?.code === "still_open";
  const isMeant = useSteadyPress(`${step} ${mustQuit}`, step !== undefined);

  async function run() {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    try {
      if (mustQuit) {
        setQuit("asked");
        await quitApp(id);
        setQuit("done");
      }
      await inTurn(id, () => change(quit === "done" || mustQuit));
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
    hasQuit: quit === "done",
    failure: isBusy ? null : failure,
    forgetFailure: () => setFailure(null),
  };
}

export type Work = ReturnType<typeof useWork>;
