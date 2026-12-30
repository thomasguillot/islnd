import { findSymbol } from "@islnd/ui/symbols";
import { demo } from "./demo";
import { stamp } from "./stamp";

const postcard = { name: demo.symbol, label: "Stamp", path: stamp };

/** Postcard's own icon, or one of the app's symbols. */
export const symbolOf = (name: string) => (name === demo.symbol ? postcard : findSymbol(name)!);
