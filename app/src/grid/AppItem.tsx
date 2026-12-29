import { DotsThree } from "@phosphor-icons/react/dist/csr/DotsThree";
import { useRef, type KeyboardEvent, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import type { App, IconSet } from "../bindings";
import type { Opening } from "../hooks/useOpening";
import { problemOf } from "../problems";
import type { MenuPlace } from "./AppMenu";
import { OpenFailure } from "./OpenFailure";
import { Tile } from "./Tile";

type Props = {
  app: App;
  iconSet: IconSet;
  tabIndex: number;
  opening: Opening | undefined;
  hasMenu: boolean;
  onPress: (from: HTMLElement) => void;
  onMenu: (from: HTMLElement, place: MenuPlace) => void;
  onDismiss: () => void;
};

export function AppItem({ app, iconSet, tabIndex, opening, hasMenu, onPress, onMenu, onDismiss }: Props) {
  const { t } = useTranslation();
  const icon = useRef<HTMLButtonElement>(null);
  const dots = useRef<HTMLButtonElement>(null);
  const name = app.name ?? t("grid.unnamed");
  const problem = problemOf(app);
  const isBusy = opening?.step === "started" || opening?.step === "slow";

  function openMenuAt(place: Partial<MenuPlace>, from: HTMLElement | null) {
    const { left, bottom } = dots.current!.getBoundingClientRect();
    onMenu(from ?? icon.current!, { x: left, y: bottom + 4, byKeyboard: true, ...place });
  }

  function onContextMenu(event: MouseEvent) {
    const isPointed = event.clientX > 0 || event.clientY > 0;
    openMenuAt(isPointed ? { x: event.clientX, y: event.clientY, byKeyboard: false } : {}, icon.current);
  }

  function dismiss() {
    icon.current!.focus();
    onDismiss();
  }

  function retry() {
    icon.current!.focus();
    onPress(icon.current!);
  }

  function onKeyDown(event: KeyboardEvent<HTMLLIElement>) {
    if (event.key === "Escape" && opening?.step === "failed") dismiss();
    if (event.key !== "ContextMenu" && !(event.key === "F10" && event.shiftKey)) return;
    event.preventDefault();
    openMenuAt({}, event.target === dots.current ? dots.current : icon.current);
  }

  return (
    <li
      className={problem ? "app has-problem" : "app"}
      data-app={app.id}
      onContextMenu={onContextMenu}
      onKeyDown={onKeyDown}
    >
      <button
        ref={icon}
        type="button"
        className="open"
        tabIndex={tabIndex}
        aria-busy={isBusy || undefined}
        onClick={(event) => onPress(event.currentTarget)}
      >
        <Tile picture={app.icon} set={iconSet} />
        <span className="name" title={name}>
          {name}
        </span>
        {problem && " "}
        {problem && <span className="line">{t(`status.${problem}`)}</span>}
        {opening?.step === "slow" && (
          <span className="line" aria-hidden>
            {t("grid.opening")}
          </span>
        )}
      </button>
      <button
        ref={dots}
        type="button"
        className="dots"
        tabIndex={tabIndex}
        aria-label={t("grid.options", { name })}
        aria-haspopup="menu"
        aria-expanded={hasMenu}
        onClick={(event) => openMenuAt({ byKeyboard: event.detail === 0 }, dots.current)}
      >
        <DotsThree aria-hidden />
      </button>
      {opening?.step === "failed" && !problem && (
        <OpenFailure failure={opening.failure} onRetry={retry} onDismiss={dismiss} />
      )}
    </li>
  );
}
