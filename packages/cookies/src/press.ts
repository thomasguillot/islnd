import { say } from "./label";
import { toUrl } from "./places";

// A page can put elements in the place of its forms' and its own properties, so these are asked directly.
const get = (element: Element, name: string) => Element.prototype.getAttribute.call(element, name);
const around = (element: Element, selector: string) => Element.prototype.closest.call(element, selector);

const withoutHash = (address: string) => address.split("#", 1)[0];

/** A link that leads to another page, or that saves or tells something. */
function leaves(element: Element, here: string): boolean {
  const link = around(element, "a, area");
  const href = link && get(link, "href");
  if (!link || href === null) return false;
  if (get(link, "download") !== null || get(link, "ping") !== null) return true;
  if (/^\s*(#|javascript:)/i.test(href)) return false;
  const to = toUrl(href, here)?.href ?? "";
  return !to.includes("#") || withoutHash(to) !== withoutHash(here);
}

/** A button that sends a form to another site or window. */
function sendsAway(element: Element, here: string): boolean {
  const button = around(element, "button, input");
  const id = button && get(button, "form");
  const form = button && (id === null ? around(button, "form") : button.ownerDocument.getElementById(id));
  if (!button || !form) return false;
  const target = get(button, "formtarget") ?? get(form, "target") ?? "_self";
  if (target !== "" && target !== "_self") return true;
  const action = get(button, "formaction") ?? get(form, "action") ?? "";
  return toUrl(action, here)?.origin !== new URL(here).origin;
}

const toggles = "input[type=checkbox], input[type=radio], label, [role=switch], [role=checkbox], [role=radio]";

/** Whether a rule may press this. With `mustSay`, only a button whose own words say that it rejects. */
export function mayPress(element: HTMLElement, here: string, mustSay: boolean): boolean {
  if (around(element, "input[type=file i]")) return false;
  if (leaves(element, here) || sendsAway(element, here)) return false;
  if (!mustSay && around(element, toggles)) return true;
  const button = around(element, "button, a, input, [role=button]") ?? element;
  const texts = [
    // Elements of another document have another `HTMLElement`.
    (button as HTMLElement).innerText,
    get(button, "aria-label"),
    get(button, "value"),
    get(button, "title"),
  ];
  const said = say(texts.filter((text): text is string => Boolean(text?.trim())));
  return mustSay ? said === "rejects" || said === "leads" : said !== "accepts";
}
