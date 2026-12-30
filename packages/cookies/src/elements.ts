// A form's fields can stand in for its own properties, so elements are only asked through these.
type Getter<Owner, Name extends keyof Owner> = (owner: Owner) => Owner[Name];

function getter<Owner, Name extends keyof Owner>(prototype: Owner, name: Name): Getter<Owner, Name> {
  const { get } = Object.getOwnPropertyDescriptor(prototype, name)!;
  return (owner) => get!.call(owner);
}

const parentNode = getter(Node.prototype, "parentNode");
const slot = getter(Element.prototype, "assignedSlot");
export const nameOf = getter(Element.prototype, "localName");
export const wordsOf = getter(HTMLElement.prototype, "innerText");
export const attribute = (element: Element, name: string) => Element.prototype.getAttribute.call(element, name);
export const fits = (element: Element, selector: string) => Element.prototype.matches.call(element, selector);
export const boxOf = (element: Element) => Element.prototype.getBoundingClientRect.call(element);

/** The element around this one as it is drawn, also out of a shadow root. */
export function parentOf(element: Element): Element | null {
  const parent = slot(element) ?? parentNode(element);
  if (parent instanceof ShadowRoot) return parent.host;
  return parent instanceof Element ? parent : null;
}

export function* around(element: Element): Generator<Element> {
  for (let one = parentOf(element); one; one = parentOf(one)) yield one;
}

const LEADS_ELSEWHERE = /^(data-(method|remote|url|confirm)$|(data-)?hx-)/;

/** Whether a site's scripts may take this for more than a button, as those of Rails or htmx do. */
export const hasOrders = (element: Element) =>
  Element.prototype.getAttributeNames.call(element).some((name) => LEADS_ELSEWHERE.test(name));

/** The form this belongs to, which isn't always around it. */
export function formOf(button: Element): Element | null {
  const form = "form" in button && button.form instanceof HTMLFormElement ? button.form : null;
  return form ?? [...around(button)].find((one) => nameOf(one) === "form") ?? null;
}

/** Has a size and can be seen through nothing. */
export function isShown(element: Element): boolean {
  const { width, height } = boxOf(element);
  if (width < 10 || height < 10 || getComputedStyle(element).visibility !== "visible") return false;
  return [element, ...around(element)].every((one) => Number(getComputedStyle(one).opacity) > 0.5);
}

/** Whether its middle is in view, with nothing on top of it. */
function isOnTop(element: Element): boolean {
  const { x, y, width, height } = boxOf(element);
  const top = (element.getRootNode() as Document | ShadowRoot).elementFromPoint(x + width / 2, y + height / 2);
  return top !== null && (top === element || [...around(top)].includes(element));
}

/**
 * Whether it could be pressed as it is, or after scrolling something in the banner that `whole` is. That
 * is tried and undone at once, so nothing moves.
 */
export function isInReach(element: Element, whole: Element): boolean {
  if (isOnTop(element)) return true;
  for (const one of around(element)) {
    const isScroller = one.scrollHeight > one.clientHeight && /auto|scroll/.test(getComputedStyle(one).overflowY);
    if (isScroller) {
      const before = one.scrollTop;
      one.scrollTop += boxOf(element).y - boxOf(one).y - one.clientHeight / 2;
      const isThere = isOnTop(element);
      one.scrollTop = before;
      return isThere;
    }
    if (one === whole) break;
  }
  return false;
}
