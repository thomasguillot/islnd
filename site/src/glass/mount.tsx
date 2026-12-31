import { Backing } from "@islnd/glass/page";
import { createPortal } from "react-dom";
import { createRoot, hydrateRoot } from "react-dom/client";
import { AddressField, NameField } from "./fields";
import { HeroButtons } from "./HeroButtons";

const parts = { buttons: HeroButtons, address: AddressField, name: NameField };

export function mount(element: HTMLElement): void {
  const name = element.dataset.glass as keyof typeof parts | "dock";
  if (name === "dock") {
    createRoot(document.createElement("div")).render(createPortal(<Backing />, element));
    return;
  }
  const Part = parts[name];
  hydrateRoot(element, <Part />);
}
