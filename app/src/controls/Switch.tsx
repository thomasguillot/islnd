import { useId } from "react";

type Props = {
  label: string;
  hint?: string;
  isOn: boolean;
  /** Not available at all, as opposed to not right now. */
  isDisabled?: boolean;
  isBusy?: boolean;
  onChange?: (isOn: boolean) => void;
};

export function Switch({ label, hint, isOn, isDisabled, isBusy, onChange }: Props) {
  const id = useId();
  return (
    <div className="switch-row">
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
  );
}
