import { useTranslation } from "react-i18next";
import type { App, Library } from "../bindings";
import { useGridKeys } from "../hooks/useGridKeys";
import type { Opening } from "../hooks/useOpening";
import { AppItem } from "./AppItem";
import type { MenuPlace } from "./AppMenu";
import { NewTile } from "./NewTile";
import { PlainItem } from "./PlainItem";

type Props = {
  library: Library;
  openings: Record<string, Opening>;
  menuFor: string | null;
  onPress: (app: App, from: HTMLElement) => void;
  onMenu: (app: App, from: HTMLElement, place: MenuPlace) => void;
  onDismiss: (app: App) => void;
  onNew: (from: HTMLElement) => void;
};

export function AppGrid({ library, openings, menuFor, onPress, onMenu, onDismiss, onNew }: Props) {
  const { t } = useTranslation();
  const { apps, iconSet } = library;
  const { listProps, tabIndexOf } = useGridKeys(apps.length + 1);
  return (
    <>
      <h1 className="for-screen-readers">{t("grid.title")}</h1>
      <ul className="grid" role="list" aria-label={t("grid.title")} {...listProps}>
        {apps.map((app, index) => (
          <AppItem
            key={app.id}
            app={app}
            iconSet={iconSet}
            tabIndex={tabIndexOf(index)}
            opening={openings[app.id]}
            hasMenu={menuFor === app.id}
            onPress={(from) => onPress(app, from)}
            onMenu={(from, place) => onMenu(app, from, place)}
            onDismiss={() => onDismiss(app)}
          />
        ))}
        <PlainItem name={t("grid.newApp")} tile={<NewTile />} tabIndex={tabIndexOf(apps.length)} onPress={onNew} />
      </ul>
    </>
  );
}
