/** What a control on a sheet or a card shows through itself: that sheet or card, not the page behind it. */
export const ground = ".glass-pane, .glass-card";

/** Makes a pane and the glass on it look again at what they lie on. */
export function lookAgain(pane: Element) {
  for (const host of [pane, ...pane.querySelectorAll("[data-glass-host]")]) host.dispatchEvent(new Event("glass-measure"));
}
