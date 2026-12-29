import { useTranslation } from "react-i18next";
import { deleteApp, type App, type IconSet } from "../bindings";
import { FailureText } from "../FailureText";
import { useWork } from "../hooks/useWork";
import { problemOf } from "../problems";
import { Sheet } from "./Sheet";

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
  const { press, isBusy, isSlow, mustQuit, failure } = useWork({
    id: app.id,
    isOpen: app.open,
    change: async () => {
      try {
        onDeleted((await deleteApp(app.id, removeDataAnyway)).leftovers);
      } catch (error) {
        await refresh();
        throw error;
      }
    },
  });
  const label = isSlow ? "delete.working" : mustQuit ? "delete.quitFirst" : "delete.confirm";

  return (
    <Sheet
      title={app.name ? t("delete.title", { name: app.name }) : t("delete.titleUnnamed")}
      icon={{ picture: app.icon, set: iconSet }}
      canClose={!isBusy}
      onClose={onClose}
    >
      <p>{t(problem === "missing" ? "delete.textMissing" : "delete.text")}</p>
      {failure && <FailureText failure={failure} />}
      <div className="actions" aria-busy={isBusy}>
        <button
          type="button"
          className="button"
          tabIndex={0}
          data-autofocus
          aria-disabled={isBusy}
          onClick={() => !isBusy && onClose()}
        >
          {t("actions.cancel")}
        </button>
        <button type="button" className="button is-delete" tabIndex={0} aria-disabled={isBusy} onClick={press}>
          {t(label)}
        </button>
      </div>
    </Sheet>
  );
}
