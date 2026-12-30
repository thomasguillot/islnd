/** A pane is gone at once, for the page and for the keyboard. What sinks away is a picture of it. */
export function leaveBehind(pane: HTMLElement) {
  if (!matchMedia("(prefers-reduced-motion: no-preference)").matches) return;
  const picture = pane.cloneNode(true) as HTMLElement;
  const canvases = picture.querySelectorAll("canvas");
  pane.querySelectorAll("canvas").forEach((canvas, at) => {
    if (canvas.width > 0 && canvas.height > 0) canvases[at]!.getContext("2d")?.drawImage(canvas, 0, 0);
  });
  picture.removeAttribute("role");
  picture.inert = true;
  picture.ariaHidden = "true";
  picture.classList.add("is-leaving");
  picture.addEventListener("animationend", () => picture.remove());
  document.body.append(picture);
  picture.showPopover?.();
}
