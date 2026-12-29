import { useTranslation } from "react-i18next";
import { repairApp, type App, type IconSet } from "../bindings";
import { FailureText } from "../FailureText";
import { useWork } from "../hooks/useWork";
import { canRepair, type Problem } from "../problems";
import { Sheet } from "./Sheet";

type Props = {
  app: App;
  problem: Problem;
  iconSet: IconSet;
  refresh: () => Promise<void>;
  onDelete: () => void;
  onClose: () => void;
};

export function ProblemSheet({ app, problem, iconSet, refresh, onDelete, onClose }: Props) {
  const { t } = useTranslation();
  const { press, isBusy, isSlow, mustQuit, failure } = useWork({
    id: app.id,
    isOpen: app.open,
    change: async () => {
      await repairApp(app.id);
      await refresh();
      onClose();
    },
  });
  const label = isSlow ? "repair.working" : mustQuit ? "repair.quitFirst" : "repair.confirm";
  const isRepairable = canRepair(problem);

  return (
    <Sheet
      title={t(`problem.${problem}.title`, { name: app.name ?? t("grid.unnamed") })}
      icon={{ picture: app.icon, set: iconSet }}
      canClose={!isBusy}
      onClose={onClose}
    >
      <p>{t(`problem.${problem}.text`)}</p>
      {failure && <FailureText failure={failure} />}
      <div className="actions" aria-busy={isBusy}>
        <button
          type="button"
          className="button is-delete is-plain"
          tabIndex={0}
          aria-disabled={isBusy}
          onClick={() => !isBusy && onDelete()}
        >
          {t("menu.delete")}
        </button>
        <button
          type="button"
          className="button"
          tabIndex={0}
          data-autofocus={isRepairable ? undefined : true}
          aria-disabled={isBusy}
          onClick={() => !isBusy && onClose()}
        >
          {t("actions.cancel")}
        </button>
        {isRepairable && (
          <button
            type="button"
            className="button is-main"
            tabIndex={0}
            data-autofocus
            aria-disabled={isBusy}
            onClick={press}
          >
            {t(label)}
          </button>
        )}
      </div>
    </Sheet>
  );
}
