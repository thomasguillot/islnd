import { around, attribute, isShown, nameOf, wordsOf } from "./elements";
import { toUrl } from "./places";
import { isRejection } from "./words";

export const BUTTONS =
  'button, input[type="button" i], input[type="submit" i], [role="button" i], a:not([href]), a[href="#"], a[href^="javascript:" i]';

const isInput = (element: Element): element is HTMLInputElement => nameOf(element) === "input";
export const visible = (element: Element) => (isInput(element) ? element.value : wordsOf(element as HTMLElement));

/** The names that someone who can't see the button hears, as far as they come from attributes. */
function heard(button: Element): string[] {
  const root = button.getRootNode() as Document | ShadowRoot;
  const labels = (attribute(button, "aria-labelledby") ?? "").split(/\s+/).filter(Boolean);
  const inside = [...button.querySelectorAll("img[alt], [aria-label]")].filter((one) => !one.closest("[aria-hidden=true]"));
  return [
    attribute(button, "aria-label"),
    ...labels.map((id) => root.getElementById(id)?.textContent),
    ...inside.flatMap((one) => [attribute(one, "alt"), attribute(one, "aria-label")]),
  ].filter((name): name is string => Boolean(name?.trim()));
}

const others = new WeakMap<Element, string>();

const quick = (button: Element) => (isInput(button) ? button.value : (button.textContent ?? ""));

/** Whether it said something else the last time, and says the same now. */
export function isKnownOther(button: Element): boolean {
  const text = quick(button);
  return text.length > 200 || others.get(button) === text;
}

/** False for nearly every button there is. */
export function mayReject(button: Element): boolean {
  if (isRejection(visible(button))) return true;
  others.set(button, quick(button));
  return false;
}

/** Some banners say "Refuse: refuse all of it and close", with both parts known. */
const isKnownName = (name: string) => isRejection(name) || name.split(":").every(isRejection);

/** Nothing around it that a press would follow, tick or type in. */
function isPlain(button: Element): boolean {
  for (const one of [button, ...around(button)]) {
    if (["label", "summary", "option"].includes(nameOf(one))) return false;
    if (one instanceof HTMLElement && one.isContentEditable) return false;
    const href = attribute(one, "href") ?? one.getAttributeNS("http://www.w3.org/1999/xlink", "href");
    if (!["a", "area"].includes(nameOf(one).toLowerCase()) || href === null) continue;
    if (/^\s*javascript:(void|[\s0();])*$/i.test(href)) continue;
    const here = location.href.split("#", 1)[0];
    if (toUrl(href, one.baseURI)?.href !== `${here}#`) return false;
  }
  return true;
}

const STARTS_OTHERS = ["popovertarget", "commandfor", "command", "form", "formaction", "formtarget", "download", "ping"];

/** A real button in plain sight, whose words say, seen and heard, that it rejects. */
export function isPressable(button: Element): boolean {
  const role = attribute(button, "role");
  if (role !== null && role.toLowerCase() !== "button") return false;
  if (nameOf(button) === "button" && attribute(button, "type")?.toLowerCase() === "reset") return false;
  if (attribute(button, "disabled") !== null || attribute(button, "aria-disabled") === "true") return false;
  if (STARTS_OTHERS.some((name) => attribute(button, name) !== null)) return false;
  return isRejection(visible(button)) && heard(button).every(isKnownName) && isPlain(button) && isShown(button);
}
