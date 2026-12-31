import { useTranslation } from "react-i18next";
import { deleteApp, type App, type IconSet } from "../bindings";
import { problemOf } from "../problems";
import { ConfirmSheet } from "./ConfirmSheet";

type Props = {
  app: App;
  iconSet: IconSet;
  refresh: () => Promise<void>;
  onDeleted: (leftovers: string[]) => void;
  onClose: () => void;
};

export function DeleteSheet({ app, iconSet, refresh, onDeleted, onClose }: Props) {
  const { t } = useTranslation();
  const problem = problemOf(app);
  const removeDataAnyway = problem !== null && problem !== "broken";

  async function change() {
    try {
      onDeleted((await deleteApp(app.id, removeDataAnyway)).leftovers);
    } catch (error) {
      await refresh();
      throw error;
    }
  }

  return (
    <ConfirmSheet
      app={app}
      iconSet={iconSet}
      title={app.name ? t("delete.title", { name: app.name }) : t("delete.titleUnnamed")}
      text={t(problem === "missing" ? "delete.textMissing" : "delete.text")}
      labels={{ confirm: t("delete.confirm"), quitFirst: t("delete.quitFirst"), working: t("delete.working") }}
      change={change}
      onClose={onClose}
    />
  );
}
