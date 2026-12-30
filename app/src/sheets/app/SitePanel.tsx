import { Button } from "@islnd/glass";
import type { PreparedPicture } from "@islnd/ui";
import { useTranslation } from "react-i18next";
import { readAddress } from "../../address";
import type { AppDraft } from "../../hooks/useAppDraft";
import { FillSwitch } from "./FillSwitch";

type Props = { draft: AppDraft; onFit: (fit: PreparedPicture["fit"]) => void };

export function SitePanel({ draft, onFit }: Props) {
  const { t } = useTranslation();
  const { looked, sources, host, icon, choice } = draft;
  const { site } = sources;
  if (!sources.kept && !readAddress(draft.address)) return <p className="panel">{t("site.noAddress")}</p>;
  const isLooking = Boolean(looked?.isLooking);
  const state = isLooking ? "looking" : site || icon.from === "preset" ? "found" : icon.from === "kept" ? "kept" : "none";
  return (
    <div className="panel">
      <p role="status">{t(`site.${state}`, { host })}</p>
      <Button
        aria-disabled={isLooking}
        onClick={() => !isLooking && void draft.site.look(draft.address)}
      >
        {t("site.again")}
      </Button>
      {site && <FillSwitch picture={site} fit={choice.siteFit ?? site.fit} onFit={onFit} />}
    </div>
  );
}
