const last = new Map<string, Promise<unknown>>();

/** One change to an app at a time: a draft holds all of an app, so of two at once one would be lost. */
export async function inTurn<Result>(id: string, change: () => Promise<Result>): Promise<Result> {
  const turn = Promise.resolve(last.get(id)).then(change);
  const settled = turn.catch(() => undefined);
  last.set(id, settled);
  void settled.then(() => last.get(id) === settled && last.delete(id));
  return turn;
}
