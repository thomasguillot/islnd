import { useRef, useState } from "react";
import { firstChoice, iconFor } from "../icon/choice";
import type { AppDraft } from "./useAppDraft";

/** The draft of an app for as long as its icon is being picked, which the app's own draft doesn't see. */
export function useIconDraft(appDraft: AppDraft) {
  const { sources, site } = appDraft;
  const [picked, setPicked] = useState(appDraft.picked);
  const asked = useRef<{ before: typeof site.looked } | null>(null);
  const choice = picked ?? firstChoice(sources);

  const look = (address: string) => {
    asked.current ??= { before: site.looked };
    return site.look(address);
  };
  const draft: AppDraft = {
    ...appDraft,
    picked,
    choice,
    icon: iconFor(choice, sources),
    pickIcon: setPicked,
    site: { ...site, look },
  };
  /** Takes back what the site was asked for here, which the app's own draft does see. */
  const forget = () => {
    if (asked.current) site.goBack(asked.current.before);
  };
  return { draft, forget };
}
