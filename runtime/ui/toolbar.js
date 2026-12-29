const tabs = document.getElementById("tabs");
const button = (command) => document.querySelector(`[data-command="${command}"]`);

for (const element of document.querySelectorAll("[data-command]")) {
  element.addEventListener("click", () => {
    if (element.ariaDisabled === "true") return;
    window.__TAURI_INTERNALS__.invoke(element.dataset.command).catch(console.error);
  });
}

document.addEventListener("contextmenu", (event) => event.preventDefault());

window.render = (state) => {
  button("back").ariaDisabled = String(!state.canGoBack);
  button("forward").ariaDisabled = String(!state.canGoForward);
  tabs.setAttribute("aria-busy", String(state.loading));
  tabs.replaceChildren(
    ...state.tabs.map((tab) => {
      const item = document.createElement("li");
      item.textContent = tab.title;
      item.title = tab.title;
      if (tab.active) item.setAttribute("aria-current", "page");
      return item;
    }),
  );
};
