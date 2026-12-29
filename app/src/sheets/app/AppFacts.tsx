import { useTranslation } from "react-i18next";
import type { App } from "../../bindings";
import { FailureText } from "../../FailureText";
import type { AppDraft } from "../../hooks/useAppDraft";
import { formatSize, formatTime } from "./format";

type Props = { app: App; about: AppDraft["about"]; isBusy: boolean; onClear: () => void };

/** What there is to know about an app that was made before. */
export function AppFacts({ app, about: { details, failure }, isBusy, onClear }: Props) {
  const { t, i18n } = useTranslation();
  const size = details?.dataSize;
  return (
    <>
      <dl className="facts">
        <dt>{t("facts.lastOpened")}</dt>
        <dd>
          {app.open
            ? t("facts.openNow")
            : app.lastOpened === null
              ? t("facts.neverOpened")
              : formatTime(app.lastOpened, i18n.language)}
        </dd>
        <dt>{t("facts.data")}</dt>
        <dd>
          {size === undefined ? (failure ? "" : t("facts.reading")) : size ? formatSize(size, i18n.language) : t("facts.noData")}
          <button
            type="button"
            className="button is-small"
            tabIndex={0}
            aria-disabled={isBusy}
            onClick={() => !isBusy && onClear()}
          >
            {t("facts.clear")}
          </button>
        </dd>
      </dl>
      {failure && <FailureText failure={failure} />}
    </>
  );
}
