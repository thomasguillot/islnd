import { useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";

export type MenuPlace = { x: number; y: number; byKeyboard: boolean };
export type MenuEntry = { label: string; run: () => void };

type Props = { label: string; place: MenuPlace; entries: MenuEntry[]; onClose: () => void };

const edge = 8;

export function AppMenu({ label, place, entries, onClose }: Props) {
  const menu = useRef<HTMLDivElement>(null);
  const [spot, setSpot] = useState({ left: place.x, top: place.y });

  useLayoutEffect(() => {
    const { offsetWidth, offsetHeight } = menu.current!;
    setSpot({
      left: Math.max(edge, Math.min(place.x, window.innerWidth - offsetWidth - edge)),
      top: Math.max(edge, Math.min(place.y, window.innerHeight - offsetHeight - edge)),
    });
    const first = place.byKeyboard ? menu.current!.querySelector("button") : null;
    (first ?? menu.current!).focus({ preventScroll: true });
  }, [place]);

  useLayoutEffect(() => {
    if (!menu.current!.contains(document.activeElement)) menu.current!.focus({ preventScroll: true });
  }, [entries]);

  useLayoutEffect(() => {
    window.addEventListener("resize", onClose);
    window.addEventListener("blur", onClose);
    return () => {
      window.removeEventListener("resize", onClose);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);

  function onKeyDown(event: KeyboardEvent) {
    const items = [...menu.current!.querySelectorAll("button")];
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    const startsWith = (item: HTMLElement) => item.textContent.toLowerCase().startsWith(event.key.toLowerCase());
    const to = {
      Escape: onClose,
      Tab: onClose,
      ArrowDown: () => items[(at + 1) % items.length]?.focus(),
      ArrowUp: () => items.at(at < 0 ? -1 : at - 1)?.focus(),
      Home: () => items[0]?.focus(),
      End: () => items.at(-1)?.focus(),
    }[event.key];
    if (to) {
      event.preventDefault();
      to();
    } else if (event.key.length === 1 && event.key !== " " && !event.metaKey && !event.ctrlKey) {
      [...items.slice(at + 1), ...items].find(startsWith)?.focus();
    }
  }

  return (
    <>
      <div className="menu-backdrop" data-testid="menu-backdrop" onPointerDown={onClose} onContextMenu={onClose} />
      <div ref={menu} className="menu" role="menu" aria-label={label} tabIndex={-1} style={spot} onKeyDown={onKeyDown}>
        {entries.map(({ label: text, run }) => (
          <button
            key={text}
            type="button"
            role="menuitem"
            tabIndex={-1}
            onPointerMove={(event) => event.currentTarget.focus()}
            onPointerLeave={() => menu.current?.focus()}
            onClick={run}
          >
            {text}
          </button>
        ))}
      </div>
    </>
  );
}
