import dark from "../pictures/new-app-dark.svg";
import light from "../pictures/new-app.svg";

export function NewTile() {
  return (
    <span className="tile">
      <picture className="drawing">
        <source srcSet={dark} media="(prefers-color-scheme: dark)" />
        <img src={light} alt="" draggable={false} />
      </picture>
    </span>
  );
}
