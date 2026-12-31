import { Pane } from "@islnd/glass";
import { useId, type ReactNode } from "react";
import type { IconSet } from "../bindings";
import { Tile } from "../grid/Tile";
import { Scroller } from "./Scroller";

type Props = {
  title: string;
  icon?: { picture: string | null; set?: IconSet };
  canClose?: boolean;
  onClose: () => void;
  children: ReactNode;
};

/** A small sheet with a title, a few words and buttons. */
export function Sheet({ title, icon, canClose, onClose, children }: Props) {
  const titleId = useId();
  return (
    <Pane className="sheet" aria-labelledby={titleId} canClose={canClose} onClose={onClose}>
      <Scroller className="sheet-all">
        <div className="sheet-head">
          {icon && <Tile {...icon} />}
          <h2 id={titleId}>{title}</h2>
        </div>
        {children}
      </Scroller>
    </Pane>
  );
}
