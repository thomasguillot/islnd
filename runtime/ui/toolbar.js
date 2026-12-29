const byId = (id) => document.getElementById(id);
const button = (command) => document.querySelector(`[data-command="${command}"]`);
const call = (command, options) =>
  window.__TAURI_INTERNALS__.invoke(command, options).catch(console.error);

const tabs = byId("tabs");
const download = byId("download");
const states = { loading: "Downloading", saved: "Saved", failed: "Couldn't download" };
let shownDownload = null;
let latestDownload = null;

for (const element of document.querySelectorAll("[data-command]")) {
  element.addEventListener("click", () => {
    if (element.ariaDisabled !== "true") call(element.dataset.command);
  });
}

document.addEventListener("contextmenu", (event) => event.preventDefault());

const idOf = (element) => Number(element.closest(".tab").dataset.id);
const allTabs = () => [...tabs.querySelectorAll("[role=tab]")];

tabs.addEventListener("click", (event) => {
  const target = event.target.closest("button");
  if (target) call(target.role === "tab" ? "select_tab" : "close_tab", { id: idOf(target) });
});

tabs.addEventListener("keydown", (event) => {
  const all = allTabs();
  const at = all.indexOf(event.target);
  const next = {
    ArrowRight: (at + 1) % all.length,
    ArrowLeft: (at - 1 + all.length) % all.length,
    Home: 0,
    End: all.length - 1,
  }[event.key];
  if (at < 0) return;
  if (next !== undefined) {
    event.preventDefault();
    focusTab(all[next]);
  } else if (event.key === "Delete" || event.key === "Backspace") {
    event.preventDefault();
    if (!event.repeat) call("close_tab", { id: idOf(event.target) });
  }
});

const focusTab = (tab) => {
  for (const other of allTabs()) other.tabIndex = other === tab ? 0 : -1;
  tab.focus();
  tab.scrollIntoView({ block: "nearest", inline: "nearest" });
};

const makeTab = (id) => {
  const element = byId("tab").content.firstElementChild.cloneNode(true);
  element.dataset.id = id;
  element.firstElementChild.setAttribute("aria-keyshortcuts", "Delete");
  return element;
};

const showChosen = () =>
  tabs.querySelector("[data-active]")?.scrollIntoView({ block: "nearest", inline: "nearest" });

new ResizeObserver(() => {
  if (!tabs.contains(document.activeElement)) showChosen();
}).observe(tabs);

const renderTabs = (list) => {
  const active = list.find((tab) => tab.active);
  const many = list.length > 1;
  const hadFocus = tabs.contains(document.activeElement);
  const previous = tabs.querySelector("[data-active]")?.dataset.id;
  const count = tabs.childElementCount;
  const known = new Map([...tabs.children].map((element) => [element.dataset.id, element]));

  document.body.classList.toggle("many", many);
  byId("title").hidden = many;
  byId("title").textContent = active.title;
  byId("title").title = active.title;
  tabs.hidden = !many;

  list.forEach((tab, index) => {
    const element = known.get(String(tab.id)) ?? makeTab(tab.id);
    known.delete(String(tab.id));
    const label = element.firstElementChild;
    if (label.textContent !== tab.title) label.textContent = tab.title;
    label.title = tab.title;
    label.ariaSelected = String(tab.active);
    element.toggleAttribute("data-active", tab.active);
    if (tabs.children[index] !== element) tabs.insertBefore(element, tabs.children[index] ?? null);
  });
  for (const element of known.values()) element.remove();

  const chosen = tabs.querySelector("[data-active] [role=tab]");
  const focused = allTabs().find((tab) => tab === document.activeElement);
  for (const tab of allTabs()) tab.tabIndex = tab === (focused ?? chosen) ? 0 : -1;
  if (hadFocus && !focused) {
    if (many) focusTab(chosen);
    else button("home").focus();
  } else if (previous !== String(active.id) || count !== list.length) {
    showChosen();
  }
};

const renderSite = (site) => {
  byId("site").hidden = !site;
  byId("insecure").hidden = !site || site.secure;
  const host = byId("host").firstElementChild;
  if (host.textContent !== (site?.host ?? "")) host.textContent = site?.host ?? "";
  byId("host").title = site?.host ?? "";
};

const renderDownload = () => {
  const key = latestDownload && `${latestDownload.id} ${latestDownload.state} ${latestDownload.name}`;
  if (key === shownDownload) return;
  if (!latestDownload && download.matches(":hover, :focus-within")) return;
  shownDownload = key;
  download.hidden = !latestDownload;
  if (!latestDownload) return;
  const { id, name, state } = latestDownload;
  const characters = [...name];
  const cut = Math.max(0, characters.length - 12);
  const parts = [states[state], characters.slice(0, cut), characters.slice(cut)];
  [...byId("download-name").children].forEach((part, index) => {
    part.textContent = [parts[index]].flat().join("");
  });
  byId("download-status").textContent = `${states[state]} ${name}`;
  download.title = name;
  const show = byId("show-download");
  show.hidden = state !== "saved";
  show.ariaLabel = `Show ${name} in Finder`;
  show.title = "Show in Finder";
  show.onclick = () => call("show_download", { id });
};

download.addEventListener("mouseleave", () => renderDownload());
download.addEventListener("focusout", () => setTimeout(renderDownload));

window.render = (state) => {
  button("back").ariaDisabled = String(!state.canGoBack);
  button("forward").ariaDisabled = String(!state.canGoForward);
  tabs.ariaBusy = String(state.loading);
  byId("line").hidden = !state.loading;
  byId("line").style.setProperty("--progress", state.progress);
  button("new_tab").hidden = !state.canOpenTabs;
  renderTabs(state.tabs);
  renderSite(state.site);
  latestDownload = state.download;
  renderDownload();
};
