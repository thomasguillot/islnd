import { useTranslation } from "react-i18next";
import type { Failure } from "../bindings";
import { FailureText } from "../FailureText";

type Props = { failure: Failure; onRetry: () => void; onDismiss: () => void };

export function OpenFailure({ failure, onRetry, onDismiss }: Props) {
  const { t } = useTranslation();
  return (
    <div className="open-failure">
      <FailureText failure={failure} />
      <div className="actions">
        <button type="button" className="button is-small" tabIndex={0} onClick={onRetry}>
          {t("actions.tryAgain")}
        </button>
        <button type="button" className="button is-small" tabIndex={0} onClick={onDismiss}>
          {t("actions.close")}
        </button>
      </div>
    </div>
  );
}
