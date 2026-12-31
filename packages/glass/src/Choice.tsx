import type { ReactNode } from "react";
import { GlassTabs } from "./kit.js";

type Props<T extends string> = {
  label: string;
  options: readonly { value: T; label: string; icon?: ReactNode }[];
  value: T;
  onChange: (value: T) => void;
};

/** One of a few, side by side. */
export function Choice<T extends string>({ label, options, value, onChange }: Props<T>) {
  return (
    <GlassTabs
      aria-label={label}
      options={options}
      value={value}
      onValueChange={onChange}
      className="glass-choice"
      highlightClassName="glass-chosen"
    />
  );
}
