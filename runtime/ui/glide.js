const ARRIVE = { duration: 320, easing: "cubic-bezier(0.34, 1.56, 0.64, 1)" };
const MOVE = { duration: 240, easing: "cubic-bezier(0.22, 1, 0.36, 1)" };
const LEAVE = { duration: 170, easing: "cubic-bezier(0.22, 1, 0.36, 1)", fill: "forwards" };
const FADE = { duration: 120, easing: "ease-out" };
const byHand = 1000;
/** Changes this close together, such as the field and then its tab, are one movement. */
const together = 80;

let pressedKeyAt = -Infinity;
let pressedNewTabAt = -Infinity;
let last = { at: -Infinity, before: null, chosen: null, playing: [], copies: [] };

document.addEventListener("keydown", () => (pressedKeyAt = performance.now()), true);
document.addEventListener("mousedown", () => (pressedKeyAt = -Infinity), true);
document.addEventListener(
  "click",
  (event) => {
    if (event.detail && event.target.closest("[data-command=new_tab]")) pressedNewTabAt = performance.now();
  },
  true,
);

const isRecent = (time, limit = byHand) => performance.now() - time < limit;
const shownParts = () =>
  [byId("title"), byId("field"), byId("download"), button("new_tab"), tabs, ...tabs.children].filter((part) => part.offsetWidth > 0);

const play = (element, frames, how) => {
  const animation = element.animate(frames, how);
  last.playing.push(animation);
  // A window that is covered stops animating halfway.
  setTimeout(() => animation.cancel(), how.duration + 50);
};

const leave = (part, box) => {
  const copy = part.cloneNode(part !== tabs);
  copy.hidden = false;
  copy.inert = true;
  copy.ariaHidden = "true";
  copy.classList.add("leaving");
  const typed = copy.querySelector("input");
  if (typed) typed.value = entry.value;
  for (const side of ["left", "top", "width", "height"]) copy.style[side] = `${box[side]}px`;
  document.querySelector("header").append(copy);
  last.copies.push(copy);
  play(copy, [{}, part === tabs ? { opacity: 0 } : { opacity: 0, transform: "scale(0.9)" }], LEAVE);
  setTimeout(() => copy.remove(), LEAVE.duration);
};

const arrive = (part) => {
  if (part === tabs) return play(part, [{ background: "transparent", boxShadow: "none" }, {}], FADE);
  play(part, [{ transform: "scale(0.9)" }, {}], ARRIVE);
  play(part, [{ opacity: 0 }, {}], FADE);
};

/** Shows a change of the row as one movement: what stays slides, what is new swells up, what goes shrinks away. */
const glide = (change, isWanted = !isRecent(pressedKeyAt)) => {
  const goesOn = isRecent(last.at, together);
  if (document.body.matches(".still") || !(isWanted || goesOn)) return change();
  const { before, chosen } = goesOn
    ? last
    : { before: new Map(shownParts().map((part) => [part, part.getBoundingClientRect()])), chosen: activeTab() };
  for (const animation of last.playing) animation.cancel();
  for (const copy of last.copies) copy.remove();
  last = { at: goesOn ? last.at : performance.now(), before, chosen, playing: [], copies: [] };
  change();

  const after = shownParts();
  const title = byId("title");
  // The name of the only tab is the title, so one turns into the other.
  const only = after.includes(title) && activeTab();
  const twin = (part) => (part === title ? before.get(only) : part === chosen ? before.get(title) : null);
  const boxes = after.map((part) => [part, before.get(part) ?? twin(part), part.getBoundingClientRect()]);
  for (const [part, from, box] of boxes) {
    if (!from) arrive(part);
    else if (part !== tabs && Math.abs(from.left - box.left) > 0.5) {
      play(part, [{ transform: `translateX(${from.left - box.left}px)` }, {}], MOVE);
    }
  }
  for (const [part, box] of before) {
    const canLeave = [byId("field"), byId("download"), tabs].includes(part) || (part.matches(".tab") && part !== only);
    if (canLeave && !after.includes(part)) leave(part, box);
  }
};
