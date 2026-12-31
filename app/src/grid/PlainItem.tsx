import type { ReactNode } from "react";

type Props = { name: string; tile: ReactNode; tabIndex: number; onPress: (from: HTMLElement) => void };

export function PlainItem({ name, tile, tabIndex, onPress }: Props) {
  return (
    <li className="app">
      <button type="button" className="open" tabIndex={tabIndex} onClick={(event) => onPress(event.currentTarget)}>
        {tile}
        <span className="name">{name}</span>
      </button>
    </li>
  );
}
