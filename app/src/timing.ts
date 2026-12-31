/** How long something may take before the page says that it is working on it. */
export const saySoAfter = 1000;

/** The least time a state is shown, so that it doesn't flash by. */
export const shortest = 250;

/**
 * How long making an app may wait for the site's name and icon. The core gives a page 2.5 seconds
 * and an icon one more.
 */
export const longestWait = 3500;

/** How long after islnd opened it looks for an update by itself. */
export const lookAfter = 5000;

export const pause = (time: number) => new Promise<void>((resolve) => setTimeout(resolve, time));
