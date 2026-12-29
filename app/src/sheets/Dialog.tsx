import { useLayoutEffect, useRef, type HTMLAttributes } from "react";

type Props = HTMLAttributes<HTMLDialogElement> & {
  /** False while something is running that can't be stopped. */
  canClose?: boolean;
  onClose: () => void;
};

/** A native dialog that is open for as long as it is rendered. Focus goes to `data-autofocus`. */
export function Dialog({ canClose = true, onClose, ...rest }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);

  useLayoutEffect(() => {
    const sheet = dialog.current!;
    sheet.showModal();
    sheet.querySelector<HTMLElement>("[data-autofocus]")?.focus();
    return () => sheet.close();
  }, []);

  return (
    <dialog
      {...rest}
      ref={dialog}
      onKeyDown={(event) => {
        // A Return that is still held was meant for what was here before.
        if (event.key === "Enter" && event.repeat) event.preventDefault();
        if (event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        if (canClose) onClose();
      }}
      onCancel={(event) => {
        event.preventDefault();
        event.stopPropagation();
        if (canClose) onClose();
      }}
    />
  );
}
