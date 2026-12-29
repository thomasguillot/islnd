import { useState } from "react";
import { useReducedMotion } from "../hooks/useReducedMotion";

/** Rests on the empty page and rolls away once, when the first app is there. */
export function Ball({ apps }: { apps: number }) {
  const isStill = useReducedMotion();
  const [before, setBefore] = useState(apps);
  const [isRolling, setRolling] = useState(false);

  if (apps !== before) {
    setBefore(apps);
    setRolling(before === 0 && !isStill);
  }
  if (isRolling && isStill) setRolling(false);
  if (apps > 0 && !isRolling) return null;

  return (
    <div className="ground" aria-hidden>
      <div className={isRolling ? "ball is-rolling" : "ball"} onAnimationEnd={() => setRolling(false)} />
    </div>
  );
}
