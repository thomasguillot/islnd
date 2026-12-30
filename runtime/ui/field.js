const field = byId("field");
const entry = byId("entry");
const note = byId("note");
const kinds = {
  address: { label: "Address", hint: "Type an address", close: "Close address field" },
  find: { label: "Find on this page", hint: "Find on this page", close: "Close find field" },
};
let shownKind = null;

const say = (text) => {
  note.textContent = text;
  entry.ariaInvalid = String(shownKind === "address" && text !== "");
};

const find = (backwards, typing = false) => call("find", { text: entry.value, backwards, typing });

const go = async () => {
  const text = entry.value.trim();
  if (text === "") return call("close_field");
  if ((await call("open_address", { text })) === false && shownKind === "address") {
    say("That isn't a web address.");
    entry.select();
  }
};

window.showField = (wanted) => glide(() => openField(wanted), isRecent(pressedNewTabAt));

const openField = ([kind, text]) => {
  shownKind = kind;
  const { label, hint, close } = kinds[kind];
  document.body.classList.add("typing");
  placeSite();
  field.hidden = false;
  byId("previous").hidden = byId("next").hidden = kind !== "find";
  entry.ariaLabel = label;
  entry.placeholder = hint;
  entry.value = text;
  byId("close-field").ariaLabel = close;
  say("");
  entry.focus();
  entry.select();
  showChosen();
};

window.hideField = () => glide(closeField);

const closeField = () => {
  shownKind = null;
  field.hidden = true;
  document.body.classList.remove("typing");
  placeSite();
  showChosen();
  holdDownload();
};

window.showFound = ([text, found]) => {
  if (entry.value === text) say(found ? "" : "Not found");
};

entry.addEventListener("input", () => {
  say("");
  if (shownKind === "find") find(false, true);
});

entry.addEventListener("keydown", (event) => {
  if (event.key !== "Enter" || event.isComposing) return;
  event.preventDefault();
  if (shownKind === "find") find(event.shiftKey);
  else go();
});

field.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !event.isComposing) call("close_field");
});

field.addEventListener("mousedown", (event) => {
  if (event.target !== entry) event.preventDefault();
});

document.addEventListener("mousedown", (event) => {
  if (!shownKind || field.contains(event.target)) return;
  if (event.target.closest(".tab")) event.preventDefault();
  else call("close_field");
});

byId("previous").addEventListener("click", () => find(true));
byId("next").addEventListener("click", () => find(false));
byId("close-field").addEventListener("click", () => call("close_field"));
