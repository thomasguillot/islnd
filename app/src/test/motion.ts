/** Stands in for the system's Reduce motion setting, which can change at any time. */
const listeners = new Set<() => void>();
let isReduced = false;

window.matchMedia = (media) =>
  ({
    media,
    get matches() {
      return media.includes("prefers-reduced-motion: reduce") && isReduced;
    },
    addEventListener: (_: string, run: () => void) => void listeners.add(run),
    removeEventListener: (_: string, run: () => void) => void listeners.delete(run),
  }) as unknown as MediaQueryList;

export function setReducedMotion(value: boolean) {
  isReduced = value;
  for (const run of [...listeners]) run();
}

// React looks for this once, when it loads, to choose the name of the event it listens to.
window.AnimationEvent ??= class extends Event {} as unknown as typeof AnimationEvent;
