import { letterIn } from "@islnd/ui";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Field } from "../../controls/Field";

type Props = { letter: string; onChange: (letter: string) => void };

export function LetterPanel({ letter, onChange }: Props) {
  const { t } = useTranslation();
  const [isRefused, setRefused] = useState(false);

  function type(text: string) {
    const last = letterIn([...text.trim().normalize("NFC")].at(-1) ?? "");
    setRefused(!last && text.trim() !== "");
    if (last) onChange(last);
  }

  return (
    <div className="letter">
      <Field label={t("icon.letter")} value={letter} onFocus={(event) => event.target.select()} onChange={type} />
      {isRefused && (
        <p className="failure" role="alert">
          {t("icon.noLetter")}
        </p>
      )}
    </div>
  );
}
