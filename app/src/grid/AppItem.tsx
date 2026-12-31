import type { MenuState } from "@islnd/glass";
import { DotsThree } from "@phosphor-icons/react/dist/csr/DotsThree";
import { useRef, type KeyboardEvent, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import type { App, IconSet } from "../bindings";
import type { Opening } from "../hooks/useOpening";
import { keepsFromOpening, problemOf } from "../problems";
import { OpenFailure } from "./OpenFailure";
import { Tile } from "./Tile";

export type MenuPlace = Pick<MenuState, "from" | "byKeyboard">;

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

  function openMenu(from: HTMLElement, byKeyboard: boolean) {
    const { left, top, width } = dots.current!.getBoundingClientRect();
    onMenu(from, { from: { left, top, size: width }, byKeyboard });
  }

  function onContextMenu(event: MouseEvent) {
    const { clientX, clientY } = event;
    if (clientX <= 0 && clientY <= 0) return openMenu(icon.current!, true);
    onMenu(icon.current!, { from: { left: clientX, top: clientY, size: 1 }, byKeyboard: false });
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
    openMenu(event.target === dots.current ? dots.current! : icon.current!, true);
  }

  return (
    <li
      className={keepsFromOpening(app) ? "app has-problem" : "app"}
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
        data-glass-skip
        tabIndex={tabIndex}
        aria-label={t("grid.options", { name })}
        aria-haspopup="menu"
        aria-expanded={hasMenu}
        onClick={(event) => openMenu(event.currentTarget, event.detail === 0)}
      >
        <DotsThree aria-hidden />
      </button>
      {opening?.step === "failed" && !keepsFromOpening(app) && (
        <OpenFailure failure={opening.failure} onRetry={retry} onDismiss={dismiss} />
      )}
    </li>
  );
}
