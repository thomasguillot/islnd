const byId = (id) => document.getElementById(id);
const button = (command) => document.querySelector(`[data-command="${command}"]`);
const call = (command, options) =>
  window.__TAURI_INTERNALS__.invoke(command, options).catch(console.error);

const tabs = byId("tabs");
const SLIDE = { duration: 180, easing: "cubic-bezier(0.22, 1, 0.36, 1)", pseudoElement: "::before" };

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

/** By its place in the layout, as a tab that is on the move would scroll the others along. */
const showChosen = () => {
  const tab = activeTab();
  if (!tab) return;
  const left = tab.offsetLeft - tabs.firstElementChild.offsetLeft;
  const furthest = left + tab.offsetWidth + 4 - tabs.clientWidth;
  tabs.scrollLeft = Math.min(left, Math.max(furthest, tabs.scrollLeft));
};

new ResizeObserver(() => {
  stopSliding();
  if (!tabs.contains(document.activeElement)) showChosen();
}).observe(tabs);

const activeTab = () => tabs.querySelector("[data-active]");

const stopSliding = () => {
  for (const slide of tabs.getAnimations({ subtree: true })) if (slide.effect.pseudoElement) slide.cancel();
};

const extent = (element) => ({ left: element.offsetLeft, width: element.offsetWidth });

const slidePill = (from, element) => {
  const to = extent(element);
  if (document.body.matches(".still") || !from.width || !to.width) return;
  const moved = `translateX(${from.left - to.left}px)`;
  element.animate(
    [
      { transform: moved, width: `${from.width}px` },
      { transform: "none", width: `${to.width}px` },
    ],
    SLIDE,
  );
  // A window that is covered stops animating halfway.
  setTimeout(stopSliding, SLIDE.duration + 50);
};

const placeSite = () => {
  const inTab = document.body.matches(".many:not(.typing)");
  const next = inTab ? activeTab().querySelector(".close") : button("new_tab");
  if (byId("site").nextElementSibling !== next) next.before(byId("site"));
};

const renderTabs = (list) => {
  const active = list.find((tab) => tab.active);
  const many = list.length > 1;
  const hadFocus = tabs.contains(document.activeElement);
  const previous = activeTab()?.dataset.id;
  const ids = [...tabs.children].map((element) => element.dataset.id).join();
  const from = many && previous ? extent(activeTab()) : { left: 0, width: 0 };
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
  placeSite();
  for (const element of known.values()) element.remove();

  const same = ids === list.map((tab) => tab.id).join();
  const chosen = tabs.querySelector("[data-active] [role=tab]");
  const focused = allTabs().find((tab) => tab === document.activeElement);
  for (const tab of allTabs()) tab.tabIndex = tab === (focused ?? chosen) ? 0 : -1;
  if (hadFocus && !focused) {
    if (many) focusTab(chosen);
    else button("home").focus();
  } else if (!same || previous !== String(active.id)) {
    showChosen();
  }
  if (!same) stopSliding();
  else if (many && previous !== String(active.id)) slidePill(from, activeTab());
};
