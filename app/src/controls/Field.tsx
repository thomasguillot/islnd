import { TextField } from "@islnd/glass";
import { useId, type InputHTMLAttributes } from "react";
import type { Failure } from "../bindings";
import { FailureText } from "../FailureText";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "onChange" | "value"> & {
  label: string;
  value: string;
  failure?: Failure | null;
  /** A quiet line under the field, announced when it appears. Empty keeps its place ready. */
  note?: string;
  onChange: (value: string, event: Event | undefined) => void;
  "data-autofocus"?: boolean;
};

/** A text field with its label above and what is wrong with it below. */
export function Field({ label, failure, note, onChange, ...input }: Props) {
  const id = useId();
  const describedBy = [failure && `${id}-failure`, note && `${id}-note`].filter(Boolean).join(" ");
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
        aria-describedby={describedBy || undefined}
        onChange={onChange}
      />
      {failure && (
        <div id={`${id}-failure`}>
          <FailureText failure={failure} />
        </div>
      )}
      {note !== undefined && (
        <p id={`${id}-note`} className="field-note" role="status">
          {note}
        </p>
      )}
    </div>
  );
}
