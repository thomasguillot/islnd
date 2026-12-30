import { useEffect, useLayoutEffect, useMemo, useRef, useState, type HTMLAttributes } from "react";
import { lookAgain } from "./ground";
import { GlassDialog, GlassDialogContent } from "./kit.js";
import { leaveBehind } from "./leaving";
import { looks } from "./looks";
import { onMac, useSolid } from "./mac";

type Props = HTMLAttributes<HTMLDivElement> & {
  /** False while something is running that can't be stopped. */
  canClose?: boolean;
  onClose: () => void;
};

/** A sheet that is open for as long as it is rendered. Focus goes to `data-autofocus`, or stays where it is inside. */
export function Pane({ canClose = true, onClose, className = "", ...rest }: Props) {
  const pane = useRef<HTMLDivElement>(null);
  const isSolid = useSolid();
  const optics = useMemo(() => ({ frostMix: 1, mirror: 0, dark: { tint: isSolid ? 1 : looks.dark.cover } }), [isSolid]);

  useLayoutEffect(() => {
    const element = pane.current!;
    // What is under a sheet shows through it, also when that is another sheet.
    const under = [...document.querySelectorAll(".glass-pane:not(.is-leaving)")].filter((pane) => pane !== element).at(-1);
    under?.removeAttribute("data-glass-skip");
    under?.setAttribute("data-under", "");
    // The controls are drawn before the pane has glass to show them, also when it changes.
    let timer = 0;
    const lookSoon = () => {
      clearTimeout(timer);
      timer = window.setTimeout(() => [element, under].forEach((one) => one && lookAgain(one)), 200);
    };
    const watch = new ResizeObserver(lookSoon);
    watch.observe(element);
    const stop = onMac(lookSoon);
    return () => {
      watch.disconnect();
      stop();
      clearTimeout(timer);
      under?.setAttribute("data-glass-skip", "");
      under?.removeAttribute("data-under");
      leaveBehind(element);
    };
  }, []);

  // A sheet on another one gives focus back to it. After a sheet on the page, the page says where focus goes.
  const [before] = useState(() => document.activeElement as HTMLElement | null);
  useEffect(
    () => () => {
      // WebKit ignores focus() right after what had it was removed, until the page is laid out.
      void document.body.offsetWidth;
      if (before?.closest(".glass-pane")) before.focus();
    },
    [],
  );

  return (
    <GlassDialog
      open
      closeOnOutsidePress={false}
      onOpenChange={(isOpen) => !isOpen && canClose && onClose()}
      onOpenChangeComplete={() => pane.current && lookAgain(pane.current)}
    >
      <GlassDialogContent
        {...rest}
        ref={pane}
        className={`glass-pane ${className}`}
        dim={0}
        tint={isSolid ? 1 : looks.light.cover}
        blur={looks.blur}
        optics={optics}
        initialFocus={() => {
          const first = pane.current!.querySelector<HTMLElement>("[data-autofocus]");
          // The kit selects what a field holds, and one key would then replace it.
          if (first instanceof HTMLInputElement) queueMicrotask(() => first.setSelectionRange(first.value.length, first.value.length));
          const active = document.activeElement as HTMLElement | null;
          return first ?? (pane.current!.contains(active) ? active : null);
        }}
        finalFocus="none"
      />
    </GlassDialog>
  );
}
