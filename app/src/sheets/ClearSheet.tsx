import { useTranslation } from "react-i18next";
import { clearAppData, type App, type IconSet } from "../bindings";
import { ConfirmSheet } from "./ConfirmSheet";

type Props = { app: App; iconSet: IconSet; onCleared: () => void; onClose: () => void };

export function ClearSheet({ app, iconSet, onCleared, onClose }: Props) {
  const { t } = useTranslation();

  async function change() {
    await clearAppData(app.id);
    onCleared();
    onClose();
  }

  return (
    <ConfirmSheet
      app={app}
      iconSet={iconSet}
      title={t("clear.title", { name: app.name })}
      text={t("clear.text")}
      labels={{ confirm: t("clear.confirm"), quitFirst: t("clear.quitFirst"), working: t("clear.working") }}
      change={change}
      onClose={onClose}
    />
  );
}
