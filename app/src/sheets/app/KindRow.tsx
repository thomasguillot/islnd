import { GlobeSimple } from "@phosphor-icons/react/dist/csr/GlobeSimple";
import { ImageSquare } from "@phosphor-icons/react/dist/csr/ImageSquare";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Tile } from "../../grid/Tile";
import type { AppDraft } from "../../hooks/useAppDraft";
import { usePreview } from "../../hooks/usePreview";
import { canShow, iconFor, iconKinds, type IconKind } from "../../icon/choice";

type Props = { draft: AppDraft; onPick: (kind: IconKind) => void };

/** The four kinds of icon, each showing what it comes to. */
export function KindRow({ draft, onPick }: Props) {
  const { t } = useTranslation();
  const group = useId();
  return (
    <div className="kinds" role="radiogroup" aria-label={t("icon.kinds")}>
      {iconKinds.map((kind) => (
        <label key={kind}>
          <input
            type="radio"
            name={group}
            tabIndex={kind === draft.choice.kind ? 0 : -1}
            checked={kind === draft.choice.kind}
            onChange={() => onPick(kind)}
          />
          <KindTile kind={kind} draft={draft} />
          {t(`icon.${kind}`)}
        </label>
      ))}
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
