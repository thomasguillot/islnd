import { searchSymbols, type Symbol } from "@islnd/ui/symbols";
import { useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { SymbolGrid } from "./SymbolGrid";

type Props = { chosen: string; onChoose: (symbol: Symbol) => void };

export function SymbolPanel({ chosen, onChoose }: Props) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const grid = useRef<HTMLDivElement>(null);
  const found = useMemo(() => searchSymbols(query), [query]);
  return (
    <div className="symbol-panel">
      <input
        type="search"
        className="text-field"
        aria-label={t("icon.search")}
        placeholder={t("icon.search")}
        autoComplete="off"
        autoCorrect="off"
        spellCheck={false}
        value={query}
        onChange={(event) => setQuery(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "ArrowDown" || found.length === 0) return;
          event.preventDefault();
          grid.current!.focus();
          if (!found.some(({ name }) => name === chosen)) onChoose(found[0]!);
        }}
      />
      {found.length > 0 ? (
        <SymbolGrid key={query} ref={grid} symbols={found} chosen={chosen} onChoose={onChoose} />
      ) : (
        <p className="nothing-found" role="status">
          {t("icon.noSymbols", { query })}
        </p>
      )}
    </div>
  );
}
