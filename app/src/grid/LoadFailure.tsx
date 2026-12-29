import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Failure } from "../bindings";
import { FailureText } from "../FailureText";
import { pause, shortest } from "../timing";

export function LoadFailure({ failure, onRetry }: { failure: Failure; onRetry: () => Promise<void> }) {
  const { t } = useTranslation();
  const [tries, setTries] = useState(0);
  const [isTrying, setTrying] = useState(false);

  async function retry() {
    if (isTrying) return;
    setTrying(true);
    await Promise.all([onRetry(), pause(shortest)]);
    setTrying(false);
    setTries((before) => before + 1);
  }

  return (
    <div className="load-failure">
      <h1 className="for-screen-readers">{t("grid.title")}</h1>
      <FailureText key={tries} failure={failure} />
      <button type="button" className="button" tabIndex={0} aria-disabled={isTrying} onClick={retry}>
        {t(isTrying ? "actions.trying" : "actions.tryAgain")}
      </button>
    </div>
  );
}
