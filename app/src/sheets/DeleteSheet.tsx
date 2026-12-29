import { useTranslation } from "react-i18next";
import { deleteApp, type App, type IconSet } from "../bindings";
import { FailureText } from "../FailureText";
import { useWork } from "../hooks/useWork";
import { problemOf } from "../problems";
import { Sheet } from "./Sheet";

type Props = { app: App; iconSet: IconSet; refresh: () => Promise<void>; onClose: () => void };

export function DeleteSheet({ app, iconSet, refresh, onClose }: Props) {
  const { t } = useTranslation();
  const problem = problemOf(app);
  const isAlreadyGone = problem !== null && problem !== "broken";
  const { run, isBusy, isSlow, mustQuit, failure } = useWork(app.id, async () => {
    try {
      await deleteApp(app.id, isAlreadyGone);
    } catch (error) {
      await refresh();
      throw error;
    }
    await refresh();
    onClose();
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
        <button type="button" className="button is-delete" tabIndex={0} aria-disabled={isBusy} onClick={run}>
          {t(label)}
        </button>
      </div>
    </Sheet>
  );
}
