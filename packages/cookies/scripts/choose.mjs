import { alternatives, meaning } from "./words.mjs";

/** A step that never succeeds, so the rule stops there and the banner stays. */
export const STOP = Object.freeze({ any: Object.freeze([]) });
const CLICKS = ["click", "waitForThenClick"];
const STYLES = ["hide", "stylesheet", "setStyle", "addStyle", "removeClass"];

const isStop = (step) => Array.isArray(step.any) && step.any.length === 0;
const last = (selector) => (Array.isArray(selector) ? selector.at(-1) : selector);

function clicked(steps = []) {
  return steps.flatMap((step) => [
    ...CLICKS.filter((kind) => step[kind]).flatMap((kind) => alternatives(last(step[kind]))),
    ...clicked(step.then),
    ...clicked(step.else),
    ...clicked(step.any),
  ]);
}

export function uses(steps, names) {
  return (steps ?? []).some(
    (step) =>
      names.some((name) => step[name] !== undefined) ||
      uses(step.if && [step.if], names) ||
      uses(step.then, names) ||
      uses(step.else, names) ||
      uses(step.any, names),
  );
}

/** Leaves out the parts of a click that don't reject, and notes what the rest does. */
function cleanClick(step, kind, path) {
  const selector = step[kind];
  const kinds = new Map(alternatives(last(selector)).map((one) => [one, meaning(one, path.optIn.has(one))]));
  const allowed = ["reject", "open", "untick", ...(path.hasUnticked ? ["save"] : []), ...(path.isStrict ? ["unknown"] : [])];
  const good = [...kinds].filter(([, kind]) => allowed.includes(kind));
  if (good.length === 0) return null;
  const rejects = ([, kind]) => ["reject", "save", "unknown"].includes(kind);
  path.hasUnticked ||= good.some(([, kind]) => kind === "untick");
  path.hasRejected ||= good.every(rejects) && !step.optional;
  path.mayReject ||= good.some(rejects);
  if (good.length === kinds.size) return step;
  const list = good.map(([one]) => one).join(", ");
  return { ...step, [kind]: Array.isArray(selector) ? [...selector.slice(0, -1), list] : list };
}

function cleanStep(step, path) {
  if (step.eval || STYLES.some((name) => step[name] !== undefined)) return null;
  const kind = CLICKS.find((name) => step[name]);
  if (kind) return cleanClick(step, kind, path);
  if (step.any) {
    const branches = step.any.map((one) => branch([one], path)).filter(({ steps }) => !isStop(steps[0]));
    if (branches.length === 0) return null;
    merge(path, branches);
    return { ...step, any: branches.map(({ steps }) => steps[0]) };
  }
  if (step.if) {
    const branches = [branch(step.then, path), branch(step.else ?? [], path)];
    if (branches.every(({ steps }) => steps[0] && isStop(steps[0]))) return null;
    merge(path, branches.filter(({ steps }) => !(steps[0] && isStop(steps[0]))));
    const [then, otherwise] = branches.map(({ steps }) => steps);
    return { ...step, then, ...(step.else && { else: otherwise }) };
  }
  return step;
}

const merge = (path, branches) => {
  path.hasUnticked ||= branches.some(({ path }) => path.hasUnticked);
  path.hasRejected ||= branches.every(({ path }) => path.hasRejected);
  path.mayReject ||= branches.some(({ path }) => path.hasRejected || path.mayReject);
};

function branch(steps, path) {
  const own = { ...path };
  return { steps: cleanSteps(steps, own), path: own };
}

/** Cuts a list of steps down to those that reject. If something in it can't be done, all of it isn't. */
function cleanSteps(steps, path) {
  const kept = [];
  for (const step of steps) {
    const clean = cleanStep(step, path);
    if (clean) kept.push(clean);
    else if (STYLES.some((name) => step[name] !== undefined)) continue;
    else if (path.hasRejected) {
      if (step.optional) continue;
      break;
    } else if (step.optional && !uses([step], [...CLICKS, "eval"])) continue;
    else {
      path.hasRejected = path.mayReject = false;
      return [STOP];
    }
  }
  return kept.length > 0 || steps.length === 0 ? kept : [STOP];
}

/**
 * Why a rule is left out, or the rule with only what rejects. With `needsLabel`, nothing in the rule
 * says what its buttons do, so the buttons' own words have to.
 */
export function choose(rule) {
  if (rule.name.startsWith("auto_")) return { reason: "generated" };
  if (rule.cosmetic) return { reason: "hides" };
  if (uses(rule.detectCmp, ["eval"]) || uses(rule.detectPopup, ["eval"])) return { reason: "code" };
  for (const isStrict of [false, true]) {
    const path = { isStrict, optIn: new Set(clicked(rule.optIn)), hasUnticked: false, hasRejected: false, mayReject: false };
    const optOut = cleanSteps(rule.optOut, path);
    if (isStop(optOut[0]) || !path.mayReject) continue;
    const { name, runContext, intermediate, minimumRuleStepVersion, detectCmp, detectPopup } = rule;
    const chosen = { name, runContext, intermediate, minimumRuleStepVersion, detectCmp, detectPopup, optOut, optIn: [] };
    return { rule: chosen, isTrimmed: JSON.stringify(optOut) !== JSON.stringify(rule.optOut), needsLabel: isStrict };
  }
  return { reason: uses(rule.optOut, ["eval"]) ? "code" : "accepts" };
}
