import { AppWindow } from "@phosphor-icons/react/dist/csr/AppWindow";
import type { Icon } from "@phosphor-icons/react";
import type { IconSet } from "../bindings";

type Props = {
  picture: string | null;
  /** The default set leaves its glass edge to macOS, so it is added here. */
  set?: IconSet;
  /** Stands in when there is no picture. */
  blank?: Icon;
};

export function Tile({ picture, set = "classic", blank: Blank = AppWindow }: Props) {
  return (
    <span className={picture ? `tile is-${set}` : "tile is-blank"}>
      <span className="drawing">
        {picture ? <img src={picture} alt="" draggable={false} /> : <Blank aria-hidden />}
      </span>
    </span>
  );
}
