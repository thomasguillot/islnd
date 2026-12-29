import { useTranslation } from "react-i18next";
import { Sheet } from "./Sheet";

type Props = { name: string; paths: string[]; onClose: () => void };

/** Says what a delete left where it was. */
export function LeftoverSheet({ name, paths, onClose }: Props) {
  const { t, i18n } = useTranslation();
  const list = new Intl.ListFormat(i18n.language).format(paths);
  return (
    <Sheet title={t("leftovers.title", { name })} onClose={onClose}>
      <p className="is-selectable">{t("leftovers.text", { count: paths.length, paths: list })}</p>
      <div className="actions">
        <button type="button" className="button" tabIndex={0} data-autofocus onClick={onClose}>
          {t("actions.close")}
        </button>
      </div>
    </Sheet>
  );
}
