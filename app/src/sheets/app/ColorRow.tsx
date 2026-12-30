import { isCustomColor, sampleOf, tileColors, type Color, type HexColor } from "@islnd/ui";
import { useId, useRef } from "react";
import { useTranslation } from "react-i18next";
import { CustomColor } from "./CustomColor";

type Props = { color: Color; custom: HexColor | null; onChange: (color: Color) => void };

export function ColorRow({ color, custom, onChange }: Props) {
  const { t } = useTranslation();
  const group = useId();
  const isCustom = isCustomColor(color);
  const wasAskedFor = useRef(false);
  return (
    <>
      <div role="radiogroup" className="color-choice" aria-labelledby={group}>
        <p id={group} className="label">
          {t("icon.color")} <span>{t(isCustom ? "colors.custom" : `colors.${color}`)}</span>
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
          <input
            type="radio"
            name={group}
            className={isCustom ? "swatch is-neutral" : "swatch is-custom"}
            tabIndex={isCustom ? 0 : -1}
            style={isCustom ? { backgroundColor: color } : undefined}
            aria-label={t("colors.custom")}
            title={t("colors.custom")}
            checked={isCustom}
            onChange={() => {
              wasAskedFor.current = true;
              onChange(custom ?? (sampleOf(color) as HexColor));
            }}
          />
        </div>
      </div>
      {isCustom && <CustomColor color={color} isAskedFor={wasAskedFor.current} onChange={onChange} />}
    </>
  );
}
