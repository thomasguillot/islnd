import { Button } from "@islnd/glass";
import { useTranslation } from "react-i18next";
import type { App, IconSet } from "../bindings";
import { FailureText } from "../FailureText";
import { useWork } from "../hooks/useWork";
import { Sheet } from "./Sheet";

type Props = {
  app: App;
  iconSet: IconSet;
  title: string;
  text: string;
  labels: { confirm: string; quitFirst: string; working: string };
  change: () => Promise<void>;
  onClose: () => void;
};

/** Asks before something that can't be undone. */
export function ConfirmSheet({ app, iconSet, title, text, labels, change, onClose }: Props) {
  const { t } = useTranslation();
  const { press, isBusy, isSlow, mustQuit, failure } = useWork({ id: app.id, isOpen: app.open, change });
  return (
    <Sheet title={title} icon={{ picture: app.icon, set: iconSet }} canClose={!isBusy} onClose={onClose}>
      <p>{text}</p>
      {failure && <FailureText failure={failure} />}
      <div className="actions" aria-busy={isBusy}>
        <Button
          data-autofocus
          aria-disabled={isBusy}
          onClick={() => !isBusy && onClose()}
        >
          {t("actions.cancel")}
        </Button>
        <Button kind="delete" aria-disabled={isBusy} onClick={press}>
          {isSlow ? labels.working : mustQuit ? labels.quitFirst : labels.confirm}
        </Button>
      </div>
    </Sheet>
  );
}
