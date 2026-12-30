import { useLayoutEffect, useRef, type ReactNode } from "react";

/** Fades out at its foot for as long as there is more below. */
export function Scroller({ className, children }: { className: string; children: ReactNode }) {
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
    <div ref={box} className={className} onScroll={look}>
      {children}
    </div>
  );
}
