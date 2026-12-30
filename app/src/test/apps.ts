import type { App } from "../bindings";
import type { Status } from "../problems";

type Overrides = Partial<Omit<App, "status">> & { status?: Status };

export function anApp(name: string | null, { status = "ok", ...rest }: Overrides = {}): App {
  return {
    id: (name ?? "damaged").toLowerCase().replaceAll(" ", "-"),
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
    icon: "data:image/png;base64,AAAA",
    waitingForUpdate: false,
    ...rest,
  };
}
