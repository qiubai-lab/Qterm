import { pauseData } from "./dataAccess";
import React from "react";
import ReactDOM from "react-dom/client";
import { ServerApp } from "./ServerApp";
import { DEFAULT_APP_THEME } from "../app/theme/themePreset";
pauseData();
document.documentElement.dataset.theme = DEFAULT_APP_THEME;
ReactDOM.createRoot(document.getElementById("root")!).render(<React.StrictMode><ServerApp/></React.StrictMode>);
