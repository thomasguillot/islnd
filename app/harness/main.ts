import { prepare } from "./fake-backend";

const text = new URLSearchParams(location.search).get("text");
if (text) document.documentElement.style.fontSize = `${text}%`;

await prepare();
await import("../src/main");
