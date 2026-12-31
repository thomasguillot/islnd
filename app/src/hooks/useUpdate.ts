import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import {
  cancelUpdate,
  downloadUpdate,
  installUpdate,
  lookForUpdate,
  onUpdateProgress,
  onUpdateWanted,
  skipUpdate,
  type Failure,
  type NewVersion,
  type UpdateProgress,
} from "../bindings";
import { lookAfter, pause, shortest } from "../timing";

/** A newer version, and the one that is running. */
export type Found = NewVersion & { current: string };

export type UpdateState =
  | { step: "checking" }
  | { step: "current"; current: string }
  | { step: "notChecked"; failure: Failure }
  | { step: "available"; found: Found }
  | { step: "downloading"; found: Found; progress: UpdateProgress | null }
  /** `isUnsaved`: installing was refused, as a sheet below holds changes. */
  | { step: "ready"; found: Found; isUnsaved?: boolean }
  | { step: "installing"; found: Found }
  | { step: "failed"; found: Found; failure: Failure; tried: "download" | "install" };

/** islnd isn't where it was any more. There is nothing to try again, and where it is has to stay known. */
export const wasMoved = (state: UpdateState | null) => state?.step === "failed" && state.failure.code === "update_not_restored";

type Options = {
  /** Nothing covers the grid, so an update that islnd found by itself can be shown. */
  isFree: boolean;
  /** Whether a sheet has changes that would be lost. */
  holds: RefObject<boolean>;
  /** Opens or closes the sheet. */
  show: (isShown: boolean) => void;
};

export function useUpdate({ isFree, holds, show }: Options) {
  const [state, setState] = useState<UpdateState | null>(null);
  /** Found by islnd itself, and not shown yet. */
  const [isWaiting, setWaiting] = useState(false);
  const latest = useRef<UpdateState | null>(null);
  // An answer to anything but the last request comes too late.
  const turn = useRef(0);

  const go = useCallback((next: UpdateState | null) => {
    latest.current = next;
    setState(next);
  }, []);

  const leave = useCallback(() => {
    turn.current += 1;
    go(null);
    show(false);
  }, [go, show]);

  const ask = useCallback(async () => {
    const own = (turn.current += 1);
    go({ step: "checking" });
    setWaiting(false);
    show(true);
    const shown = pause(shortest);
    try {
      const { current, update } = await lookForUpdate(true);
      await shown;
      if (own !== turn.current) return;
      go(update ? { step: "available", found: { ...update, current } } : { step: "current", current });
    } catch (failure) {
      await shown;
      if (own === turn.current) go({ step: "notChecked", failure: failure as Failure });
    }
  }, [go, show]);

  useEffect(() => {
    let timer = 0;
    const look = async () => {
      if (latest.current) return;
      const own = (turn.current += 1);
      // Nobody asked, so nobody is told that it failed.
      const answer = await lookForUpdate(false).catch(() => null);
      if (own !== turn.current) return;
      if (typeof answer?.retryIn === "number") timer = window.setTimeout(look, answer.retryIn * 1000 + lookAfter);
      if (!answer?.update) return;
      go({ step: "available", found: { ...answer.update, current: answer.current } });
      setWaiting(true);
    };
    timer = window.setTimeout(look, lookAfter);
    return () => clearTimeout(timer);
  }, [go]);

  useEffect(() => {
    if (!isWaiting || !isFree) return;
    setWaiting(false);
    show(true);
  }, [isWaiting, isFree, show]);

  useEffect(() => {
    const listening = onUpdateWanted(() => {
      const step = latest.current?.step;
      const isUnderWay = step === "downloading" || step === "ready" || step === "installing";
      if (isUnderWay || wasMoved(latest.current)) show(true);
      else void ask();
    }).catch(() => () => undefined);
    return () => void listening.then((stop) => stop());
  }, [ask, show]);

  useEffect(() => {
    const listening = onUpdateProgress((progress) => {
      if (latest.current?.step === "downloading") go({ ...latest.current, progress });
    }).catch(() => () => undefined);
    return () => void listening.then((stop) => stop());
  }, [go]);

  async function download(found: Found) {
    const own = (turn.current += 1);
    go({ step: "downloading", found, progress: null });
    try {
      await downloadUpdate();
      if (own === turn.current) go({ step: "ready", found });
    } catch (failure) {
      if (own === turn.current) go({ step: "failed", found, failure: failure as Failure, tried: "download" });
    }
  }

  function cancel(found: Found) {
    turn.current += 1;
    go({ step: "available", found });
    void cancelUpdate().catch(() => undefined);
  }

  async function install(found: Found) {
    if (holds.current) return go({ step: "ready", found, isUnsaved: true });
    go({ step: "installing", found });
    try {
      await installUpdate();
    } catch (failure) {
      go({ step: "failed", found, failure: failure as Failure, tried: "install" });
    }
  }

  function skip(found: Found) {
    // If it can't be saved, islnd only offers the version once more.
    void skipUpdate(found.version).catch(() => undefined);
    leave();
  }

  /** What is downloaded stays, for the next time someone asks. */
  function close() {
    if (state?.step === "installing") return;
    if (state?.step === "downloading") return cancel(state.found);
    if (wasMoved(state)) return show(false);
    const isDownloaded = state?.step === "ready" || (state?.step === "failed" && state.tried === "install");
    if (!isDownloaded) return leave();
    go({ step: "ready", found: state.found });
    show(false);
  }

  return { state, ask: () => void ask(), download, cancel, install, skip, close };
}

export type UpdateWork = ReturnType<typeof useUpdate>;
