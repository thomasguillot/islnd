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
        <input
          id={id}
          type="checkbox"
          role="switch"
          className="switch"
          tabIndex={0}
          checked={isOn}
          disabled={isDisabled}
          aria-disabled={isBusy || undefined}
          aria-describedby={hint && `${id}-hint`}
          onChange={(event) => !isBusy && onChange?.(event.target.checked)}
        />
      </div>
      {action}
    </div>
  );
}
