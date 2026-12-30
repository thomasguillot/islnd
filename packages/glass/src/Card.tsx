import type { HTMLAttributes, Ref } from "react";
import { GlassCard, PANEL_DARK, surfaceCard } from "./kit.js";
import { useSolid } from "./mac";

export function Card({ className = "", ...props }: HTMLAttributes<HTMLDivElement> & { ref?: Ref<HTMLDivElement> }) {
  useSolid();
  return <GlassCard {...surfaceCard(PANEL_DARK.controls)} {...props} className={`glass-card ${className}`} />;
}
