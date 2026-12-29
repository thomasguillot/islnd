import { svgDataUrl, tileSvg } from "@islnd/ui";
import docs from "../../packages/ui/icons/docs/default.svg?raw";
import docsClassic from "../../packages/ui/icons/docs/classic.svg?raw";
import gmail from "../../packages/ui/icons/gmail/default.svg?raw";
import gmailClassic from "../../packages/ui/icons/gmail/classic.svg?raw";
import type { App, CommandName, ErrorCode, IconSet, Refreshed } from "../src/bindings";
import { scenes, type Scene } from "./scenes";

/**
 * Chosen in the address: scene, set (classic), slow (milliseconds for every change),
 * fail (command:code, separated by commas; each fails once, or always with a trailing !).
 */
const wanted = new URLSearchParams(location.search);
const set = (wanted.get("set") ?? "default") as IconSet;
const slow = Number(wanted.get("slow") ?? 0);
const failures = new Map(
  (wanted.get("fail") ?? "").split(",").filter(Boolean).map((entry) => entry.split(":") as [CommandName, string]),
);
const finished = {
  default: { gmail, docs },
  classic: { gmail: gmailClassic, docs: docsClassic },
};

let apps: App[] = [];
const listeners = new Set<(event: { payload: Refreshed }) => void>();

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
    icon: await pictureOf(icon),
    waitingForUpdate: false,
    ...rest,
  };
}

const show = async (scene: string) => {
  apps = await Promise.all(scenes[scene]!.map((app, at) => appOf(app, `app-${at}`)));
};

export async function prepare() {
  await show(wanted.get("scene") ?? "4");
  Object.assign(window, {
    changeScene: async (scene: string) => {
      await show(scene);
      for (const listener of listeners) listener({ payload: { updated: 0, waiting: 0, failed: 0 } });
    },
  });
}

const commands: Partial<Record<CommandName, (args: { id: string }) => unknown>> = {
  list_apps: () => ({ iconSet: set, apps }),
  open_app: () => null,
  quit_app: () => null,
  repair_app: ({ id }) => {
    apps = apps.map((app) => (app.id === id ? { ...app, status: "ok" } : app));
    return apps.find((app) => app.id === id);
  },
  delete_app: ({ id }) => {
    apps = apps.filter((app) => app.id !== id);
    return { leftovers: [] };
  },
};

export async function invoke(command: CommandName, args: { id: string }): Promise<unknown> {
  await new Promise((resolve) => setTimeout(resolve, command === "list_apps" ? 20 : slow));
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

export async function listen(_: string, run: (event: { payload: Refreshed }) => void) {
  listeners.add(run);
  return () => listeners.delete(run);
}
