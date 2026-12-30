import { TextField } from "@islnd/glass";
import { useId, type InputHTMLAttributes } from "react";
import type { Failure } from "../bindings";
import { FailureText } from "../FailureText";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "onChange" | "value"> & {
  label: string;
  value: string;
  failure?: Failure | null;
  onChange: (value: string, event: Event | undefined) => void;
  "data-autofocus"?: boolean;
};

/** A text field with its label above and what is wrong with it below. */
export function Field({ label, failure, onChange, ...input }: Props) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <TextField
        autoComplete="off"
        autoCorrect="off"
        autoCapitalize="off"
        spellCheck={false}
        {...input}
        id={id}
        aria-invalid={failure ? true : undefined}
        aria-describedby={failure ? `${id}-failure` : undefined}
        onChange={onChange}
      />
      {failure && (
        <div id={`${id}-failure`}>
          <FailureText failure={failure} />
        </div>
      )}
    </div>
  );
}
