import type { PreparedPicture } from "@islnd/ui";
import { useTranslation } from "react-i18next";
import { Switch } from "../../controls/Switch";

type Fit = PreparedPicture["fit"];
type Props = { picture: PreparedPicture; fit: Fit; onFit: (fit: Fit) => void };

/** Only there for pictures that look right either way. */
export function FillSwitch({ picture, fit, onFit }: Props) {
  const { t } = useTranslation();
  if (!picture.canFill) return null;
  return <Switch label={t("icon.fill")} isOn={fit === "fill"} onChange={(isOn) => onFit(isOn ? "fill" : "inset")} />;
}
