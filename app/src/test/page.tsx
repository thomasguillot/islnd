import { render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { I18nextProvider } from "react-i18next";
import { vi } from "vitest";
import { App } from "../App";
import * as bindings from "../bindings";
import type { BlockLists, App as SiteApp, UpdateProgress } from "../bindings";
import { setUpI18n } from "../i18n";
import { anApp } from "./apps";
import { aPicture } from "./pictures";

export const backend = vi.mocked(bindings);

export const isOn = (control: HTMLElement) => control.getAttribute("aria-checked") === "true";

/** Whatever `apps` holds when the page asks is what it gets. */
export const library = { apps: [] as SiteApp[], blockLists: {} as BlockLists };

/** Noon, so that it is the same day in every time zone. */
export const at = (year: number, month: number, day: number) => Date.UTC(year, month - 1, day, 12) / 1000;

let askForHelp: (() => void) | undefined;
/** What choosing islnd Help in the menu bar does. */
export const helpWanted = () => askForHelp?.();

let askForSettings: (() => void) | undefined;
/** What choosing Settings… in an app's own menu bar does. */
export const settingsWanted = (id: string) => {
  backend.takeWantedSettings.mockResolvedValueOnce(id);
  askForSettings?.();
};

let askForUpdate: (() => void) | undefined;
/** What choosing Check for Updates… in the menu bar does. */
export const updateWanted = () => askForUpdate?.();

let tellProgress: ((progress: UpdateProgress) => void) | undefined;
export const updateProgress = (progress: UpdateProgress) => tellProgress?.(progress);

let announce: (() => void) | undefined;
export const appsRefreshed = () => announce?.();

export function resetBackend(...apps: SiteApp[]) {
  vi.resetAllMocks();
  library.apps = apps;
  library.blockLists = { updated: at(2026, 12, 30), failing: false };
  backend.listApps.mockImplementation(async () => ({ iconSet: "default", ...library }));
  backend.onAppsRefreshed.mockImplementation(async (run) => {
    announce = () => run({ updated: 0, waiting: 0, failed: 0 });
    return () => undefined;
  });
  backend.onHelpWanted.mockImplementation(async (run) => {
    askForHelp = run;
    return () => undefined;
  });
  backend.takeWantedSettings.mockResolvedValue(null);
  backend.onSettingsWanted.mockImplementation(async (run) => {
    askForSettings = run;
    return () => undefined;
  });
  backend.onUpdateWanted.mockImplementation(async (run) => {
    askForUpdate = run;
    return () => undefined;
  });
  backend.onUpdateProgress.mockImplementation(async (run) => {
    tellProgress = run;
    return () => undefined;
  });
  backend.lookForUpdate.mockResolvedValue({ current: "1.0.0", update: null, retryIn: null });
  for (const command of ["downloadUpdate", "cancelUpdate", "installUpdate", "skipUpdate"] as const) {
    backend[command].mockResolvedValue(null);
  }
  for (const command of ["openApp", "quitApp"] as const) backend[command].mockResolvedValue(null);
  backend.clearAppData.mockResolvedValue(null);
  backend.openNotificationSettings.mockResolvedValue(null);
  backend.cancelLookUp.mockResolvedValue(null);
  backend.lookUpSite.mockResolvedValue({ url: "", name: null, icon: null, answered: true });
  backend.readPicture.mockResolvedValue(aPicture);
  backend.appDetails.mockImplementation(async (id) => ({
    app: library.apps.find((app) => app.id === id)!,
    dataSize: 0,
    preset: null,
    iconDesign: null,
  }));
  backend.makeApp.mockImplementation(async ({ name }) => {
    const app = anApp(name);
    library.apps = [...library.apps, app];
    return app;
  });
  backend.changeApp.mockImplementation(async (id, { name }) => {
    library.apps = library.apps.map((app) => (app.id === id ? { ...app, name } : app));
    return library.apps.find((app) => app.id === id)!;
  });
  backend.repairApp.mockImplementation(async (id) => {
    library.apps = library.apps.map((app) => (app.id === id ? { ...app, status: "ok" } : app));
    return library.apps.find((app) => app.id === id)!;
  });
  backend.deleteApp.mockImplementation(async (id) => {
    library.apps = library.apps.filter((app) => app.id !== id);
    return { leftovers: [] };
  });
}

export function renderPage(advanceTimers?: (by: number) => void, locale = "en-US") {
  const user = userEvent.setup(advanceTimers ? { advanceTimers } : {});
  const page = render(
    <I18nextProvider i18n={setUpI18n(locale)}>
      <App />
    </I18nextProvider>,
  );
  return { user, ...page };
}
