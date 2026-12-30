import type { ComponentProps } from "react";
import { ground } from "./ground";
import { GlassInput } from "./kit.js";

type Props = Omit<ComponentProps<"input">, "size" | "onSelect" | "className" | "value" | "defaultValue" | "onChange"> & {
  value: string;
  onChange: (value: string, event: Event | undefined) => void;
};

export function TextField({ onChange, ...rest }: Props) {
  return (
    <GlassInput
      surface="frosted"
      backdrop={ground}
      clearable={false}
      className="glass-field w-full"
      // React misses changes that the kit's own watch on the field sees.
      onValueChange={(value, { event }) => onChange(value, event)}
      {...rest}
    />
  );
}
