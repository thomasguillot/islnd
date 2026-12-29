import { useId, useLayoutEffect, useRef, type ReactNode } from "react";
import { Tile } from "../grid/Tile";
import type { IconSet } from "../bindings";

type Props = {
  title: string;
  icon: { picture: string | null; set?: IconSet };
  /** False while something is running that can't be stopped. */
  canClose?: boolean;
  onClose: () => void;
  children: ReactNode;
};

/** Focus goes to the element marked with `data-autofocus`. */
export function Sheet({ title, icon, canClose = true, onClose, children }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useLayoutEffect(() => {
    const sheet = dialog.current!;
    if (!sheet.open) sheet.showModal();
    sheet.querySelector<HTMLElement>("[data-autofocus]")?.focus();
  }, []);

  return (
    <dialog
      ref={dialog}
      className="sheet"
      aria-labelledby={titleId}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.preventDefault();
        if (canClose) onClose();
      }}
      onCancel={(event) => {
        event.preventDefault();
        if (canClose) onClose();
      }}
    >
      <div className="sheet-head">
        <Tile {...icon} />
        <h2 id={titleId}>{title}</h2>
      </div>
      {children}
    </dialog>
  );
}
