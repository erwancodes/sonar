import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource/stack-sans-headline/latin-300.css";
import "@fontsource/stack-sans-text/latin-400.css";
import "@fontsource/stack-sans-text/latin-500.css";
import "./styles.css";
import App from "./App";

// Thème appliqué avant le premier rendu pour éviter un flash.
try {
  const s = JSON.parse(localStorage.getItem("sonar.settings") ?? "{}");
  const dark = s.theme === "dark" || ((!s.theme || s.theme === "system") && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
} catch {
  /* défaut : clair */
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
