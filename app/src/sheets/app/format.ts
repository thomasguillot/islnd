const units = ["kilobyte", "megabyte", "gigabyte", "terabyte"];

/** In steps of 1,000, as the Finder counts. */
export function formatSize(bytes: number, language: string): string {
  let size = bytes / 1000;
  let unit = 0;
  while (size >= 999.5 && unit < units.length - 1) {
    size /= 1000;
    unit += 1;
  }
  const digits = unit === 0 ? 0 : 1;
  const format = new Intl.NumberFormat(language, { style: "unit", unit: units[unit], maximumFractionDigits: digits });
  return format.format(unit === 0 ? Math.max(1, size) : size);
}

export const formatTime = (seconds: number, language: string) =>
  new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short" }).format(seconds * 1000);

/** The day and month, with the year once that isn't this one. */
export function formatDay(seconds: number, language: string): string {
  const day = new Date(seconds * 1000);
  const year = day.getFullYear() === new Date().getFullYear() ? undefined : "numeric";
  return new Intl.DateTimeFormat(language, { day: "numeric", month: "short", year }).format(day);
}
