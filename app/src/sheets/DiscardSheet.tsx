import { useTranslation } from "react-i18next";
import { Sheet } from "./Sheet";

export function DiscardSheet({ onDiscard, onClose }: { onDiscard: () => void; onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <Sheet title={t("discard.title")} onClose={onClose}>
      <div className="actions">
        <button type="button" className="button" tabIndex={0} onClick={onDiscard}>
          {t("discard.confirm")}
        </button>
        <button type="button" className="button is-main" tabIndex={0} data-autofocus onClick={onClose}>
          {t("discard.keep")}
        </button>
      </div>
    </Sheet>
  );
}
