import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export const commandNames = [
  "list_apps",
  "look_up_site",
  "cancel_look_up",
  "make_app",
  "change_app",
  "repair_app",
  "delete_app",
  "clear_app_data",
  "open_app",
  "quit_app",
  "open_notification_settings",
  "app_details",
  "choose_picture",
  "read_picture",
  "take_wanted_settings",
  "look_for_update",
  "download_update",
  "cancel_update",
  "install_update",
  "skip_update",
] as const;

export const errorCodes = [
  "name_invalid",
  "name_taken",
  "address_invalid",
  "invalid_request",
  "icon_invalid",
  "picture_unsupported",
  "picture_too_large",
  "design_invalid",
  "design_too_large",
  "app_open",
  "still_open",
  "app_not_found",
  "app_damaged",
  "app_newer",
  "app_broken",
  "app_unidentified",
  "busy",
  "changing",
  "template_missing",
  "build_failed",
  "open_failed",
  "not_saved",
  "not_renamed",
  "old_version_left",
  "files_left",
  "look_up_cancelled",
  "update_no_key",
  "update_check_failed",
  "update_needs_macos",
  "update_download_failed",
  "update_not_trusted",
  "update_cancelled",
  "update_no_place",
  "update_busy",
  "update_not_allowed",
  "update_not_installed",
  "update_not_restored",
  "file_error",
  "unexpected",
] as const;

export type CommandName = (typeof commandNames)[number];
export type ErrorCode = (typeof errorCodes)[number];

export interface Failure {
  code: ErrorCode;
  /** Technical, for a "Details" line. */
  detail: string | null;
}

export type IconSet = "default" | "classic";

export type DraftIcon =
  | "keep"
  | { preset: string }
  /** PNGs in base64 without a data: prefix, one for each size of the set. */
  | { set: IconSet; png: string[] };

export interface Draft {
  /** Made once for each sheet, so that pressing Make twice makes one app. */
  token: string;
  name: string;
  url: string;
  icon: DraftIcon;
  toolbar: boolean;
  tabs: boolean;
  notifications: boolean;
  unreadCount: boolean;
  /** Null unless the person changed it, as the app itself can turn it off. */
  blocking: boolean | null;
  rejectCookies: boolean;
  /** How a drawn icon was made, to draw it again later. 4 KB at most. */
  iconDesign: Record<string, unknown> | null;
}

/**
 * `missing` and `broken` can be repaired or deleted. `damaged` (its record can't be read) and
 * `unknown` (installed, without a record) can only be deleted. `newer` (its record is from a newer
 * islnd) can only be opened.
 */
export type Status = "ok" | "missing" | "broken" | "damaged" | "unknown" | "newer";

export interface App {
  id: string;
  /** Null when the app is damaged. */
  name: string | null;
  /** Null when the app is damaged or unknown. */
  url: string | null;
  status: Status;
  open: boolean;
  /** Seconds since 1970. */
  lastOpened: number | null;
  toolbar: boolean;
  tabs: boolean;
  notifications: boolean;
  unreadCount: boolean;
  /** Off when turned off from the app itself. */
  blocking: boolean;
  rejectCookies: boolean;
  /** What the app's site was seen or is known to do. */
  detected: { notifications: boolean; unreadCount: boolean };
  /** macOS blocks this app's notifications. */
  notificationsRefused: boolean;
  /** A PNG data URL. */
  icon: string | null;
  waitingForUpdate: boolean;
}

export interface Library {
  /** The icon set to draw on this Mac. */
  iconSet: IconSet;
  apps: App[];
  blockLists: BlockLists;
}

export interface BlockLists {
  /** Seconds since 1970. Null until the lists have arrived. */
  updated: number | null;
  /** They are old, and trying since hasn't helped. */
  failing: boolean;
}

export interface Site {
  url: string;
  name: string | null;
  icon: { dataUrl: string; kind: "png" | "jpeg" | "webp" } | null;
  /** False when the site couldn't be reached. */
  answered: boolean;
}

export interface Details {
  app: App;
  /** In bytes. */
  dataSize: number;
  preset: string | null;
  iconDesign: Record<string, unknown> | null;
}

export interface Deleted {
  /** Old copies that were left because they couldn't be identified. Usually none. */
  leftovers: string[];
}

export interface Refreshed {
  updated: number;
  waiting: number;
  failed: number;
}

export interface NewVersion {
  version: string;
  /** One for every version after the one installed, the newest first. */
  notes: { version: string; blocks: NoteBlock[] }[];
  /** macOS asks for an administrator's password to replace islnd. */
  needsPassword: boolean;
}

export interface NoteBlock {
  kind: "heading" | "bullet" | "paragraph";
  parts: { text: string; look: "plain" | "strong" | "code" }[];
}

export interface UpdateAnswer {
  /** The version that is running. */
  current: string;
  update: NewVersion | null;
  /** In how many seconds to look again, when nobody asked and there was no answer. */
  retryIn: number | null;
}

/** In bytes. The total is null when it isn't known. */
export interface UpdateProgress {
  received: number;
  total: number | null;
}

export function toFailure(error: unknown): Failure {
  const code = (error as Partial<Failure> | null)?.code;
  if (code && errorCodes.includes(code)) return error as Failure;
  return { code: "unexpected", detail: String(error) };
}

async function call<Result>(command: CommandName, args?: Record<string, unknown>): Promise<Result> {
  try {
    return await invoke<Result>(command, args);
  } catch (error) {
    throw toFailure(error);
  }
}

export const listApps = () => call<Library>("list_apps");
export const lookUpSite = (url: string) => call<Site>("look_up_site", { url });
export const cancelLookUp = () => call<null>("cancel_look_up");
export const makeApp = (draft: Draft) => call<App>("make_app", { draft });
export const changeApp = (id: string, draft: Draft) => call<App>("change_app", { id, draft });
/** Builds a missing or broken app again, keeping its ID and so its login. */
export const repairApp = (id: string) => call<App>("repair_app", { id });
export const deleteApp = (id: string, removeDataAnyway: boolean) =>
  call<Deleted>("delete_app", { id, removeDataAnyway });
export const clearAppData = (id: string) => call<null>("clear_app_data", { id });
export const openApp = (id: string) => call<null>("open_app", { id });
export const quitApp = (id: string) => call<null>("quit_app", { id });
export const openNotificationSettings = (id: string) => call<null>("open_notification_settings", { id });
export const appDetails = (id: string) => call<Details>("app_details", { id });
/** A data URL, or null when nothing was chosen. */
export const choosePicture = () => call<string | null>("choose_picture");
/** Takes a file in base64, of any kind that `choosePicture` takes, and gives a data URL the page can draw. */
export const readPicture = (picture: string) => call<string>("read_picture", { picture });

/** The ID of the app that asked for its settings to be shown. It is only told once. */
export const takeWantedSettings = () => call<string | null>("take_wanted_settings");

/**
 * Unless it was asked for, this looks once a day at most, or an hour after it got no answer. It never fails, and doesn't tell of a version
 * that was skipped or when it is turned off in the menu bar.
 */
export const lookForUpdate = (asked: boolean) => call<UpdateAnswer>("look_for_update", { asked });
/** Downloads what `lookForUpdate` found, and checks its signature. */
export const downloadUpdate = () => call<null>("download_update");
/** Makes `downloadUpdate` fail. */
export const cancelUpdate = () => call<null>("cancel_update");
/** Replaces islnd with what was downloaded, then quits and opens the new one. */
export const installUpdate = () => call<null>("install_update");
export const skipUpdate = (version: string) => call<null>("skip_update", { version });

/**
 * Sent after the update at startup, again when an app that was open quits and is updated, and
 * after each run for the block lists.
 * Listen before the first `listApps`, which starts the update.
 */
export const onAppsRefreshed = (run: (report: Refreshed) => void): Promise<UnlistenFn> =>
  listen<Refreshed>("apps-refreshed", (event) => run(event.payload));

/** islnd Help was chosen in the menu bar. */
export const onHelpWanted = (run: () => void): Promise<UnlistenFn> => listen("help-wanted", () => run());

/** islnd was opened again, maybe by an app that asks for its settings. */
export const onSettingsWanted = (run: () => void): Promise<UnlistenFn> => listen("settings-wanted", () => run());

/** Check for Updates… was chosen in the menu bar. */
export const onUpdateWanted = (run: () => void): Promise<UnlistenFn> => listen("update-wanted", () => run());

export const onUpdateProgress = (run: (progress: UpdateProgress) => void): Promise<UnlistenFn> =>
  listen<UpdateProgress>("update-progress", (event) => run(event.payload));

declare global {
  interface Window {
    /** Set by islnd before the page loads. */
    isTransparencyReduced?: boolean;
  }
}

/** Follows "Reduce transparency", which WebKit keeps from the page. */
export function onTransparency(run: (isReduced: boolean) => void): Promise<UnlistenFn> {
  run(window.isTransparencyReduced === true);
  return listen<boolean>("transparency-reduced", (event) => run(event.payload));
}
