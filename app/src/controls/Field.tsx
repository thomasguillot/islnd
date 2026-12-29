import { useId, type ChangeEvent, type InputHTMLAttributes } from "react";
import type { Failure } from "../bindings";
import { FailureText } from "../FailureText";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "onChange" | "value"> & {
  label: string;
  value: string;
  failure?: Failure | null;
  onChange: (value: string, event: ChangeEvent<HTMLInputElement>) => void;
  "data-autofocus"?: boolean;
};

/** A text field with its label above and what is wrong with it below. */
export function Field({ label, failure, onChange, ...input }: Props) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <input
        type="text"
        autoComplete="off"
        autoCorrect="off"
        autoCapitalize="off"
        spellCheck={false}
        {...input}
        id={id}
        className="text-field"
        aria-invalid={failure ? true : undefined}
        aria-describedby={failure ? `${id}-failure` : undefined}
        onChange={(event) => onChange(event.target.value, event)}
      />
      {failure && (
        <div id={`${id}-failure`}>
          <FailureText failure={failure} />
        </div>
      )}
    </div>
  );
}
