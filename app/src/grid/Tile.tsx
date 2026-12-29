import { AppWindow } from "@phosphor-icons/react/dist/csr/AppWindow";
import type { IconSet } from "../bindings";

type Props = {
  picture: string | null;
  /** The default set leaves its glass edge to macOS, so it is added here. */
  set?: IconSet;
};

export function Tile({ picture, set = "classic" }: Props) {
  return (
    <span className={picture ? `tile is-${set}` : "tile is-blank"}>
      <span className="drawing">
        {picture ? <img src={picture} alt="" draggable={false} /> : <AppWindow aria-hidden />}
      </span>
    </span>
  );
}
