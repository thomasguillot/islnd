import { type Preset } from "@islnd/ui";
import { useMemo, useState } from "react";
import { hostOf, isSameAddress, presetAt, readAddress, shorten, supportsAt } from "../address";
import type { App, Draft, IconSet } from "../bindings";
import { firstChoice, iconFor, keptIcon, type IconChoice, type IconSources } from "../icon/choice";
import { toDraft } from "../icon/draw";
import { useDetails } from "./useDetails";
import { useSite } from "./useSite";

type Feature = "notifications" | "unreadCount";
type Switches = { toolbar: boolean; tabs: boolean; blocking: boolean; rejectCookies: boolean } & Record<Feature, boolean>;
type Edits = Partial<Switches & { name: string; address: string }>;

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
    blocking: app?.blocking ?? true,
    rejectCookies: app?.rejectCookies ?? true,
    notifications: app?.notifications ?? false,
    unreadCount: app?.unreadCount ?? false,
  };
  const wanted = { ...before, ...edits };
  const { address, toolbar, tabs, blocking, rejectCookies } = wanted;
  const supports = supportsAt(address);
  const isSameSite = readAddress(address)?.hostname === readAddress(app?.url ?? "")?.hostname;
  /** A feature that is already on can always be turned off. */
  const works = (feature: Feature) =>
    Boolean(supports[feature] || app?.[feature] || (isSameSite && app?.detected[feature]));
  const notifications = works("notifications") && wanted.notifications;
  const unreadCount = works("unreadCount") && wanted.unreadCount;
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

  const isPending = app === null && isLate;

  const changesLooks = app !== null && (finalName !== app.name || icon.from !== "kept");
  const switches: Switches = { toolbar, tabs, blocking, rejectCookies, notifications, unreadCount };
  const changesRest =
    !isSameAddress(address, before.address) ||
    Object.entries(switches).some(([key, isOn]) => isOn !== before[key as keyof Switches]);
  const touchesNew = app === null && (edits.name !== undefined || picked !== null);

  return {
    name,
    address,
    /** What the name is when the field is empty, once the site is known. */
    standIn: app || preset || looked ? host : "",
    host,
    ...switches,
    works,
    sources,
    choice,
    /** The site of a new app hasn't said yet what its name and icon are. */
    isPending,
    /** Something that is still to come from the site would be used. */
    needsSite: app === null && !preset && (edits.name === undefined || choice.kind === "site"),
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
    edit: (more: Edits) =>
      setEdits((all) => {
        const next = { ...all, ...more };
        // What is as stored again follows the app from here on.
        for (const key of Object.keys(more) as (keyof typeof before)[]) {
          if (next[key] === before[key]) delete next[key];
        }
        return next;
      }),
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
        ...switches,
        blocking: blocking === before.blocking ? null : blocking,
      };
    },
  };
}

export type AppDraft = ReturnType<typeof useAppDraft>;
