import { findSymbol } from "@islnd/ui/symbols";
import { demo } from "./demo";
import { perforated } from "./stamp";

const postcard = {
  name: demo.symbol,
  label: "Stamp",
  path: `${perforated(196, 235.2, 4, 5, 13.7, 30, 10)}M59.4 39.4V215.8H196.6V39.4ZM123.1 63.9V152.1H76.6C88.8 117.8 106 88.4 123.1 63.9ZM135.4 83.5C157.4 108 172.1 132.5 177 152.1H135.4ZM71.7 164.4H184.4C179.5 186.4 167.2 196.2 152.5 196.2H103.5C88.8 196.2 76.6 186.4 71.7 164.4Z`,
};

/** Postcard's own icon, or one of the app's symbols. */
export const symbolOf = (name: string) => (name === demo.symbol ? postcard : findSymbol(name)!);
