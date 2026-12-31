const real = performance.now.bind(performance);
let ahead = 0;
performance.now = () => real() + ahead;

/** Lets time go by for what goes by the clock, without waiting. */
export const passTime = (milliseconds: number) => {
  ahead += milliseconds;
};
