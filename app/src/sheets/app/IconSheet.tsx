import { Pane } from "@islnd/glass";
import { useTranslation } from "react-i18next";
import type { AppDraft } from "../../hooks/useAppDraft";
import { useIconDraft } from "../../hooks/useIconDraft";
import type { IconChoice } from "../../icon/choice";
import { IconPicker } from "./IconPicker";

type Props = { draft: AppDraft; onSave: (choice: IconChoice) => void; onClose: () => void };

/** A sheet on the app's own. It is loaded when it is needed, with all the symbols. */
export default function IconSheet({ draft: appDraft, onSave, onClose }: Props) {
  const { t } = useTranslation();
  const { draft, forget } = useIconDraft(appDraft);

  function cancel() {
    forget();
    onClose();
  }

  function save() {
    if (draft.picked && draft.picked !== appDraft.picked) onSave(draft.picked);
    onClose();
  }

  return (
    <Pane className="sheet is-picker" aria-label={t("sheet.changeIcon")} onClose={cancel}>
      <IconPicker draft={draft} onPick={draft.pickIcon} onCancel={cancel} onSave={save} />
    </Pane>
  );
}
