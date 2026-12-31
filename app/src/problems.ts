import type { App } from "./bindings";

export type Status = App["status"] | "broken" | "unknown";
export type Problem = Exclude<Status, "ok">;

export function problemOf(app: App): Problem | null {
  const status: Status = app.status;
  return status === "ok" ? null : status;
}

/** An app from a newer islnd opens like any other. */
export const keepsFromOpening = (app: App) => {
  const problem = problemOf(app);
  return problem !== null && problem !== "newer";
};

export const canRepair = (problem: Problem) => problem === "missing" || problem === "broken";

/** Damaged, unknown and newer apps have no settings that could be read. */
export const hasSettings = (app: App) => {
  const problem = problemOf(app);
  return !problem || canRepair(problem);
};
