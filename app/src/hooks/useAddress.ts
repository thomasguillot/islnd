import { useState } from "react";
import { readAddress } from "../address";
import type { AppDraft } from "./useAppDraft";

/** Whether the address of a new app is still being typed. Its site is only asked once it isn't. */
export function useAddress({ address, edit, lookUp }: AppDraft) {
  const [settled, setSettled] = useState({ address, returns: 0 });
  const [refused, setRefused] = useState<string | null>(null);
  const isAddress = readAddress(address) !== null;

  return {
    isAddress,
    isRefused: refused === address,
    isSettled: isAddress && settled.address === address,
    /** How often it was settled with Return, which may still be down or be pressed again. */
    returns: settled.returns,
    refuse: () => setRefused(address),
    settle(at = address, how: "return" | "other" = "other") {
      if (!readAddress(at)) return;
      if (at !== address) edit({ address: at });
      lookUp(at);
      setSettled(({ returns }) => ({ address: at, returns: how === "return" ? returns + 1 : returns }));
    },
  };
}

export type Address = ReturnType<typeof useAddress>;
