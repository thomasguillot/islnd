import { useTranslation } from "react-i18next";
import { useSlow } from "../hooks/useSlow";

/** Stands in for the grid until the apps are known. */
export function Waiting() {
  const { t } = useTranslation();
  const isSlow = useSlow(true);
  return (
    <p className="looking" role="status">
      {isSlow && t("grid.looking")}
    </p>
  );
}
