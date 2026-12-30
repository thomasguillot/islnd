import { Switch as GlassSwitch } from "@islnd/glass";
import { useId, type ReactNode } from "react";

type Props = {
  label: string;
  hint?: string;
  isOn: boolean;
  /** Not available at all, as opposed to not right now. */
  isDisabled?: boolean;
  isBusy?: boolean;
  onChange?: (isOn: boolean) => void;
  /** What can be done about the hint. */
  action?: ReactNode;
};

export function Switch({ label, hint, isOn, isDisabled, isBusy, onChange, action }: Props) {
  const id = useId();
  return (
    <div className="switch-row">
      <div className="switch-line">
        <label htmlFor={id}>{label}</label>
        {hint && <p id={`${id}-hint`}>{hint}</p>}
        <GlassSwitch
          id={id}
          isOn={isOn}
          isDisabled={isDisabled}
          isBusy={isBusy}
          describedBy={hint && `${id}-hint`}
          onChange={onChange}
        />
      </div>
      {action}
    </div>
  );
}
