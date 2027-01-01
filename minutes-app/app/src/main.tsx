import React from "react";
import ReactDOM from "react-dom/client";
import "./styles.css";
import { Alert, Prompt, Pill, Notice } from "./Popovers";
import { Main } from "./MainWindow";

const view = new URLSearchParams(location.search).get("view") ?? "main";
const mq = window.matchMedia("(prefers-color-scheme: dark)");
const applyTheme = () => { document.documentElement.dataset.theme = mq.matches ? "dark" : "light"; };
applyTheme();
mq.addEventListener("change", applyTheme);
if (view !== "main") document.documentElement.classList.add("popover");

function Root() {
  if (view.startsWith("prompt")) return <Prompt />;
  if (view.startsWith("pill")) return <Pill />;
  if (view.startsWith("notice")) return <Notice />;
  if (view.startsWith("alert")) return <Alert />;
  return <Main />;
}

ReactDOM.createRoot(document.getElementById("root")!).render(<React.StrictMode><Root /></React.StrictMode>);
