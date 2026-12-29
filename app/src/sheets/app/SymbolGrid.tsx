import type { Symbol } from "@islnd/ui/symbols";
import { memo, useId, useLayoutEffect, useRef, type KeyboardEvent, type Ref, useImperativeHandle } from "react";
import { useTranslation } from "react-i18next";
import { useRowWindow } from "../../hooks/useRowWindow";

type Props = { symbols: Symbol[]; chosen: string; onChoose: (symbol: Symbol) => void; ref: Ref<HTMLDivElement> };

/**
 * Only the rows in view are in the page. The list itself keeps focus and names the chosen symbol,
 * so focus isn't lost when a symbol scrolls away.
 */
export function SymbolGrid({ symbols, chosen, onChoose, ref }: Props) {
  const { t } = useTranslation();
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  useImperativeHandle(ref, () => box.current!);
  const at = symbols.findIndex(({ name }) => name === chosen);
  const { columns, page, from, to, height, offset, cell, follow, reveal } = useRowWindow(box, symbols.length);
  const optionId = (index: number) => `${id}-${index}`;

  useLayoutEffect(() => {
    if (at >= 0) reveal(at);
  }, [columns, at]);

  function onKeyDown(event: KeyboardEvent) {
    const last = symbols.length - 1;
    const to = {
      ArrowRight: at + 1,
      ArrowLeft: at - 1,
      ArrowDown: at + columns > last ? at : at + columns,
      ArrowUp: at - columns < 0 ? at : at - columns,
      PageDown: at + page,
      PageUp: at - page,
      Home: 0,
      End: last,
    }[event.key];
    if (to === undefined || event.metaKey || event.ctrlKey || event.altKey) return;
    event.preventDefault();
    onChoose(symbols[at < 0 && event.key !== "End" ? 0 : Math.min(Math.max(to, 0), last)]!);
  }

  return (
    <div
      ref={box}
      className="symbols"
      role="listbox"
      aria-label={t("icon.symbols")}
      aria-activedescendant={at >= from && at < to ? optionId(at) : undefined}
      tabIndex={0}
      onScroll={follow}
      onKeyDown={onKeyDown}
    >
      <div role="presentation" style={{ height }}>
        <div
          role="presentation"
          className="symbol-rows"
          style={{ top: offset, gridTemplateColumns: `repeat(${columns}, 1fr)`, gridAutoRows: cell }}
        >
          {symbols.slice(from, to).map((symbol, index) => (
            <SymbolOption
              key={symbol.name}
              id={optionId(from + index)}
              symbol={symbol}
              position={from + index + 1}
              count={symbols.length}
              isChosen={symbol.name === chosen}
              onChoose={onChoose}
            />
          ))}
        </div>
      </div>
    </div>
  );
}

type OptionProps = {
  id: string;
  symbol: Symbol;
  position: number;
  count: number;
  isChosen: boolean;
  onChoose: (symbol: Symbol) => void;
};

const SymbolOption = memo(function SymbolOption({ id, symbol, position, count, isChosen, onChoose }: OptionProps) {
  return (
    <div
      id={id}
      role="option"
      aria-label={symbol.label}
      aria-selected={isChosen}
      aria-posinset={position}
      aria-setsize={count}
      title={symbol.label}
      onClick={() => onChoose(symbol)}
    >
      <svg viewBox="0 0 256 256" aria-hidden>
        <path d={symbol.path} />
      </svg>
    </div>
  );
});
