import { Cable, FolderOpen, Globe, HardDrive, LayoutDashboard, Link2, Plug, Shield } from "lucide-react";
import React from "react";
import { useI18n } from "./i18n";

export type MainTab =
  | "overview"
  | "projects"
  | "connection"
  | "connections"
  | "internet"
  | "vpn"
  | "storage"
  | "tunnels";

const navBtn =
  "flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left text-sm font-medium transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-red-600/60";

export const SidebarNav = React.memo(function SidebarNav({
  mainTab,
  onTab,
  vpnSessionActive = false,
}: {
  mainTab: MainTab;
  onTab: (t: MainTab) => void;
  /** When false, VPN tab is visible but styled as needing control-api JWT. */
  vpnSessionActive?: boolean;
}) {
  const { t } = useI18n();
  /** Order matches default tab (`projects`) to reduce navigation/entry mismatch. */
  const items: { id: MainTab; label: string; icon: React.ReactNode; needsJwt?: boolean }[] = [
    { id: "projects", label: t("sidebar.projects"), icon: <FolderOpen className="h-4 w-4 shrink-0 text-red-400/90" /> },
    { id: "overview", label: t("sidebar.overview"), icon: <LayoutDashboard className="h-4 w-4 shrink-0 text-red-400/90" /> },
    { id: "connection", label: t("sidebar.connection"), icon: <Link2 className="h-4 w-4 shrink-0 text-red-400/90" /> },
    { id: "connections", label: t("sidebar.connections"), icon: <Plug className="h-4 w-4 shrink-0 text-red-400/90" /> },
    { id: "internet", label: t("sidebar.internet"), icon: <Globe className="h-4 w-4 shrink-0 text-red-400/90" /> },
    {
      id: "vpn",
      label: t("sidebar.vpn"),
      icon: <Shield className="h-4 w-4 shrink-0 text-red-400/90" />,
      needsJwt: !vpnSessionActive,
    },
    { id: "tunnels", label: t("sidebar.tunnels"), icon: <Cable className="h-4 w-4 shrink-0 text-red-400/90" /> },
    { id: "storage", label: t("sidebar.storage"), icon: <HardDrive className="h-4 w-4 shrink-0 text-red-400/90" /> },
  ];

  return (
    <nav className="flex flex-col gap-0.5 p-2" aria-label={t("sidebar.sections")}>
      {items.map(({ id, label, icon, needsJwt }) => {
        const active = mainTab === id;
        return (
          <button
            key={id}
            type="button"
            onClick={() => onTab(id)}
            title={needsJwt ? t("vpn.sidebarHint") : undefined}
            className={`${navBtn} ${
              active
                ? "border-l-2 border-red-600 bg-red-950/35 text-red-50 shadow-glow"
                : needsJwt
                  ? "border-l-2 border-transparent text-slate-500 hover:bg-red-950/15 hover:text-slate-300"
                  : "border-l-2 border-transparent text-slate-400 hover:bg-red-950/20 hover:text-red-100"
            }`}
          >
            {icon}
            <span className="min-w-0 truncate">{label}</span>
            {needsJwt ? (
              <span className="ml-auto shrink-0 rounded bg-amber-950/50 px-1.5 py-0.5 text-[10px] font-medium uppercase tracking-wide text-amber-200/80">
                JWT
              </span>
            ) : null}
          </button>
        );
      })}
    </nav>
  );
});
