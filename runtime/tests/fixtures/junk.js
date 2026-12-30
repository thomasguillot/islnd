// Sends every handler what can't be turned into an object for the app.
const junk = () => {
  const loop = {};
  loop.loop = loop;
  const values = [undefined, Symbol(), null, () => {}, document, 1n, NaN, loop, new Map([[loop, 1]]), [undefined], "", "\ud800", "a\udc00b"];
  let sent = 0;
  for (const name of ["ipc", "islndNotifications", "islnd", "external"]) {
    for (const value of values) {
      try {
        webkit.messageHandlers[name].postMessage(value)?.catch?.(() => {});
        sent += 1;
      } catch {}
    }
  }
  return sent;
};
