import dark from "../pictures/new-app-dark.svg";
import light from "../pictures/new-app.svg";

export function NewTile() {
  return (
    <span className="tile">
      <span className="drawing">
        <picture>
          <source srcSet={dark} media="(prefers-color-scheme: dark)" />
          <img src={light} alt="" draggable={false} />
        </picture>
        <svg className="plus" viewBox="0 0 42 42" aria-hidden>
          <path d="M21 3v36M3 21h36" />
        </svg>
      </span>
    </span>
  );
}
