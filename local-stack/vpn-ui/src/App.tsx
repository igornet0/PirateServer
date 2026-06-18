import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  ChevronDown,
  ChevronRight,
  Gauge,
  Globe,
  Loader2,
  Plus,
  Power,
  Settings,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { useAppSettings } from "./appSettings";
import { AddKeyModal } from "./components/AddKeyModal";
import { DeleteProfileModal } from "./components/DeleteProfileModal";
import {
  ConnectProgressModal,
  type ConnectStep,
} from "./components/ConnectProgressModal";
import { AdminPasswordModal } from "./components/AdminPasswordModal";
import { ManualImportModal } from "./components/ManualImportModal";
import { UpdateModal } from "./components/UpdateModal";
import { ConnectionStatusPill } from "./components/ConnectionStatusPill";
import { SettingsModal } from "./components/SettingsModal";
import {
  AllowlistSuggestionToast,
  fetchPendingSuggestions,
  type AllowlistSuggestion,
} from "./AllowlistSuggestionToast";
import type { ru } from "./locales/ru";
import { inferConnectFailedStep, resolveConnectError } from "./connectError";
import {
  advanceConnectStep,
  initialConnectSteps,
  markConnectError,
  markConnectSuccess,
  waitForVpnRunning,
} from "./connectSteps";
import { useConnectionTimer } from "./hooks/useConnectionTimer";
import { useActiveTimeRemaining } from "./hooks/useActiveTimeRemaining";
import { useSetupLog } from "./hooks/useSetupLog";
import { pickQrPayload } from "./qrImport";
import { formatRemainingTime } from "./sessionExpiryDisplay";
import type { SessionLimitsInfo } from "./sessionLimitsDisplay";
import {
  connectStartCommand,
  connectStopCommand,
  detectMobile,
  isMobileSync,
  statusCommand,
} from "./platform";
import { parseVpnBundleImport } from "./vpnBundle";
import {
  formatSpeedTestResult,
  loadCachedSpeedTest,
  runTunnelSpeedTest,
  type TunnelSpeedTestResult,
} from "./speedTest";

type VpnStatus = {
  running: boolean;
  mode?: string;
  listen: string;
  lastError: string | null;
};

type VpnProfile = {
  id: string;
  url: string;
  board_label: string;
  configured_at_ms: number;
};

type VpnProfilesFile = {
  profiles: VpnProfile[];
  active_id?: string | null;
};

type UpdateRelease = {
  id: number;
  version: string;
  downloadUrl: string;
  sha256: string;
  sizeBytes: number;
  artifactKind: string;
  notes?: string | null;
};

type UpdateCheck = {
  updateRequired: boolean;
  minVersion: string;
  currentVersion: string;
  release?: UpdateRelease | null;
  vpnClientUpdateUrl: string;
};

export function App() {
  const { t, tr } = useAppSettings();
  const [status, setStatus] = useState<VpnStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [bundleText, setBundleText] = useState("");
  const [vpnProfiles, setVpnProfiles] = useState<VpnProfile[]>([]);
  const [selectedVpnId, setSelectedVpnId] = useState("");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [addKeyOpen, setAddKeyOpen] = useState(false);
  const [manualImportOpen, setManualImportOpen] = useState(false);
  const [deleteTargetId, setDeleteTargetId] = useState<string | null>(null);
  const [serversExpanded, setServersExpanded] = useState(true);
  const [connectOpen, setConnectOpen] = useState(false);
  const [connectSteps, setConnectSteps] = useState<ConnectStep[]>([]);
  const [connectError, setConnectError] = useState<string | null>(null);
  const [updateCheck, setUpdateCheck] = useState<UpdateCheck | null>(null);
  const [adminPasswordOpen, setAdminPasswordOpen] = useState(false);
  const [adminPasswordResolver, setAdminPasswordResolver] = useState<
    ((ok: boolean) => void) | null
  >(null);
  const [sessionExpiry, setSessionExpiry] = useState<SessionLimitsInfo | null>(null);
  const [resolvedLastError, setResolvedLastError] = useState<string | null>(null);
  const [speedTestResults, setSpeedTestResults] = useState<
    Record<string, TunnelSpeedTestResult>
  >({});
  const [speedTestingId, setSpeedTestingId] = useState<string | null>(null);
  const [allowlistSuggestion, setAllowlistSuggestion] =
    useState<AllowlistSuggestion | null>(null);
  const [allowlistBusy, setAllowlistBusy] = useState(false);
  const seenAllowlistIdsRef = useRef<Set<string>>(new Set());
  const connectInFlightRef = useRef(false);

  const hasProfiles = vpnProfiles.length > 0;
  const isRunning = Boolean(status?.running);
  const connectionTimer = useConnectionTimer(isRunning);
  const activeTimeRemaining = useActiveTimeRemaining(sessionExpiry, isRunning, tr);
  const { lines: setupLogLines, reset: resetSetupLog } = useSetupLog(connectOpen);

  const stepLabels = useCallback(
    () => ({
      setup: t("stepSetup"),
      auth: t("stepAuth"),
      singbox: t("stepSingbox"),
      tun: t("stepTun"),
      permission: t("stepPermission"),
      grpc: t("stepGrpc"),
      done: t("stepDone"),
      error: t("stepError"),
    }),
    [t],
  );

  const tv = useCallback(
    (key: keyof typeof ru, vars?: Record<string, string>) => {
      let text = t(key);
      if (vars) {
        for (const [k, v] of Object.entries(vars)) {
          text = text.split(`{${k}}`).join(v);
        }
      }
      return text;
    },
    [t],
  );

  const refreshStatus = useCallback(async () => {
    try {
      const s = await invoke<VpnStatus>(statusCommand());
      setStatus({
        ...s,
        lastError: s.lastError ?? null,
      });
      return {
        running: s.running,
        lastError: s.lastError ?? null,
      };
    } catch {
      setStatus(null);
      return { running: false, lastError: null };
    }
  }, []);

  const loadProfiles = useCallback(async () => {
    try {
      const raw = await invoke<string>("vpn_list_profiles");
      const file = JSON.parse(raw) as VpnProfilesFile;
      const profiles = file.profiles ?? [];
      setVpnProfiles(profiles);
      const active = file.active_id?.trim() || profiles[0]?.id || "";
      setSelectedVpnId((prev) => (profiles.some((p) => p.id === prev) ? prev : active));
    } catch {
      setVpnProfiles([]);
    }
  }, []);

  const refreshUpdateCheck = useCallback(async () => {
    try {
      const check = await invoke<UpdateCheck>("vpn_check_update");
      setUpdateCheck(check.updateRequired ? check : null);
    } catch {
      setUpdateCheck(null);
    }
  }, []);

  const refreshTray = useCallback(() => {
    if (isMobileSync()) return;
    void invoke("vpn_refresh_tray").catch(() => {});
  }, []);

  const refreshSessionExpiry = useCallback(async (boardId?: string) => {
    const id = boardId ?? selectedVpnId;
    if (!id) {
      setSessionExpiry(null);
      return;
    }
    try {
      const info = await invoke<SessionLimitsInfo>("vpn_session_expiry", {
        boardId: id,
      });
      setSessionExpiry(info);
    } catch {
      setSessionExpiry(null);
    }
  }, [selectedVpnId]);

  const selectProfile = useCallback(
    async (profileId: string) => {
      setSelectedVpnId(profileId);
      try {
        await invoke("vpn_set_active_profile", { profileId });
        await refreshSessionExpiry(profileId);
        refreshTray();
      } catch {
        /* ignore */
      }
    },
    [refreshSessionExpiry, refreshTray],
  );

  const confirmDeleteProfile = useCallback(async () => {
    const profileId = deleteTargetId;
    if (!profileId) return;
    setBusy(true);
    try {
      await invoke("vpn_remove_profile", { profileId });
      toast.success(t("profileDeleted"));
      setDeleteTargetId(null);
      await loadProfiles();
      await refreshStatus();
      refreshTray();
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      toast.error(msg || t("profileDeleteError"));
    } finally {
      setBusy(false);
    }
  }, [deleteTargetId, t, loadProfiles, refreshStatus, refreshTray]);

  useEffect(() => {
    void detectMobile();
  }, []);

  useEffect(() => {
    void refreshStatus();
    void loadProfiles();
    void refreshUpdateCheck();
    const id = window.setInterval(() => void refreshStatus(), 4000);
    return () => window.clearInterval(id);
  }, [refreshStatus, loadProfiles, refreshUpdateCheck]);

  useEffect(() => {
    void refreshSessionExpiry(selectedVpnId);
    const id = window.setInterval(() => {
      void refreshSessionExpiry(selectedVpnId);
    }, isRunning ? 5000 : 30000);
    return () => window.clearInterval(id);
  }, [selectedVpnId, refreshSessionExpiry, isRunning]);

  useEffect(() => {
    if (!isRunning) {
      setAllowlistSuggestion(null);
      return;
    }
    const poll = async () => {
      const items = await fetchPendingSuggestions();
      const next = items.find((s) => !seenAllowlistIdsRef.current.has(s.id));
      if (next) setAllowlistSuggestion(next);
    };
    void poll();
    const id = window.setInterval(() => void poll(), 15000);
    return () => window.clearInterval(id);
  }, [isRunning]);

  const onDismissAllowlist = useCallback(async () => {
    if (!allowlistSuggestion) return;
    setAllowlistBusy(true);
    try {
      await invoke("allowlist_dismiss", { id: allowlistSuggestion.id });
      seenAllowlistIdsRef.current.add(allowlistSuggestion.id);
      setAllowlistSuggestion(null);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      toast.error(msg);
    } finally {
      setAllowlistBusy(false);
    }
  }, [allowlistSuggestion]);

  const onAcceptedAllowlist = useCallback(() => {
    if (allowlistSuggestion) {
      seenAllowlistIdsRef.current.add(allowlistSuggestion.id);
      toast.success(t("allowlistAccepted"));
    }
    setAllowlistSuggestion(null);
  }, [allowlistSuggestion, t]);

  useEffect(() => {
    if (!isRunning) {
      setSpeedTestResults({});
      return;
    }
    if (!selectedVpnId) {
      setSpeedTestResults({});
      return;
    }
    const cached = loadCachedSpeedTest(selectedVpnId);
    setSpeedTestResults(cached?.ok ? { [selectedVpnId]: cached } : {});
  }, [isRunning, selectedVpnId]);

  const onRunSpeedTest = useCallback(
    async (profileId: string) => {
      if (!isRunning || profileId !== selectedVpnId || speedTestingId) return;
      setSpeedTestingId(profileId);
      try {
        const result = await runTunnelSpeedTest(profileId);
        if (!result.ok) {
          toast.error(result.error?.trim() || t("speedTestFailed"));
          return;
        }
        setSpeedTestResults((prev) => ({ ...prev, [profileId]: result }));
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        toast.error(msg || t("speedTestFailed"));
      } finally {
        setSpeedTestingId(null);
      }
    },
    [isRunning, selectedVpnId, speedTestingId, t],
  );

  useEffect(() => {
    const raw = status?.lastError?.trim();
    if (!raw) {
      setResolvedLastError(null);
      return;
    }
    let cancelled = false;
    void resolveConnectError(raw, t, { limits: sessionExpiry, tr }).then((msg) => {
      if (!cancelled) setResolvedLastError(msg);
    });
    return () => {
      cancelled = true;
    };
  }, [status?.lastError, sessionExpiry, t, tr]);

  const onApplyBundle = async (rawInput?: string) => {
    const raw = (rawInput ?? bundleText).trim();
    if (!raw) {
      toast.error(t("pasteBundle"));
      return;
    }
    setBusy(true);
    try {
      let bundleJson = raw;
      try {
        bundleJson = parseVpnBundleImport(JSON.parse(raw));
      } catch {
        bundleJson = raw;
      }
      const profileJson = await invoke<string>("vpn_apply_bundle", { bundleJson });
      const profile = JSON.parse(profileJson) as VpnProfile;
      toast.success(t("bundleApplied"));
      setBundleText("");
      setManualImportOpen(false);
      setAddKeyOpen(false);
      await loadProfiles();
      setSelectedVpnId(profile.id);
      await refreshSessionExpiry(profile.id);
      refreshTray();
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      toast.error(msg || t("bundleError"));
    } finally {
      setBusy(false);
    }
  };

  const onImportFromClipboard = async () => {
    setAddKeyOpen(false);
    try {
      const text = (await navigator.clipboard.readText()).trim();
      if (!text) {
        toast.error(t("clipboardEmpty"));
        return;
      }
      await onApplyBundle(text);
    } catch {
      toast.error(t("clipboardError"));
    }
  };

  const onImportQr = async () => {
    setAddKeyOpen(false);
    try {
      const decoded = await pickQrPayload();
      if (!decoded) {
        toast.error(t("qrError"));
        return;
      }
      toast.success(t("qrDecoded"));
      await onApplyBundle(decoded);
    } catch (e) {
      toast.error(e instanceof Error ? e.message : String(e));
    }
  };

  const onOpenManualImport = () => {
    setAddKeyOpen(false);
    setManualImportOpen(true);
  };

  const ensureAdminPassword = useCallback((): Promise<boolean> => {
    if (isMobileSync()) {
      return Promise.resolve(true);
    }
    return new Promise(async (resolve) => {
      try {
        const [needsAdmin, hasPassword] = await Promise.all([
          invoke<boolean>("vpn_needs_admin"),
          invoke<boolean>("vpn_has_admin_password"),
        ]);
        if (!needsAdmin || hasPassword) {
          resolve(true);
          return;
        }
      } catch {
        resolve(true);
        return;
      }
      setAdminPasswordResolver(() => (ok: boolean) => {
        resolve(ok);
      });
      setAdminPasswordOpen(true);
    });
  }, []);

  const runConnectWithProgress = async (boardId: string | null) => {
    if (connectInFlightRef.current) {
      return;
    }
    connectInFlightRef.current = true;
    try {
      await runConnectWithProgressInner(boardId);
    } finally {
      connectInFlightRef.current = false;
    }
  };

  const runConnectWithProgressInner = async (boardId: string | null) => {
    try {
      const check = await invoke<UpdateCheck>("vpn_check_update");
      if (check.updateRequired) {
        setUpdateCheck(check);
        return;
      }
      setUpdateCheck(null);
    } catch {
      /* ignore update check errors — connect may still work */
    }

    setConnectError(null);
    resetSetupLog();

    let steps = initialConnectSteps(stepLabels());
    setConnectSteps(steps);
    setConnectOpen(true);

    const isAlreadyRunningError = (msg: string) =>
      msg.toLowerCase().includes("already running");

    const startVpnOnce = async (retryAfterStop: boolean) => {
      try {
        await invoke(connectStartCommand(), { boardId });
        return true;
      } catch (e) {
        const raw = e instanceof Error ? e.message : String(e);
        if (!retryAfterStop && isAlreadyRunningError(raw) && !isMobileSync()) {
          const adminOk = await ensureAdminPassword();
          if (!adminOk) {
            throw e;
          }
          await invoke(connectStopCommand());
          await new Promise((r) => setTimeout(r, 800));
          await invoke(connectStartCommand(), { boardId });
          return true;
        }
        throw e;
      }
    };

    try {
      const check = await invoke<{ needsSetup: boolean; platform: string }>("vpn_check_setup");
      steps = initialConnectSteps(stepLabels(), { includeSetup: check.needsSetup });
      setConnectSteps(steps);

      if (check.needsSetup) {
        try {
          await invoke("vpn_run_setup");
        } catch (e) {
          const msg = e instanceof Error ? e.message : String(e);
          setConnectSteps(markConnectError(steps, "setup"));
          setConnectError(msg || t("setupFailed"));
          return;
        }
        steps = advanceConnectStep(steps, "auth");
        setConnectSteps(steps);
      }

      if (!isMobileSync()) {
        const adminOk = await ensureAdminPassword();
        if (!adminOk) {
          setConnectSteps(markConnectError(steps, "auth"));
          setConnectError(t("adminCancelled"));
          return;
        }
      }

      steps = advanceConnectStep(steps, "singbox");
      setConnectSteps(steps);
      await new Promise((r) => setTimeout(r, 400));

      if (isMobileSync()) {
        steps = advanceConnectStep(steps, "permission");
        setConnectSteps(steps);
        const granted = await invoke<boolean>("vpn_mobile_request_permission");
        if (!granted) {
          setConnectSteps(markConnectError(steps, "permission"));
          setConnectError(t("vpnPermissionDenied"));
          return;
        }
      } else {
        steps = advanceConnectStep(steps, "tun");
        setConnectSteps(steps);
        await new Promise((r) => setTimeout(r, 400));
      }

      await startVpnOnce(false);

      steps = advanceConnectStep(steps, "grpc");
      setConnectSteps(steps);

      const result = await waitForVpnRunning(refreshStatus);
      if (!result.ok) {
        const msg = await resolveConnectError(result.error, t, {
          limits: sessionExpiry,
          tr,
        });
        setConnectSteps(markConnectError(steps, inferConnectFailedStep(msg, result.error)));
        setConnectError(msg);
        return;
      }

      setConnectSteps(markConnectSuccess(steps));
      await refreshStatus();
      await refreshSessionExpiry(boardId ?? selectedVpnId);
    } catch (e) {
      const raw = e instanceof Error ? e.message : String(e);
      const msg = raw.toLowerCase().includes("cancelled")
        ? t("adminCancelled")
        : await resolveConnectError(raw, t, { limits: sessionExpiry, tr });
      setConnectSteps((prev) =>
        markConnectError(
          prev.length ? prev : initialConnectSteps(stepLabels()),
          inferConnectFailedStep(msg, raw),
        ),
      );
      setConnectError(msg);
    }
  };

  const onToggleVpn = async () => {
    setBusy(true);
    try {
      if (status?.running) {
        const adminOk = await ensureAdminPassword();
        if (!adminOk) {
          toast.error(t("adminCancelled"));
          return;
        }
        await invoke(connectStopCommand());
        setConnectOpen(false);
      } else {
        const profile = vpnProfiles.find((p) => p.id === selectedVpnId);
        await runConnectWithProgress(profile?.board_label ?? null);
      }
      await refreshStatus();
      refreshTray();
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      toast.error(msg);
    } finally {
      setBusy(false);
    }
  };

  const onToggleVpnRef = useRef(onToggleVpn);
  onToggleVpnRef.current = onToggleVpn;

  useEffect(() => {
    const unsubs: Array<() => void> = [];
    void listen<string>("tray-profile-changed", (ev) => {
      const id = ev.payload?.trim();
      if (id) {
        setSelectedVpnId(id);
        void refreshSessionExpiry(id);
      }
    }).then((u) => unsubs.push(u));
    void listen("tray-connect-request", () => {
      void onToggleVpnRef.current();
    }).then((u) => unsubs.push(u));
    void listen("tray-disconnect-request", () => {
      void onToggleVpnRef.current();
    }).then((u) => unsubs.push(u));
    void listen<boolean>("tray-status-changed", () => {
      void refreshStatus();
      refreshTray();
    }).then((u) => unsubs.push(u));
    return () => {
      for (const u of unsubs) u();
    };
  }, [refreshStatus, refreshTray, refreshSessionExpiry]);

  const sessionRemaining =
    sessionExpiry && !sessionExpiry.unlimited && !sessionExpiry.expired
      ? sessionExpiry.remainingMs
      : null;
  const statusTimeLabel = sessionExpiry?.expired
    ? t("sessionExpiredBadge")
    : activeTimeRemaining?.label ??
      (sessionRemaining != null ? formatRemainingTime(sessionRemaining, tr) : null);
  const statusTimeWarn =
    Boolean(sessionExpiry?.expired) ||
    Boolean(activeTimeRemaining?.warn) ||
    Boolean(
      sessionExpiry &&
        !sessionExpiry.unlimited &&
        !sessionExpiry.expired &&
        sessionExpiry.expiringSoon,
    );

  return (
    <div className="vpn-shell relative mx-auto flex min-h-screen max-w-md flex-col px-4 pb-6 pt-4">
      <header className="flex items-center justify-between">
        <button
          type="button"
          onClick={() => setSettingsOpen(true)}
          className="icon-btn"
          aria-label={t("settingsTitle")}
        >
          <Settings className="h-5 w-5" />
        </button>
        <button
          type="button"
          onClick={() => setAddKeyOpen(true)}
          className="icon-btn"
          aria-label={t("addKeyTitle")}
        >
          <Plus className="h-5 w-5" />
        </button>
      </header>

      <div className="mb-4 text-center">
        <img src="./logo.png" alt="PirateVPN" className="vpn-brand-logo" />
        <h1 className="vpn-brand-title">{t("title")}</h1>
        <div className="mt-3 flex justify-center">
          <ConnectionStatusPill
            connected={isRunning}
            statusLabel={isRunning ? t("connected") : t("disconnected")}
            timeLabel={statusTimeLabel}
            timeWarn={statusTimeWarn}
          />
        </div>
      </div>

      <SettingsModal open={settingsOpen} onClose={() => setSettingsOpen(false)} />
      {allowlistSuggestion ? (
        <AllowlistSuggestionToast
          suggestion={allowlistSuggestion}
          boardId={selectedVpnId || null}
          onDismiss={() => void onDismissAllowlist()}
          onAccepted={onAcceptedAllowlist}
          t={tv}
          busy={allowlistBusy}
        />
      ) : null}
      <AddKeyModal
        open={addKeyOpen}
        onClose={() => setAddKeyOpen(false)}
        onClipboard={() => void onImportFromClipboard()}
        onQr={() => void onImportQr()}
        onManual={onOpenManualImport}
      />
      <ManualImportModal
        open={manualImportOpen}
        busy={busy}
        value={bundleText}
        onChange={setBundleText}
        onClose={() => setManualImportOpen(false)}
        onApply={() => void onApplyBundle()}
      />
      <DeleteProfileModal
        open={deleteTargetId !== null}
        profileName={deleteTargetId ?? ""}
        busy={busy}
        onClose={() => setDeleteTargetId(null)}
        onConfirm={() => void confirmDeleteProfile()}
      />
      <AdminPasswordModal
        open={adminPasswordOpen}
        onClose={() => {
          setAdminPasswordOpen(false);
          adminPasswordResolver?.(false);
          setAdminPasswordResolver(null);
        }}
        onConfirm={async (password) => {
          await invoke("vpn_set_admin_password", { password });
          setAdminPasswordOpen(false);
          adminPasswordResolver?.(true);
          setAdminPasswordResolver(null);
        }}
      />
      <ConnectProgressModal
        open={connectOpen}
        steps={connectSteps}
        errorMessage={connectError}
        setupLogLines={setupLogLines}
        onClose={() => setConnectOpen(false)}
      />
      {updateCheck?.updateRequired ? (
        <UpdateModal check={updateCheck} t={t} onApplied={() => void refreshUpdateCheck()} />
      ) : null}

      <main className="flex flex-1 flex-col items-center justify-center py-8">
        {hasProfiles ? (
          <button
            type="button"
            onClick={() => void onToggleVpn()}
            disabled={busy}
            className={`power-button group ${isRunning ? "power-button--on" : ""}`}
            aria-label={isRunning ? t("disconnect") : t("connect")}
          >
            {isRunning ? (
              <>
                <span className="power-button__ring power-button__ring--1" />
                <span className="power-button__ring power-button__ring--2" />
                <span className="power-button__ring power-button__ring--3" />
              </>
            ) : null}
            <span className="power-button__inner">
              {busy ? (
                <Loader2 className="h-10 w-10 animate-spin" />
              ) : (
                <Power className="h-10 w-10" />
              )}
              <span className="mt-3 text-sm font-bold uppercase tracking-wider">
                {isRunning ? t("connectedUpper") : t("disconnectedUpper")}
              </span>
              {isRunning ? (
                <span className="mt-1 font-mono text-xs opacity-70">{connectionTimer}</span>
              ) : null}
            </span>
          </button>
        ) : (
          <button
            type="button"
            onClick={() => setAddKeyOpen(true)}
            disabled={busy}
            className="add-key-button"
          >
            {busy ? (
              <Loader2 className="h-8 w-8 animate-spin" />
            ) : (
              <Plus className="h-8 w-8" />
            )}
            <span className="mt-3 text-sm font-semibold">{t("addKey")}</span>
          </button>
        )}

        {resolvedLastError && !connectOpen ? (
          <p className="mt-6 max-w-xs text-center text-xs text-rose-400">{resolvedLastError}</p>
        ) : null}

      </main>

      {hasProfiles ? (
        <section className="server-list-panel">
          <button
            type="button"
            onClick={() => setServersExpanded((v) => !v)}
            className="flex w-full items-center gap-2 text-left"
          >
            {serversExpanded ? (
              <ChevronDown className="text-muted h-4 w-4" />
            ) : (
              <ChevronRight className="text-muted h-4 w-4" />
            )}
            <span className="text-on-surface flex-1 text-sm font-medium">{t("serverList")}</span>
          </button>

          {serversExpanded ? (
            <ul className="mt-3 flex flex-col gap-1">
              {vpnProfiles.map((profile) => {
                const active = profile.id === selectedVpnId;
                const canSpeedTest = active && isRunning;
                const speedResult = speedTestResults[profile.id];
                const speedTesting = speedTestingId === profile.id;
                const speedLabel = speedResult ? formatSpeedTestResult(speedResult) : null;
                return (
                  <li key={profile.id}>
                    <div
                      className={`flex items-center gap-1 rounded-xl transition-colors ${
                        active ? "server-item-active" : "hover:bg-black/5 dark:hover:bg-white/5"
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() => void selectProfile(profile.id)}
                        className="flex min-w-0 flex-1 items-center gap-3 px-3 py-3 text-left"
                      >
                        <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-gold/15 bg-black/25 dark:bg-black/40">
                          <Globe className="h-5 w-5 text-accent" />
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="text-on-surface block truncate text-sm font-medium">
                            {profile.id}
                          </span>
                          <span className="text-muted block truncate text-xs">
                            {profile.board_label}
                          </span>
                          {speedLabel ? (
                            <span className="text-accent mt-0.5 block truncate text-xs tabular-nums">
                              {speedLabel}
                            </span>
                          ) : null}
                        </span>
                        {active && isRunning ? (
                          <span className="text-xs text-emerald-500 dark:text-emerald-400">
                            {t("connected")}
                          </span>
                        ) : null}
                        <ChevronRight className="text-muted h-4 w-4 shrink-0" />
                      </button>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          void onRunSpeedTest(profile.id);
                        }}
                        disabled={busy || !canSpeedTest || speedTestingId !== null}
                        className="rounded-lg p-2 text-accent/80 transition-colors hover:bg-black/5 hover:text-accent disabled:cursor-not-allowed disabled:opacity-40 dark:hover:bg-white/5"
                        aria-label={t("speedTest")}
                        title={canSpeedTest ? t("speedTest") : t("speedTestNeedConnect")}
                      >
                        {speedTesting ? (
                          <Loader2 className="h-4 w-4 animate-spin" />
                        ) : (
                          <Gauge className="h-4 w-4" />
                        )}
                      </button>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          setDeleteTargetId(profile.id);
                        }}
                        disabled={busy}
                        className="mr-2 rounded-lg p-2 text-rose-400/80 transition-colors hover:bg-rose-950/30 hover:text-rose-300 disabled:opacity-50 dark:hover:bg-rose-950/50"
                        aria-label={t("deleteProfile")}
                        title={t("deleteProfile")}
                      >
                        <Trash2 className="h-4 w-4" />
                      </button>
                    </div>
                  </li>
                );
              })}
            </ul>
          ) : null}
        </section>
      ) : null}
    </div>
  );
}
