/** What the names in a selector say about the thing they stand for. Reject words win: "accept-necessary" rejects. */
const REJECTS =
  /reject|refus|declin|den(y|ied)|disagree|disallow|disable(?!d)|opt[-_]?out|nec+es+ar|nes+es+ar|essential|required|mandatory|minim(al|um)|technical|functional|without|(not|dont|doesnt)[-_]?(accept|sell|consent|agree|allow)|withdraw|revoke|ablehn|notwendig|erforderlich|technisch|weiger|afwijz|avvis|afvis|odrzu|odm[ií]t|rechaz|rifiut|rejeit|recus|n[oø]dvend|n[oö]dv[aä]nd|strict|accept[-_]?(no|0|false)|\bonly\b(?!-(child|of))|only(?=[A-Z_])|(?<=[a-z_])Only/i;
const ACCEPTS =
  /ac+ept|ak[cz]ept|agree|allow|approv|grant|enable|opt[-_]?in|consent[-_]?(yes|all|given)|zustimm|einverst|zulass|erlaub|toesta|akkoord|godk[eä]n|godta|\bok(ay)?\b|btn-?ok|got[-_ ]?it|understand|understood|acknowledg|\ball\b|alles|\byes\b/i;
const CLOSES = /close|dismiss|schlie|schließ|fermer|cerrar|chiudi|sluit|\bhide|\bcross\b/i;
const SAVES = /sav(e|ing)|submit|selec|choice|confirm|\bset\b|update|apply|store|speicher|auswahl|some|partial|current|custom/i;
const OPENS =
  /setting|prefer|custom|manage|option|config|detail|adjust|personali|edit|more|open|show|einstell|instell|param[eè]tr|ustaw|purpose|learn|choose|trigger|change|link/i;
const TOGGLES = /toggle|switch|checkbox|radio|slider/i;
/** On for sure, so that a click turns it off, or an answer that says no. */
const IS_ON = /:checked|checked=['"]?(true|checked)|\[checked\]|--on\b|\.(is-)?(on|active|enabled)\b|value=['"]?(0|false|no|off|deny|denied)\b/i;

/** Splits at commas that aren't inside brackets or quotes. */
export function alternatives(selector) {
  const parts = [""];
  let depth = 0;
  let quote = "";
  for (let at = 0; at < selector.length; at++) {
    const letter = selector[at];
    if (letter === "\\") {
      parts[parts.length - 1] += letter + (selector[++at] ?? "");
      continue;
    }
    if (quote) quote = letter === quote ? "" : quote;
    else if (letter === '"' || letter === "'") quote = letter;
    else if (letter === "(" || letter === "[") depth++;
    else if (letter === ")" || letter === "]") depth--;
    if (letter === "," && depth === 0 && !quote) parts.push("");
    else parts[parts.length - 1] += letter;
  }
  return parts.map((part) => part.trim()).filter(Boolean);
}

/** Cuts out `:name(…)`, whatever is nested in it, and hands its inside over. */
export function without(selector, names, found = () => {}) {
  let left = "";
  for (let at = 0; at < selector.length; at++) {
    const name = names.find((name) => selector.startsWith(`:${name}(`, at));
    if (!name) {
      left += selector[at];
      continue;
    }
    const start = at + name.length + 2;
    let depth = 1;
    for (at = start; depth > 0 && at < selector.length; at++) {
      if (selector[at] === "(") depth++;
      if (selector[at] === ")") depth--;
    }
    at--;
    found(selector.slice(start, at));
  }
  return left;
}

export function compounds(selector) {
  const parts = [""];
  let depth = 0;
  for (const letter of selector) {
    if (letter === "[" || letter === "(") depth++;
    if (letter === "]" || letter === ")") depth--;
    if (depth === 0 && /[\s>+~]/.test(letter)) parts.push("");
    else parts[parts.length - 1] += letter;
  }
  return parts.filter(Boolean);
}

/** The names of what a selector ends at. A plain `button` or `span` borrows those of what is around it. */
export function target(selector) {
  if (selector.startsWith("xpath/")) return [selector];
  const chosen = [];
  const plain = without(without(selector, ["not", "has"]), ["is", "where"], (inside) => chosen.push(inside));
  const parts = compounds(plain);
  const named = parts.findLastIndex((part) => /[.#[]/.test(part));
  const end = parts.slice(Math.max(named, 0)).join(" ");
  return chosen.length > 0 ? chosen.flatMap(alternatives).map((one) => `${end} ${one}`) : [end];
}

/**
 * What a click on this does: `reject`, `save`, `open` (more choices), `untick`, `bad` when it could
 * accept or only closes the banner, and `unknown` when the names give no hint.
 */
export function meaning(selector, isInOptIn) {
  const kinds = target(selector).map((end) => {
    const accepts = ACCEPTS.test(end);
    if (IS_ON.test(end) && !(accepts && !TOGGLES.test(end))) return "untick";
    if (REJECTS.test(end)) return TOGGLES.test(end) ? "untick" : "reject";
    if (TOGGLES.test(end) || CLOSES.test(end)) return "bad";
    if (accepts) return SAVES.test(end) && !isInOptIn ? "save" : "bad";
    if (SAVES.test(end)) return "save";
    if (OPENS.test(end)) return "open";
    return isInOptIn ? "bad" : "unknown";
  });
  return kinds.find((kind) => kind === "bad") ?? kinds.find((kind) => kind === "unknown") ?? kinds[0];
}
