import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { LocaleProvider } from "./i18n/context";
import { detectLocale } from "./i18n/messages";
import "./styles.css";

const root = document.getElementById("root");
if (!root) throw new Error("missing #root element");

const locale = detectLocale(navigator.languages);
document.documentElement.lang = locale;

createRoot(root).render(
  <StrictMode>
    <LocaleProvider locale={locale}>
      <App />
    </LocaleProvider>
  </StrictMode>,
);
