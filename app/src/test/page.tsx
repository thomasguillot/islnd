import { render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { I18nextProvider } from "react-i18next";
import { vi } from "vitest";
import { App } from "../App";
import * as bindings from "../bindings";
import type { App as SiteApp } from "../bindings";
import { setUpI18n } from "../i18n";

export const backend = vi.mocked(bindings);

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
