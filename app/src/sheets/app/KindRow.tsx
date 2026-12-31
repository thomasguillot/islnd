import { Choice } from "@islnd/glass";
import { GlobeSimple } from "@phosphor-icons/react/dist/csr/GlobeSimple";
import { ImageSquare } from "@phosphor-icons/react/dist/csr/ImageSquare";
import { useTranslation } from "react-i18next";
import { Tile } from "../../grid/Tile";
import type { AppDraft } from "../../hooks/useAppDraft";
import { usePreview } from "../../hooks/usePreview";
import { canShow, iconFor, iconKinds, type IconKind } from "../../icon/choice";

type Props = { draft: AppDraft; onPick: (kind: IconKind) => void };

/** The four kinds of icon, each showing what it comes to. */
export function KindRow({ draft, onPick }: Props) {
  const { t } = useTranslation();
  return (
    <div className="kinds">
      <Choice
        label={t("icon.kinds")}
        options={iconKinds.map((kind) => ({ value: kind, label: t(`icon.${kind}`), icon: <KindTile kind={kind} draft={draft} /> }))}
        value={draft.choice.kind}
        onChange={onPick}
      />
    </div>
  );
}

function KindTile({ kind, draft: { choice, sources, iconSet } }: { kind: IconKind; draft: AppDraft }) {
  const { picture, set } = usePreview(iconFor({ ...choice, kind }, sources), iconSet);
  const hasOne = canShow(kind, choice, sources);
  return (
    <span data-testid={`kind-${kind}`}>
      <Tile picture={hasOne ? picture : null} set={set} blank={kind === "picture" ? ImageSquare : GlobeSimple} />
    </span>
  );
}
