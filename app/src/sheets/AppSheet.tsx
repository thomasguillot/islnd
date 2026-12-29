import { presetPicture, type Preset } from "@islnd/ui";
import { useTranslation } from "react-i18next";
import type { App, IconSet } from "../bindings";
import { Sheet } from "./Sheet";

export type AppSheetProps = {
  /** The app to change, or null to make one. */
  app: App | null;
  preset: Preset | null;
  iconSet: IconSet;
  refresh: () => Promise<void>;
  onDelete: () => void;
  onClose: () => void;
};

export function AppSheet({ app, preset, iconSet, onClose }: AppSheetProps) {
  const { t } = useTranslation();
  const icon = app
    ? { picture: app.icon, set: iconSet }
    : { picture: preset && presetPicture(preset) };
  return (
    <Sheet
      title={app ? t("sheet.settings", { name: app.name }) : (preset?.name ?? t("sheet.newApp"))}
      icon={icon}
      onClose={onClose}
    >
      <div className="actions">
        <button type="button" className="button" tabIndex={0} data-autofocus onClick={onClose}>
          {t("actions.close")}
        </button>
      </div>
    </Sheet>
  );
}
