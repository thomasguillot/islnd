import { Button } from "@islnd/glass";
import { useTranslation } from "react-i18next";
import { Sheet } from "./Sheet";

export function DiscardSheet({ onDiscard, onClose }: { onDiscard: () => void; onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <Sheet title={t("discard.title")} onClose={onClose}>
      <div className="actions">
        <Button onClick={onDiscard}>
          {t("discard.confirm")}
        </Button>
        <Button kind="main" data-autofocus onClick={onClose}>
          {t("discard.keep")}
        </Button>
      </div>
    </Sheet>
  );
}
