const canDraw = () => document.createElement("canvas").getContext("webgl2") !== null;

const near = new IntersectionObserver(
  (entries) => {
    for (const { isIntersecting, target } of entries) {
      if (!isIntersecting) continue;
      near.unobserve(target);
      void import("../glass/mount").then(({ mount }) => mount(target as HTMLElement));
    }
  },
  { rootMargin: "400px" },
);

function start(): void {
  if (!canDraw()) return;
  for (const element of document.querySelectorAll("[data-glass]")) near.observe(element);
}

const whenIdle = () => ("requestIdleCallback" in window ? requestIdleCallback(start, { timeout: 2000 }) : setTimeout(start, 200));

if (document.readyState === "complete") whenIdle();
else addEventListener("load", whenIdle, { once: true });
