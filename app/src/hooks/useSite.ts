import type { PreparedPicture } from "@islnd/ui";
import { useCallback, useEffect, useRef, useState } from "react";
import { cancelLookUp, lookUpSite, type Failure } from "../bindings";
import { readyPicture } from "../icon/pictures";

type Found = {
  name: string | null;
  icon: PreparedPicture | null;
  failure: Failure | null;
  isUnreached: boolean;
};
type Looked = Partial<Found> & { address: string; isLooking: boolean };

/** Asks one site at a time for its name and icon. Only the last question counts. */
export function useSite() {
  const [looked, setLooked] = useState<Looked | null>(null);
  const question = useRef(0);
  const isLooking = useRef(false);

  const stop = useCallback(() => {
    if (!isLooking.current) return;
    isLooking.current = false;
    question.current += 1;
    setLooked((before) => before && { ...before, isLooking: false });
    cancelLookUp().catch(() => undefined);
  }, []);

  const look = useCallback(async (address: string) => {
    const asked = ++question.current;
    isLooking.current = true;
    setLooked({ address, isLooking: true });
    const found = await ask(address);
    if (asked !== question.current) return;
    isLooking.current = false;
    setLooked({ address, isLooking: false, ...found });
  }, []);

  /** A question from before was given up for a later one, so only an answer can come back. */
  const goBack = useCallback(
    (before: Looked | null) => {
      stop();
      setLooked(before?.isLooking ? null : before);
    },
    [stop],
  );

  useEffect(() => stop, [stop]);
  return { looked, look, stop, goBack, isAsking: () => isLooking.current };
}

export type SiteLook = ReturnType<typeof useSite>;

async function ask(address: string): Promise<Found> {
  try {
    const { name, icon, answered } = await lookUpSite(address);
    // Without an icon that can be drawn, the site simply has none.
    const picture = icon && (await readyPicture(async () => icon.dataUrl).catch(() => null));
    return { name, icon: picture, failure: null, isUnreached: !answered };
  } catch (error) {
    const failure = error as Failure;
    const refused = failure.code === "address_invalid" ? failure : null;
    return { name: null, icon: null, failure: refused, isUnreached: false };
  }
}
