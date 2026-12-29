import type { PreparedPicture } from "@islnd/ui";
import { useTranslation } from "react-i18next";
import type { Failure } from "../../bindings";
import { FailureText } from "../../FailureText";
import { useSlow } from "../../hooks/useSlow";
import { FillSwitch } from "./FillSwitch";

type Props = {
  picture: PreparedPicture | null;
  /** The app already has a picture, which can be replaced but not changed. */
  isKept: boolean;
  isTaking: boolean;
  failure: Failure | null;
  onChoose: () => void;
  onFit: (fit: PreparedPicture["fit"]) => void;
};

export function PicturePanel({ picture, isKept, isTaking, failure, onChoose, onFit }: Props) {
  const { t } = useTranslation();
  const isSlow = useSlow(isTaking);
  return (
    <div className="panel">
      {isKept && <p>{t("icon.keptPicture")}</p>}
      <button type="button" className="button" tabIndex={0} onClick={onChoose}>
        {t("icon.chooseFile")}
      </button>
      <p className="hint">{t("icon.dropHint")}</p>
      <p role="status">{isSlow && t("icon.gettingPicture")}</p>
      {failure && !isTaking && <FailureText failure={failure} />}
      {picture && <FillSwitch picture={picture} fit={picture.fit} onFit={onFit} />}
    </div>
  );
}
