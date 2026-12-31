import { useLayoutEffect, useRef, type ReactNode } from "react";

type Props = {
  className: string;
  /** For words without a control among them, which the keyboard could otherwise not scroll. */
  label?: string;
  children: ReactNode;
};

/** Fades out at its foot for as long as there is more below. */
export function Scroller({ className, label, children }: Props) {
  const box = useRef<HTMLDivElement>(null);

  function look() {
    const { scrollHeight, scrollTop, clientHeight } = box.current!;
    box.current!.toggleAttribute("data-more", scrollHeight - scrollTop - clientHeight > 1);
  }

  useLayoutEffect(() => {
    look();
    const watch = new ResizeObserver(look);
    for (const element of [box.current!, ...box.current!.children]) watch.observe(element);
    return () => watch.disconnect();
  }, []);

  return (
    <div ref={box} className={className} onScroll={look} {...(label && { role: "region", "aria-label": label, tabIndex: 0 })}>
      {children}
    </div>
  );
}
