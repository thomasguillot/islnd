(() => {
  const handler = window.webkit?.messageHandlers?.islndNotifications;
  if (!handler) return;
  const { stringify } = JSON;
  const send = (message) => handler.postMessage(stringify(message));
  const page = Math.floor(Math.random() * 2 ** 32);
  const shown = new Map();
  // As in browsers, a frame of another site may never notify.
  const isOwn = (() => {
    try {
      return window.top.origin === self.origin;
    } catch {
      return false;
    }
  })();
  const mayNotify = isOwn && self.origin !== "null" && isSecureContext;
  let permission = mayNotify ? "__PERMISSION__" : "denied";
  let count = 0;
  let isSeen = false;
  const read = () => {
    if (!isSeen) send({ kind: "seen" }).catch(() => {});
    isSeen = true;
    return permission;
  };
  const statuses = new Set();
  const change = (now) => {
    if (now === permission) return;
    permission = now;
    for (const status of statuses) status.dispatchEvent(new Event("change"));
  };
  const withHandlers = (target, ...types) => {
    for (const type of types) {
      let own = null;
      const run = (event) => own?.call(target, event);
      Object.defineProperty(target, `on${type}`, {
        get: () => own,
        set: (next) => {
          target.removeEventListener(type, run);
          own = typeof next === "function" ? next : null;
          if (own) target.addEventListener(type, run);
        },
      });
    }
  };
  // By character: half an emoji can't be sent.
  const cut = (text, length) => [...`${text}`.slice(0, 2 * length)].slice(0, length).join("");
  const show = (id, title, { body = "", tag = "" }) =>
    send({ kind: "show", page, id, title: cut(title, 200), body: cut(body, 1000), tag: cut(tag, 200) });

  class Notification extends EventTarget {
    #id = ++count;
    constructor(title, options) {
      super();
      if (!arguments.length) throw new TypeError("Not enough arguments");
      const { body = "", tag = "", data = null, icon = "", lang = "", dir = "auto", silent = null } = options ?? {};
      const all = { title: `${title}`, body: `${body}`, tag: `${tag}`, data, icon: `${icon}`, lang, dir, silent };
      for (const [name, value] of Object.entries(all)) Object.defineProperty(this, name, { value, enumerable: true });
      withHandlers(this, "click", "show", "error", "close");
      shown.set(this.#id, this);
      if (shown.size > 100) shown.delete(shown.keys().next().value);
      const tell = (isShown) => this.dispatchEvent(new Event(isShown ? "show" : "error"));
      show(this.#id, all.title, all).then(tell, () => tell(false));
    }
    close() {
      if (!shown.delete(this.#id)) return;
      send({ kind: "close", page, id: this.#id }).catch(() => {});
      this.dispatchEvent(new Event("close"));
    }
    static get permission() {
      return read();
    }
    static get maxActions() {
      return 0;
    }
    static async requestPermission(callback) {
      isSeen = true;
      change(await send({ kind: "ask" }).catch(() => "denied"));
      callback?.(permission);
      return permission;
    }
  }
  Object.defineProperty(window, "Notification", { value: Notification, writable: true, configurable: true });

  const worker = window.ServiceWorkerRegistration?.prototype;
  if (worker) {
    worker.showNotification = async (title, options) => {
      if (!(await show(++count, `${title}`, options ?? {}))) throw new TypeError("Notifications are not allowed");
    };
    worker.getNotifications = async () => [];
  }
  const query = window.Permissions?.prototype.query;
  if (query) {
    Permissions.prototype.query = async function (wanted) {
      if (wanted?.name !== "notifications") return query.call(this, wanted);
      const status = new EventTarget();
      const state = () => (read() === "default" ? "prompt" : permission);
      Object.defineProperties(status, { name: { value: "notifications" }, state: { get: state } });
      withHandlers(status, "change");
      statuses.add(status);
      return status;
    };
  }
  // The answer comes once the permission has changed. Unlike a script that the app runs in the page,
  // it doesn't count as a click.
  const follow = async () => {
    for (;;) {
      const now = await send({ kind: "wait", permission }).catch(() => null);
      if (typeof now !== "string") return;
      change(now);
    }
  };
  if (mayNotify) {
    follow();
    window.addEventListener("pageshow", ({ isTrusted, persisted }) => {
      if (isTrusted && persisted) follow();
    });
  }
  window.addEventListener("islnd-notifications", ({ detail }) => {
    if (detail.page === page) shown.get(detail.id)?.dispatchEvent(new Event("click", { cancelable: true }));
  });
})();
