/** WebKit keeps the pixels of a canvas that is gone, several megabytes for each sheet, until it happens to clean up. */
function empty(canvases: Iterable<HTMLCanvasElement>) {
  for (const canvas of canvases) canvas.width = canvas.height = 0;
}

/** A pane is gone at once, for the page and for the keyboard. What sinks away is a picture of it. */
export function leaveBehind(pane: HTMLElement) {
  const drawn = [...pane.querySelectorAll("canvas")];
  setTimeout(() => pane.isConnected || empty(drawn), 1000);
  if (!matchMedia("(prefers-reduced-motion: no-preference)").matches) return;
  const picture = pane.cloneNode(true) as HTMLElement;
  const copies = [...picture.querySelectorAll("canvas")];
  drawn.forEach((canvas, at) => {
    if (canvas.width > 0 && canvas.height > 0) copies[at]!.getContext("2d")?.drawImage(canvas, 0, 0);
  });
  picture.removeAttribute("role");
  picture.inert = true;
  picture.ariaHidden = "true";
  picture.classList.add("is-leaving");
  picture.addEventListener("animationend", ({ target }) => {
    if (target !== picture) return;
    picture.remove();
    empty(copies);
  });
  queueMicrotask(() => {
    // React takes a new pane back once while developing.
    if (pane.isConnected) return empty(copies);
    document.body.append(picture);
    picture.showPopover?.();
  });
}
