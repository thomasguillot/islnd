import { useRef, useState, type FocusEvent, type KeyboardEvent } from "react";

/** One Tab stop for the whole grid, with the arrow keys, Home and End to move between icons. */
export function useGridKeys(count: number) {
  const list = useRef<HTMLUListElement>(null);
  const [current, setCurrent] = useState(0);
  const active = Math.min(current, count - 1);

  const items = () => [...(list.current?.children ?? [])] as HTMLElement[];
  const indexOf = (target: EventTarget) => items().findIndex((item) => item.contains(target as Node));

  function onFocus({ target }: FocusEvent) {
    const index = indexOf(target);
    if (index >= 0) setCurrent(index);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
    const all = items();
    const from = indexOf(event.target);
    const last = all.length - 1;
    const firstRow = all.findIndex((item) => item.offsetTop !== all[0]?.offsetTop);
    const columns = firstRow < 0 ? all.length : firstRow;
    const hasRowBelow = Math.floor(from / columns) < Math.floor(last / columns);
    const to = {
      ArrowRight: from + 1,
      ArrowLeft: from - 1,
      ArrowDown: hasRowBelow ? Math.min(from + columns, last) : from,
      ArrowUp: from - columns < 0 ? from : from - columns,
      Home: 0,
      End: last,
    }[event.key];
    if (to === undefined || from < 0) return;
    event.preventDefault();
    all[Math.min(Math.max(to, 0), last)]?.querySelector("button")?.focus();
  }

  return { listProps: { ref: list, onFocus, onKeyDown }, tabIndexOf: (index: number) => (index === active ? 0 : -1) };
}
