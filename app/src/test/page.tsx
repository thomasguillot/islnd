import { render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { I18nextProvider } from "react-i18next";
import { vi } from "vitest";
import { App } from "../App";
import * as bindings from "../bindings";
import type { App as SiteApp } from "../bindings";
import { setUpI18n } from "../i18n";
import { anApp } from "./apps";
import { aPicture } from "./pictures";

export const backend = vi.mocked(bindings);

export const isOn = (control: HTMLElement) => control.getAttribute("aria-checked") === "true";

/** Whatever `apps` holds when the page asks is what it gets. */
export const library = { apps: [] as SiteApp[] };

let announce: (() => void) | undefined;
export const appsRefreshed = () => announce?.();

export function resetBackend(...apps: SiteApp[]) {
  vi.resetAllMocks();
  library.apps = apps;
  backend.listApps.mockImplementation(async () => ({ iconSet: "default", apps: library.apps }));
  backend.onAppsRefreshed.mockImplementation(async (run) => {
    announce = () => run({ updated: 0, waiting: 0, failed: 0 });
    return () => undefined;
  });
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

export function renderPage(advanceTimers?: (by: number) => void) {
  const user = userEvent.setup(advanceTimers ? { advanceTimers } : {});
  const page = render(
    <I18nextProvider i18n={setUpI18n("en-US")}>
      <App />
    </I18nextProvider>,
  );
  return { user, ...page };
}
