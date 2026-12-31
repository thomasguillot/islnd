import { svgDataUrl, tileSvg } from "@islnd/ui";
import docs from "../../packages/ui/icons/docs/default.svg?raw";
import docsClassic from "../../packages/ui/icons/docs/classic.svg?raw";
import gmail from "../../packages/ui/icons/gmail/default.svg?raw";
import gmailClassic from "../../packages/ui/icons/gmail/classic.svg?raw";
import type { App, CommandName, Draft, ErrorCode, IconSet, Refreshed, UpdateProgress } from "../src/bindings";
import { scenes, updateOf, type Scene } from "./scenes";

/**
 * Chosen in the address: scene, set (classic), slow (milliseconds for every change),
 * late (milliseconds until a site answers), site (none, logo, white or wide: what its icon is, or away: it can't be reached),
 * solid (as with "Reduce transparency"), lists (soon or failing: how the block lists are),
 * update (none, or which one there is: one, many, unknown (its size isn't given) or password), found (it is found by itself),
 * fail (command:code, separated by commas; each fails once, or always with a trailing !).
 */
const wanted = new URLSearchParams(location.search);
const set = (wanted.get("set") ?? "default") as IconSet;
const slow = Number(wanted.get("slow") ?? 0);
const late = Number(wanted.get("late") ?? 300);
const failures = new Map(
  (wanted.get("fail") ?? "").split(",").filter(Boolean).map((entry) => entry.split(":") as [CommandName, string]),
);
const finished = {
  default: { gmail, docs },
  classic: { gmail: gmailClassic, docs: docsClassic },
};

let apps: App[] = [];
const listeners = new Set<(event: { payload: Refreshed }) => void>();
const helpers = new Set<(event: { payload: null }) => void>();
const visitors = new Set<(event: { payload: null }) => void>();
let wantedSettings: string | null = wanted.get("visit");
const updaters = new Set<(event: { payload: null }) => void>();
const watchers = new Set<(event: { payload: UpdateProgress }) => void>();
const followers = new Set<(event: { payload: boolean }) => void>();

async function pictureOf(icon: Scene["icon"]): Promise<string | null> {
  if (!icon) return null;
  const image = new Image();
  image.src = svgDataUrl(typeof icon === "string" ? finished[set][icon] : tileSvg(icon, set, 256));
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 256;
  canvas.getContext("2d")!.drawImage(image, 0, 0, 256, 256);
  return canvas.toDataURL("image/png");
}

async function appOf({ icon, name, status = "ok", ...rest }: Scene, id: string): Promise<App> {
  return {
    id,
    name,
    url: name && "https://example.com/",
    status: status as App["status"],
    open: false,
    lastOpened: null,
    toolbar: true,
    tabs: true,
    notifications: false,
    unreadCount: false,
    blocking: true,
    rejectCookies: true,
    detected: { notifications: false, unreadCount: false },
    notificationsRefused: false,
    icon: await pictureOf(icon),
    waitingForUpdate: false,
    ...rest,
  };
}

const show = async (scene: string) => {
  apps = await Promise.all(scenes[scene]!.map((app, at) => appOf(app, `app-${at}`)));
};

export async function prepare() {
  window.isTransparencyReduced = wanted.has("solid");
  await show(wanted.get("scene") ?? "4");
  Object.assign(window, {
    askForHelp: () => {
      for (const helper of helpers) helper({ payload: null });
    },
    askForUpdate: () => {
      for (const updater of updaters) updater({ payload: null });
    },
    askForSettings: (id: string) => {
      wantedSettings = id;
      for (const visitor of visitors) visitor({ payload: null });
    },
    changeTransparency: (isReduced: boolean) => {
      for (const follower of followers) follower({ payload: isReduced });
    },
    changeScene: async (scene: string) => {
      await show(scene);
      for (const listener of listeners) listener({ payload: { updated: 0, waiting: 0, failed: 0 } });
    },
  });
}

/** A picture like those that sites have. */
function siteIcon(look: string): string {
  const canvas = document.createElement("canvas");
  canvas.width = look === "wide" ? 480 : 180;
  canvas.height = 180;
  const context = canvas.getContext("2d")!;
  const isLogo = look !== "square";
  if (!isLogo) context.fillStyle = "#1b4d3e";
  if (!isLogo) context.fillRect(0, 0, 180, 180);
  context.fillStyle = look === "white" ? "#ffffff" : isLogo ? "#d1495b" : "#f4d35e";
  context.beginPath();
  context.ellipse(canvas.width / 2, 90, canvas.width / 2 - 24, 66, 0, 0, 7);
  context.fill();
  return canvas.toDataURL("image/png");
}

function blockLists(state: string | null) {
  const days = state === "failing" ? 40 : 0;
  return { updated: state === "soon" ? null : Math.floor(Date.now() / 1000) - days * 86_400, failing: state === "failing" };
}

const designs = new Map<string, Draft["iconDesign"]>();
const cleared = new Set<string>();

function saved(app: App, { name, url, icon, iconDesign, token, blocking, ...switches }: Draft): App {
  const picture = typeof icon === "object" && "png" in icon ? `data:image/png;base64,${icon.png.at(-2)}` : app.icon;
  if (icon !== "keep") designs.set(app.id, iconDesign);
  return { ...app, ...switches, blocking: blocking ?? app.blocking, name, url: url.includes("://") ? url : `https://${url}/`, icon: picture };
}

type Args = { asked: boolean; id: string; url: string; draft: Draft; picture: string };

const commands: Partial<Record<CommandName, (args: Args) => unknown>> = {
  look_up_site: ({ url }) => {
    document.documentElement.dataset.asked = url;
    const look = wanted.get("site") ?? "square";
    const name = look === "none" ? null : "Example Site";
    const isAway = look === "away";
    const icon = look === "none" || isAway ? null : { dataUrl: siteIcon(look), kind: "png" };
    return { url, name: isAway ? null : name, icon, answered: !isAway };
  },
  cancel_look_up: () => null,
  make_app: async ({ draft }) => {
    const preset = typeof draft.icon === "object" && "preset" in draft.icon ? draft.icon.preset : null;
    const plain = await appOf({ name: draft.name, icon: preset as Scene["icon"] }, `new-${apps.length}`);
    const app = saved(plain, draft);
    apps = [...apps, app].sort((a, b) => (a.name ?? "").localeCompare(b.name ?? ""));
    return app;
  },
  change_app: ({ id, draft }) => {
    apps = apps.map((app) => (app.id === id ? saved(app, draft) : app));
    return apps.find((app) => app.id === id);
  },
  app_details: ({ id }) => ({
    app: apps.find((app) => app.id === id),
    dataSize: cleared.has(id) ? 0 : 12_400_000,
    preset: designs.has(id) ? null : "gmail",
    iconDesign: designs.get(id) ?? null,
  }),
  clear_app_data: ({ id }) => {
    cleared.add(id);
    return null;
  },
  read_picture: ({ picture }) => `data:image/png;base64,${picture}`,
  choose_picture: () => siteIcon(wanted.get("picture") ?? "logo"),
  list_apps: () => ({ iconSet: set, apps, blockLists: blockLists(wanted.get("lists")) }),
  open_app: ({ id }) => {
    document.documentElement.dataset.opened = id;
    return null;
  },
  quit_app: () => null,
  take_wanted_settings: () => {
    const id = wantedSettings;
    wantedSettings = null;
    return id;
  },
  open_notification_settings: ({ id }) => {
    document.documentElement.dataset.settings = id;
    return null;
  },
  look_for_update: ({ asked }) => ({
    current: "1.0.0",
    retryIn: null,
    update: asked || wanted.has("found") ? updateOf(wanted.get("update") ?? "none") : null,
  }),
  // Stops halfway for as long as `stay` is there.
  download_update: async () => {
    const total = wanted.get("update") === "unknown" ? null : 14_800_000;
    for (let step = 1; step <= 10; step += 1) {
      await new Promise((resolve) => setTimeout(resolve, 60));
      for (const watcher of watchers) watcher({ payload: { received: 1_480_000 * step, total } });
      if (step === 5 && wanted.has("stay")) return new Promise(() => undefined);
    }
    return null;
  },
  cancel_update: () => null,
  install_update: () => new Promise(() => undefined),
  skip_update: () => null,
  repair_app: ({ id }) => {
    apps = apps.map((app) => (app.id === id ? { ...app, status: "ok" } : app));
    return apps.find((app) => app.id === id);
  },
  delete_app: ({ id }) => {
    apps = apps.filter((app) => app.id !== id);
    return { leftovers: [] };
  },
};

export async function invoke(command: CommandName, args: Args): Promise<unknown> {
  const time = { list_apps: 20, look_up_site: late }[command as string] ?? slow;
  await new Promise((resolve) => setTimeout(resolve, time));
  const failure = failures.get(command);
  if (failure) {
    if (!failure.endsWith("!")) failures.delete(command);
    const detail = "/Applications/Work Gmail.app: The operation couldn't be completed.";
    throw { code: failure.replace("!", "") as ErrorCode, detail };
  }
  const run = commands[command];
  if (!run) throw { code: "unexpected", detail: `${command} isn't faked yet` };
  return run(args);
}

type Listeners = { "apps-refreshed": Refreshed; "transparency-reduced": boolean; "help-wanted": null; "update-wanted": null; "update-progress": UpdateProgress; "settings-wanted": null };

export async function listen<Name extends keyof Listeners>(name: Name, run: (event: { payload: Listeners[Name] }) => void) {
  const all = { "apps-refreshed": listeners, "transparency-reduced": followers, "help-wanted": helpers, "update-wanted": updaters, "update-progress": watchers, "settings-wanted": visitors }[name] as Set<typeof run>;
  all.add(run);
  return () => void all.delete(run);
}
