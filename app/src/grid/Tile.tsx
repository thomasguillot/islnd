import { AppWindow } from "@phosphor-icons/react/dist/csr/AppWindow";
import type { IconSet } from "../bindings";

type Props = {
  picture: string | null;
  /** The default set leaves its glass edge to macOS, so it is added here. */
  set?: IconSet;
};

export function Tile({ picture, set = "classic" }: Props) {
  if (!picture) {
    return (
      <span className="tile is-blank">
        <AppWindow aria-hidden />
      </span>
    );
  }
  return (
    <span className={`tile is-${set}`}>
      <img src={picture} alt="" draggable={false} />
    </span>
  );
}
