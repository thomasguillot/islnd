import { Tile } from "../../grid/Tile";
import type { AppDraft } from "../../hooks/useAppDraft";
import { usePreview } from "../../hooks/usePreview";

/** The large icon as it would be made now. It is blank for as long as the site has to say what it is. */
export function AppIcon({ draft: { icon, iconSet, choice, isPending } }: { draft: AppDraft }) {
  const preview = usePreview(icon, iconSet);
  const isBlank = isPending && choice.kind === "site" && icon.from === "letter";
  return (
    <div className="app-icon" data-testid="app-icon" data-from={isBlank ? "nothing" : icon.from}>
      <Tile {...preview} picture={isBlank ? null : preview.picture} />
    </div>
  );
}
