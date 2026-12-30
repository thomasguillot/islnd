import { useLayoutEffect, useState, type RefObject } from "react";

const cellSize = 2.75;
const spareRows = 6;

/** Which rows of a long grid have to be in the page. All rows have the same height. */
export function useRowWindow(box: RefObject<HTMLElement | null>, count: number) {
  const [size, setSize] = useState({ cell: 44, columns: 1, shown: 0 });
  const [top, setTop] = useState(0);
  const { cell, columns, shown } = size;
  const rows = Math.ceil(count / columns);
  const first = Math.max(0, Math.min(top, rows) - spareRows);
  const last = Math.min(rows, top + shown + spareRows);

  useLayoutEffect(() => {
    const element = box.current!;
    const measure = () => {
      const wanted = parseFloat(getComputedStyle(document.documentElement).fontSize || "16") * cellSize;
      const { clientWidth, clientHeight } = element;
      setSize({
        cell: wanted,
        columns: Math.max(1, Math.floor(clientWidth / wanted)),
        shown: Math.ceil(clientHeight / wanted) + 1,
      });
    };
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(element);
    return () => watch.disconnect();
  }, [box]);

  /** Follows the scrolling, in steps of a few rows so that most of it draws nothing new. */
  function follow() {
    const row = Math.floor(box.current!.scrollTop / cell);
    if (Math.abs(row - top) >= spareRows / 2 || row === 0) setTop(row);
  }

  function reveal(index: number) {
    const element = box.current!;
    const start = Math.floor(index / columns) * cell;
    const foot = parseFloat(getComputedStyle(element).scrollPaddingBottom) || 0;
    const end = start + cell + foot - element.clientHeight;
    if (start < element.scrollTop) element.scrollTop = start;
    else if (end > element.scrollTop) element.scrollTop = end;
    setTop(Math.floor(element.scrollTop / cell));
  }

  return {
    columns,
    page: Math.max(1, shown - 2) * columns,
    from: first * columns,
    to: Math.min(count, last * columns),
    height: rows * cell,
    offset: first * cell,
    cell,
    follow,
    reveal,
  };
}
