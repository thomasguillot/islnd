import type { ComponentProps } from "react";
import { ground } from "./ground";
import { GlassInput } from "./kit.js";

type Props = Omit<ComponentProps<"input">, "size" | "onSelect" | "className" | "value" | "onChange"> & {
  /** Left out, the field keeps its own value, from `defaultValue`. */
  value?: string;
  onChange?: (value: string, event: Event | undefined) => void;
  /** How much white it has, for a field that isn't on a sheet. */
  white?: number;
};

const onSheet = { surface: "frosted", backdrop: ground } as const;
const optics = { saturation: 1, inner: 0.35, mirror: 0, shadow: 0.35 };

export function TextField({ onChange, white, ...rest }: Props) {
  return (
    <GlassInput
      {...(white === undefined ? onSheet : { surface: "liquid", tint: white, optics })}
      clearable={false}
      className="glass-field w-full"
      // React misses changes that the kit's own watch on the field sees.
      onValueChange={(value, { event }) => onChange?.(value, event)}
      {...rest}
    />
  );
}
