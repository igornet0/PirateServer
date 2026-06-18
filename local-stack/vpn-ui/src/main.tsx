import React from "react";
import ReactDOM from "react-dom/client";
import { Toaster } from "sonner";
import { App } from "./App";
import { AppSettingsProvider, useAppSettings } from "./appSettings";
import { RulesWindowPage } from "./RulesWindowPage";
import "./index.css";

function AppRoot() {
  const params = new URLSearchParams(window.location.search);
  if (params.get("rulesWindow") === "1") {
    return <RulesWindowPage />;
  }
  return <App />;
}

function ThemedToaster() {
  const { theme } = useAppSettings();
  return (
    <Toaster
      theme={theme}
      position="top-center"
      toastOptions={{
        style:
          theme === "dark"
            ? {
                background: "#0a0a0a",
                border: "1px solid rgba(212, 175, 55, 0.25)",
                color: "#e2e8f0",
              }
            : {
                background: "#fffdf9",
                border: "1px solid rgba(212, 175, 55, 0.4)",
                color: "#44403c",
                boxShadow: "0 4px 20px rgba(120, 90, 40, 0.08)",
              },
      }}
    />
  );
}

ReactDOM.createRoot(document.getElementById("app")!).render(
  <React.StrictMode>
    <AppSettingsProvider>
      <AppRoot />
      <ThemedToaster />
    </AppSettingsProvider>
  </React.StrictMode>,
);
