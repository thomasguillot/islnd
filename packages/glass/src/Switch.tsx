import type { SyntheticEvent } from "react";
import { GlassSwitch } from "./kit.js";
import { useStillness } from "./mac";

type Props = {
  id: string;
  isOn: boolean;
  isDisabled?: boolean;
  /** Can't be changed right now, but keeps focus. */
  isBusy?: boolean;
  describedBy?: string;
  onChange?: (isOn: boolean) => void;
};

export function Switch({ id, isOn, isDisabled, isBusy, describedBy, onChange }: Props) {
  const isStill = useStillness();
  const hold = (event: SyntheticEvent) => {
    if (!isBusy) return;
    event.preventDefault();
    event.stopPropagation();
  };
  return (
    <span className="glass-switch" onPointerDownCapture={hold} onClickCapture={hold}>
      <GlassSwitch
        label=""
        size="sm"
        lensScale={isStill ? 1 : undefined}
        checked={isOn}
        disabled={isDisabled}
        onChange={(isNowOn) => onChange?.(isNowOn)}
        control={{ id, tabIndex: 0, "aria-describedby": describedBy, "aria-disabled": isBusy || undefined }}
      />
    </span>
  );
}
