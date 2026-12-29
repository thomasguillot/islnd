/** How long something may take before the page says that it is working on it. */
export const saySoAfter = 1000;

/** The least time a state is shown, so that it doesn't flash by. */
export const shortest = 250;

export const pause = (time: number) => new Promise<void>((resolve) => setTimeout(resolve, time));
