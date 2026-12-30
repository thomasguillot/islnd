/** What a control on a sheet or a card shows through itself: that sheet or card, not the page behind it. */
export const ground = ".glass-pane, .glass-card";

const frame = 16;

/** Makes the controls on a pane look again at what they lie on, one after the other, so that no frame has to wait. */
export function lookAgain(pane: Element) {
  pane.querySelectorAll("[data-glass-host]").forEach((host, at) => {
    setTimeout(() => host.dispatchEvent(new Event("glass-measure")), at * frame);
  });
}
