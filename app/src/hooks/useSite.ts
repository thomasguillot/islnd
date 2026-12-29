import type { PreparedPicture } from "@islnd/ui";
import { useCallback, useEffect, useRef, useState } from "react";
import { cancelLookUp, lookUpSite, type Failure } from "../bindings";
import { readyPicture } from "../icon/pictures";

type Found = { name: string | null; icon: PreparedPicture | null; failure: Failure | null };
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

  useEffect(() => stop, [stop]);
  return { looked, look, stop };
}

export type SiteLook = ReturnType<typeof useSite>;

async function ask(address: string): Promise<Found> {
  try {
    const { name, icon } = await lookUpSite(address);
    // Without an icon that can be drawn, the site simply has none.
    const picture = icon && (await readyPicture(async () => icon.dataUrl).catch(() => null));
    return { name, icon: picture, failure: null };
  } catch (error) {
    const failure = error as Failure;
    return { name: null, icon: null, failure: failure.code === "address_invalid" ? failure : null };
  }
}
