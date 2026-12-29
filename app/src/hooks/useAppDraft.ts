import { type Preset } from "@islnd/ui";
import { useMemo, useState } from "react";
import { hostOf, isSameAddress, presetAt, readAddress, shorten } from "../address";
import type { App, Draft, IconSet } from "../bindings";
import { firstChoice, iconFor, keptIcon, type IconChoice, type IconSources } from "../icon/choice";
import { toDraft } from "../icon/draw";
import { useDetails } from "./useDetails";
import { useSite } from "./useSite";

type Edits = { name?: string; address?: string; toolbar?: boolean; tabs?: boolean };

const newToken = () =>
  [...crypto.getRandomValues(new Uint8Array(16))].map((byte) => byte.toString(16).padStart(2, "0")).join("");

/**
 * An app as the sheet has it. Only what the person touched is stored, everything else follows from
 * the app, the preset or the site. So an answer that comes late can't replace what was typed.
 */
export function useAppDraft(app: App | null, start: Preset | null, iconSet: IconSet) {
  const [edits, setEdits] = useState<Edits>({});
  const [picked, setPicked] = useState<IconChoice | null>(null);
  const [token] = useState(newToken);
  const site = useSite();
  const about = useDetails(app?.id);

  const before = {
    address: shorten(app?.url ?? start?.url ?? ""),
    toolbar: app?.toolbar ?? true,
    tabs: app?.tabs ?? true,
  };
  const { address, toolbar, tabs } = { ...before, ...edits };
  const host = hostOf(address);
  const looked = site.looked && isSameAddress(site.looked.address, address) ? site.looked : null;
  const preset = app ? null : presetAt(address);
  const isLate = !preset && (!looked || looked.isLooking);
  const found = app?.name ?? preset?.name ?? looked?.name ?? (isLate ? "" : host);
  const name = edits.name ?? found;
  const finalName = name.trim() || host;

  const { preset: keptPreset = null, iconDesign = null } = about.details ?? {};
  const appIcon = app?.icon ?? null;
  const kept = useMemo(
    () => (app ? keptIcon(appIcon, keptPreset, iconDesign, app.name ?? "") : null),
    [app?.id, app?.name, appIcon, keptPreset, iconDesign],
  );
  const sources: IconSources = { kept, preset, site: looked?.icon ?? null, name, host };
  const choice = picked ?? firstChoice(sources);
  const icon = iconFor(choice, sources);

  const changesLooks = app !== null && (finalName !== app.name || icon.from !== "kept");
  const changesRest = !isSameAddress(address, before.address) || toolbar !== before.toolbar || tabs !== before.tabs;
  const touchesNew = app === null && (edits.name !== undefined || picked !== null);

  return {
    name,
    address,
    host,
    toolbar,
    tabs,
    sources,
    choice,
    /** Null for as long as the icon is the one that was found. */
    picked,
    icon,
    iconSet,
    site,
    looked,
    about,
    /** A new name or icon, which an app can only get while it is closed. */
    changesLooks,
    hasChanges: changesLooks || changesRest || touchesNew,
    edit: (more: Edits) => setEdits((all) => ({ ...all, ...more })),
    pickIcon: setPicked,
    /** Asks a new site for its name and icon, unless both are known. */
    lookUp(at: string) {
      const isKnown = presetAt(at) || (site.looked && isSameAddress(site.looked.address, at));
      if (!app && !isKnown && readAddress(at)) void site.look(at);
    },
    async toSend(): Promise<Draft> {
      return {
        token,
        name: finalName,
        url: address,
        ...(await toDraft(icon, iconSet)),
        toolbar,
        tabs,
        notifications: app?.notifications ?? false,
        unreadCount: app?.unreadCount ?? false,
      };
    },
  };
}

export type AppDraft = ReturnType<typeof useAppDraft>;
