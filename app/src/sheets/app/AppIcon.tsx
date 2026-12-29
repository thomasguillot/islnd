import { Tile } from "../../grid/Tile";
import type { AppDraft } from "../../hooks/useAppDraft";
import { usePreview } from "../../hooks/usePreview";

/** The large icon, always as it would be made now. */
export function AppIcon({ draft: { icon, iconSet } }: { draft: AppDraft }) {
  return (
    <div className="app-icon" data-testid="app-icon" data-from={icon.from}>
      <Tile {...usePreview(icon, iconSet)} />
    </div>
  );
}
