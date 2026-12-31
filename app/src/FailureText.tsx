import { useTranslation } from "react-i18next";
import type { Failure } from "./bindings";

export function FailureText({ failure }: { failure: Failure }) {
  const { t } = useTranslation();
  return (
    <div className="failure" role="alert">
      <p>{t(`errors.${failure.code}`)}</p>
      {failure.detail && (
        <details>
          <summary tabIndex={0}>{t("actions.details")}</summary>
          <p className="is-selectable">{failure.detail}</p>
        </details>
      )}
    </div>
  );
}
