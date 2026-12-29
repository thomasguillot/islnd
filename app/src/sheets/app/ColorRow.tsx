import { sampleOf, tileColors, type TileColor } from "@islnd/ui";
import { useId } from "react";
import { useTranslation } from "react-i18next";

type Props = { color: TileColor; onChange: (color: TileColor) => void };

export function ColorRow({ color, onChange }: Props) {
  const { t } = useTranslation();
  const group = useId();
  return (
    <div role="radiogroup" aria-labelledby={group}>
      <p id={group} className="label">
        {t("icon.color")} <span>{t(`colors.${color}`)}</span>
      </p>
      <div className="colors">
        {tileColors.map((one) => (
          <input
            key={one}
            type="radio"
            name={group}
            className={["white", "graphite"].includes(one) ? "swatch is-neutral" : "swatch"}
            tabIndex={one === color ? 0 : -1}
            style={{ backgroundColor: sampleOf(one) }}
            aria-label={t(`colors.${one}`)}
            title={t(`colors.${one}`)}
            checked={one === color}
            onChange={() => onChange(one)}
          />
        ))}
      </div>
    </div>
  );
}
