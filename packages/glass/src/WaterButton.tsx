import { useMemo, type AnchorHTMLAttributes } from "react";
import { GLOW, GLOW_SMALL, GlassButton } from "./kit.js";
import { solid, useQuery } from "./query";

type Props = AnchorHTMLAttributes<HTMLAnchorElement> & { kind: "white" | "clear" };

// The kit's own light of a press is so strong that a white label is lost in it.
for (const glow of [GLOW, GLOW_SMALL]) glow.amount = 0.12;

const calm = { mirror: 0, pointerLight: false } as const;

// The kit takes a color for how much of the water it hides. With Reduce transparency that is all of it.
const looks = {
  white: { tint: 1, solid: "#ffffff", optics: { ...calm, tintColor: "#ffffff", inner: 0.2, reflection: 0, caustic: 0, shadow: 2 } },
  clear: {
    tint: 0.1,
    solid: "#0f5061",
    optics: { ...calm, tintColor: "#c8f1f3", inner: 0, rim: 2, refraction: 2, saturation: 1.15, borderColor: "#ffffff", borderAlpha: 0.45 },
  },
} as const;

/** A link that lies on the sea. The kit's `glass-measure` event makes it look at the water again. */
export function WaterButton({ kind, className = "", ...rest }: Props) {
  const isSolid = useQuery(solid);
  const { tint, solid: cover, optics } = looks[kind];
  const shown = useMemo(() => (isSolid ? { ...optics, tintColor: cover } : optics), [isSolid, cover, optics]);
  return (
    <GlassButton asChild tint={isSolid ? 1 : tint} optics={shown} pull={false} backdrop=".water">
      <a {...rest} className={`is-${kind} ${className}`} />
    </GlassButton>
  );
}
