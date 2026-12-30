import { followMac, setReduceTransparency } from "@islnd/glass";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { App } from "./App";
import { onTransparency } from "./bindings";
import { setUpI18n } from "./i18n";
import "./styles/index.css";

followMac();
void onTransparency(setReduceTransparency);

const i18n = setUpI18n(navigator.language);
document.documentElement.lang = i18n.language;

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <I18nextProvider i18n={i18n}>
      <App />
    </I18nextProvider>
  </StrictMode>,
);
