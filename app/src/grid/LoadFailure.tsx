import { useTranslation } from "react-i18next";
import type { Failure } from "../bindings";
import { FailureText } from "../FailureText";

export function LoadFailure({ failure, onRetry }: { failure: Failure; onRetry: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="load-failure">
      <h1 className="for-screen-readers">{t("grid.title")}</h1>
      <FailureText failure={failure} />
      <button type="button" className="button" tabIndex={0} onClick={onRetry}>
        {t("actions.tryAgain")}
      </button>
    </div>
  );
}
