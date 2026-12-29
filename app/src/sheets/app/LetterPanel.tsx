import { letterIn } from "@islnd/ui";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Field } from "../../controls/Field";

type Props = {
  letter: string;
  /** Null goes back to the first letter of the name. */
  onChange: (letter: string | null) => void;
};

export function LetterPanel({ letter, onChange }: Props) {
  const { t } = useTranslation();
  const [isRefused, setRefused] = useState(false);
  const [composing, setComposing] = useState<string | null>(null);

  function type(text: string) {
    const typed = [...text.trim().normalize("NFC")].at(-1);
    const last = typed ? letterIn(typed) : null;
    setRefused(Boolean(typed) && !last);
    if (last || !typed) onChange(last);
  }

  return (
    <div className="letter">
      <Field
        label={t("icon.letter")}
        value={composing ?? letter}
        onFocus={(event) => event.target.select()}
        onChange={(text, { nativeEvent }) => {
          if ((nativeEvent as InputEvent).isComposing) setComposing(text);
          else type(text);
        }}
        onCompositionEnd={(event) => {
          setComposing(null);
          type(event.currentTarget.value);
        }}
      />
      {isRefused && (
        <p className="failure" role="alert">
          {t("icon.noLetter")}
        </p>
      )}
    </div>
  );
}
