import { presetPicture, presets, type Preset } from "@islnd/ui";
import { useTranslation } from "react-i18next";
import { useGridKeys } from "../hooks/useGridKeys";
import { NewTile } from "./NewTile";
import { PlainItem } from "./PlainItem";
import { Tile } from "./Tile";

const suggested = presets.slice(0, 4).map((preset) => ({ preset, picture: presetPicture(preset) }));

export function FirstLaunch({ onNew }: { onNew: (from: HTMLElement, preset?: Preset) => void }) {
  const { t } = useTranslation();
  const { listProps, tabIndexOf } = useGridKeys(suggested.length + 1);
  return (
    <>
      <div className="welcome">
        <h1>{t("firstLaunch.title")}</h1>
        <p>{t("firstLaunch.text")}</p>
      </div>
      <ul className="grid" role="list" aria-label={t("firstLaunch.title")} {...listProps}>
        {suggested.map(({ preset, picture }, index) => (
          <PlainItem
            key={preset.slug}
            name={preset.name}
            tile={<Tile picture={picture} />}
            tabIndex={tabIndexOf(index)}
            onPress={(from) => onNew(from, preset)}
          />
        ))}
        <PlainItem
          name={t("firstLaunch.other")}
          tile={<NewTile />}
          tabIndex={tabIndexOf(suggested.length)}
          onPress={onNew}
        />
      </ul>
    </>
  );
}
