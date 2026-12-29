import type { App } from "./bindings";

export type Status = App["status"] | "broken" | "unknown";
export type Problem = Exclude<Status, "ok">;

export function problemOf(app: App): Problem | null {
  const status: Status = app.status;
  return status === "ok" ? null : status;
}

export const canRepair = (problem: Problem) => problem === "missing" || problem === "broken";

/** Damaged and unknown apps have no settings left that could be read. */
export const hasSettings = (app: App) => {
  const problem = problemOf(app);
  return !problem || canRepair(problem);
};
