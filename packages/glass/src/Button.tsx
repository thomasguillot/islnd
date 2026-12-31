import type { ComponentProps } from "react";
import { GlassButton } from "./kit.js";
import { ground } from "./ground";

type Props = Omit<ComponentProps<"button">, "ref"> & {
  kind?: "plain" | "main" | "delete";
  isSmall?: boolean;
};

// The accent is a color of its own, and the kit shades that heavily.
const accent = { material: "tinted", optics: { inner: 0.3, reflection: 0.3 } } as const;
const clear = { surface: "frosted", backdrop: ground } as const;

export function Button({ kind = "plain", isSmall = false, className = "", onClick, ...rest }: Props) {
  return (
    <GlassButton
      {...(kind === "main" ? accent : clear)}
      size={isSmall ? "sm" : "md"}
      pull={false}
      tabIndex={0}
      className={`glass-button is-${kind} ${isSmall ? "is-small" : ""} ${className}`}
      // A promise would make the kit take over what the button says while it works.
      onClick={(event) => void onClick?.(event)}
      {...rest}
    />
  );
}
