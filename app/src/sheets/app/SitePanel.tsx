import type { PreparedPicture } from "@islnd/ui";
import { useTranslation } from "react-i18next";
import type { AppDraft } from "../../hooks/useAppDraft";
import { FillSwitch } from "./FillSwitch";

type Props = { draft: AppDraft; onFit: (fit: PreparedPicture["fit"]) => void };

export function SitePanel({ draft, onFit }: Props) {
  const { t } = useTranslation();
  const { looked, sources, host, icon, choice } = draft;
  const { site } = sources;
  const isLooking = Boolean(looked?.isLooking);
  const state = isLooking ? "looking" : site || icon.from === "preset" ? "found" : icon.from === "kept" ? "kept" : "none";
  return (
    <div className="panel">
      <p role="status">{t(`site.${state}`, { host })}</p>
      <button
        type="button"
        className="button"
        tabIndex={0}
        aria-disabled={isLooking}
        onClick={() => !isLooking && void draft.site.look(draft.address)}
      >
        {t("site.again")}
      </button>
      {site && <FillSwitch picture={site} fit={choice.siteFit ?? site.fit} onFit={onFit} />}
    </div>
  );
}
