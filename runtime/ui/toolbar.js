const download = byId("download");
const states = { loading: "Downloading", saved: "Saved", failed: "Couldn't download" };
let shownDownload = null;
let latestDownload = null;
let downloadHold = null;

for (const element of document.querySelectorAll("[data-command]")) {
  element.addEventListener("click", () => {
    if (element.ariaDisabled !== "true") call(element.dataset.command);
  });
}

document.addEventListener("contextmenu", (event) => event.preventDefault());

const renderSite = (site) => {
  byId("site").hidden = !site;
  byId("insecure").hidden = !site || site.secure;
  const host = byId("host").firstElementChild;
  if (host.textContent !== (site?.host ?? "")) {
    host.textContent = site?.host ?? "";
    showChosen();
  }
  byId("host").title = site?.host ?? "";
};

const renderDownload = () => {
  const key = latestDownload && `${latestDownload.id} ${latestDownload.state} ${latestDownload.name}`;
  if (key === shownDownload) return;
  const stays = downloadHold || document.body.matches(".typing") || download.matches(":hover, :focus-within");
  if (!latestDownload && stays) return;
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

const holdDownload = () => {
  clearTimeout(downloadHold);
  downloadHold = setTimeout(() => {
    downloadHold = null;
    renderDownload();
  }, 10_000);
};

download.addEventListener("mouseleave", () => renderDownload());
download.addEventListener("focusout", () => setTimeout(renderDownload));

const renderShield = (isBlocking) => {
  const shield = button("ask_about_blocking");
  const hadFocus = shield === document.activeElement;
  shield.hidden = !isBlocking;
  if (hadFocus && !isBlocking) focusButton("open_in_browser");
};

window.focusButton = (command) => button(command).focus();

window.render = (state) => {
  button("back").ariaDisabled = String(!state.canGoBack);
  button("forward").ariaDisabled = String(!state.canGoForward);
  tabs.ariaBusy = String(state.loading);
  byId("line").hidden = !state.loading;
  byId("line").style.setProperty("--progress", state.progress);
  document.body.classList.toggle("plain", state.plain);
  document.body.classList.toggle("still", state.still);
  button("new_tab").hidden = !state.canOpenTabs;
  const ids = allTabs().map(idOf).join();
  const renderPlace = () => {
    renderTabs(state.tabs);
    renderSite(state.site);
  };
  if (ids === "" || ids === state.tabs.map((tab) => tab.id).join()) renderPlace();
  else glide(renderPlace);
  latestDownload = state.download;
  renderDownload();
  renderShield(state.blocking);
};
