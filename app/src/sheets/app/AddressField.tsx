import { presetPicture } from "@islnd/ui";
import { useId, useLayoutEffect, useRef, useState, type FocusEvent, type KeyboardEvent, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { readAddress, shorten, suggest } from "../../address";
import type { Failure } from "../../bindings";
import { Field } from "../../controls/Field";
import { Tile } from "../../grid/Tile";
import { useSteadyPress } from "../../hooks/useSteadyPress";

type Props = {
  address: string;
  failure: Failure | null | undefined;
  note: string;
  isBusy: boolean;
  isFirst: boolean;
  /** Whether the next Return is for the form. */
  isSettled: boolean;
  onChange: (address: string) => void;
  onSettle: (address: string, how: "return" | "other") => void;
  onRefuse: () => void;
};

const sheetOf = (target: EventTarget | null) => (target as Element | null)?.closest("[role=dialog]");

const doubleClickTime = 500;
const doubleClickReach = 8;

/** The second press of a double click would land on what the suggestions covered. */
function ignoreSecondPress({ clientX, clientY }: MouseEvent) {
  const ignore = (event: globalThis.MouseEvent) => {
    if (Math.hypot(event.clientX - clientX, event.clientY - clientY) > doubleClickReach) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  const kinds = ["pointerdown", "mousedown", "click"] as const;
  // The click that chose is still under way.
  setTimeout(() => kinds.forEach((kind) => window.addEventListener(kind, ignore, true)));
  setTimeout(() => kinds.forEach((kind) => window.removeEventListener(kind, ignore, true)), doubleClickTime);
}

/** The address of a new app, with known sites to choose from while it is typed. */
export function AddressField({ address, failure, note, isBusy, isFirst, isSettled, onChange, onSettle, onRefuse }: Props) {
  const { t } = useTranslation();
  const listId = useId();
  const list = useRef<HTMLUListElement>(null);
  const [isOpen, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const isMeant = useSteadyPress("", true);
  const found = suggest(address);
  const isShown = isOpen && !isBusy && found.length > 0;
  const optionId = (index: number) => `${listId}-${index}`;

  useLayoutEffect(() => {
    if (isShown) (list.current!.children[active] ?? list.current!).scrollIntoView({ block: "nearest" });
  }, [isShown, active, found.length]);

  function close() {
    setOpen(false);
    setActive(-1);
  }

  function settle(at: string, how: "return" | "other") {
    close();
    onSettle(at, how);
  }

  function onReturn(event: KeyboardEvent) {
    const isAddress = readAddress(address) !== null;
    const chosen = isShown ? (found[active] ?? (isAddress ? undefined : found[0])) : undefined;
    if (!chosen && isSettled) return close();
    event.preventDefault();
    if (chosen) settle(shorten(chosen.url), "return");
    else if (isAddress) settle(address, "return");
    else if (isMeant(event)) onRefuse();
  }

  function onKeyDown(event: KeyboardEvent) {
    // 229 is a key that an input method takes for itself, like the Return that ends a word.
    if (isBusy || (event.repeat && event.key === "Enter") || event.keyCode === 229) return;
    if (event.key === "Enter") return onReturn(event);
    if (event.key === "Escape" && isShown) {
      event.stopPropagation();
      event.preventDefault();
      return close();
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step || found.length === 0) return;
    event.preventDefault();
    setOpen(true);
    setActive((at) => (at < 0 && step < 0 ? found.length - 1 : (at + step + found.length) % found.length));
  }

  function onBlur({ target, relatedTarget }: FocusEvent) {
    // The field still has focus when only the window lost it, and gets it back from a sheet on this one.
    if (document.activeElement === target) return;
    if (relatedTarget && sheetOf(relatedTarget) !== sheetOf(target)) return close();
    settle(address, "other");
  }

  return (
    <div className="address">
      <Field
        label={t("sheet.address")}
        value={address}
        failure={failure}
        note={failure ? "" : note}
        placeholder="example.com"
        inputMode="url"
        readOnly={isBusy}
        role="combobox"
        aria-expanded={isShown}
        aria-controls={listId}
        aria-autocomplete="list"
        aria-activedescendant={isShown && active >= 0 ? optionId(active) : undefined}
        data-autofocus={isFirst || undefined}
        onChange={(text) => {
          setOpen(true);
          setActive(-1);
          onChange(text);
        }}
        onKeyDown={onKeyDown}
        onBlur={onBlur}
      />
      <ul
        ref={list}
        id={listId}
        className="suggestions"
        role="listbox"
        aria-label={t("sheet.suggestions")}
        hidden={!isShown}
        onPointerDown={(event) => event.preventDefault()}
        onMouseDown={(event) => event.preventDefault()}
      >
        {found.map((preset, index) => (
          <li
            key={preset.slug}
            id={optionId(index)}
            role="option"
            aria-selected={index === active}
            onClick={(event) => {
              ignoreSecondPress(event);
              settle(shorten(preset.url), "other");
            }}
          >
            <Tile picture={presetPicture(preset)} />
            <b>{preset.name}</b> <span>{shorten(preset.url)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
