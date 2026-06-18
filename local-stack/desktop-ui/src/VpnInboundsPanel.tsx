import { invoke } from "@tauri-apps/api/core";
import { copyToClipboard } from "./clipboard";
import {
  Check,
  CheckCircle2,
  Circle,
  Clock,
  Copy,
  Download,
  Key,
  Loader2,
  Plus,
  QrCode,
  RefreshCw,
  Shield,
  Shuffle,
  Trash2,
  Upload,
  UserPlus,
} from "lucide-react";
import React, { useCallback, useEffect, useState } from "react";

const VpnBundleQr = React.lazy(() =>
  import("./VpnBundleQr").then((m) => ({ default: m.VpnBundleQr })),
);
import { toast } from "sonner";
import { useI18n } from "./i18n";
import { useControlApiSession } from "./session/ControlApiSession";
import { ModalDialog } from "./ui/ModalDialog";
import {
  buildAuthVpnCmd,
  buildClientSettings,
  buildPolicyForAddTime,
  buildPolicyForCreate,
  buildRealityTlsHint,
  buildVpnCreateConfigExport,
  buildVpnSessionExport,
  buildWireConfigBody,
  clientRulesFormFromConnectionPreset,
  defaultRealityIngressForm,
  enrichAuthVpnBundle,
  formatVpnCreateError,
  activeHoursFromDatetime,
  datetimeLocalFromHours,
  datetimeLocalMinValue,
  formatActiveBudget,
  formatActiveTimeMs,
  formatActiveTimePreview,
  parseVpnBundleImport,
  parseVpnCreateTemplate,
  randomBoardLabel,
  randomIngressConfigJson,
  randomIngressPort,
  randomIngressTlsJson,
  randomPassword,
  randomRealityIngressConfigJson,
  randomToken,
  randomUuid,
  randomWireConfigForm,
  resolveActiveTimeParams,
  stealthPresetPolicyForm,
  type ActiveTimeInputMode,
  type ActiveTimeResolveError,
  type ClientRulesFormState,
  type ConnectionPreset,
  type CreateTemplatePrefill,
  type TrafficRulesPreset,
  type IngressExport,
  type IngressFormState,
  type PolicyFormState,
  type ProxySessionRow,
  type RealityIngressFormState,
  type SubscriptionCache,
  type WireConfigFormState,
} from "./vpnSessionExport";

type ProxySessionsPage = {
  items: ProxySessionRow[];
};

type CreateProxySessionResponse = {
  session_id: string;
  session_token: string;
  board_label?: string;
  bootstrap_url?: string | null;
  catalog_url?: string | null;
  auth_vpn_bundle?: Record<string, unknown> | null;
  auth_vpn_cmd?: string | null;
  public_id?: string | null;
  subscription_token?: string | null;
  subscription_url?: string | null;
  pirate_bootstrap_url?: string | null;
  ingress_reload?: IngressReloadStatus | null;
};

type IngressReloadStatus = {
  ok: boolean;
  skipped?: boolean;
  message?: string | null;
  ports?: number[];
};

function interpolateTemplate(template: string, vars: Record<string, string>): string {
  let s = template;
  for (const [k, v] of Object.entries(vars)) {
    s = s.replaceAll(`{${k}}`, v);
  }
  return s;
}

function notifyIngressReload(
  status: IngressReloadStatus | null | undefined,
  t: (key: string) => string,
): void {
  if (!status) return;
  if (status.ok) {
    if (status.ports?.length) {
      toast.success(
        interpolateTemplate(t("vpn.ingressReloadOk"), {
          ports: status.ports.join(", "),
        }),
      );
    }
    return;
  }
  if (status.skipped) return;
  const message = status.message?.trim() || t("vpn.ingressReloadFailedGeneric");
  toast.warning(
    interpolateTemplate(t("vpn.ingressReloadFailed"), { message }),
  );
}

type KeyModalData = {
  xrayJson: string;
  shareUri?: string;
  subscriptionUrl?: string;
};

const ACTIVE_HOUR_PRESETS = [1, 4, 8, 24, 72] as const;

const UNLIMITED_POLICY: PolicyFormState = {
  max_session_duration_sec: "-1",
  traffic_total_bytes: "-1",
  traffic_bytes_in_limit: "-1",
  traffic_bytes_out_limit: "-1",
  limit_duration_by_active_time: false,
};

const PRESET_POLICY: Record<ConnectionPreset, PolicyFormState> = {
  "stealth-rf": stealthPresetPolicyForm(),
  "reality-happ": stealthPresetPolicyForm(),
  simple: {
    max_session_duration_sec: "604800",
    traffic_total_bytes: String(5 * 1024 * 1024 * 1024),
    traffic_bytes_in_limit: "-1",
    traffic_bytes_out_limit: "-1",
    limit_duration_by_active_time: false,
  },
  complex: { ...UNLIMITED_POLICY },
  extrem: { ...UNLIMITED_POLICY },
};

const PRESET_WIRE_MODE: Record<ConnectionPreset, number> = {
  "stealth-rf": 0,
  "reality-happ": 0,
  simple: 5,
  complex: 4,
  extrem: 1,
};

const btnSmall =
  "inline-flex shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-panel-raised px-2 py-1.5 text-xs text-slate-300 hover:bg-red-950/30";

function activeTimeErrorKey(error: ActiveTimeResolveError): string {
  switch (error) {
    case "empty":
      return "vpn.activeEndDatetimeRequired";
    case "invalid":
      return "vpn.activeEndDatetimeInvalid";
    case "past":
      return "vpn.activeEndDatetimePast";
    default:
      return "vpn.activeHoursRequired";
  }
}

function wireFieldsVisible(preset: ConnectionPreset): {
  uuid: boolean;
  password: boolean;
  method: boolean;
  username: boolean;
  flow: boolean;
} {
  if (preset === "extrem" || preset === "reality-happ") {
    return { uuid: true, password: false, method: false, username: false, flow: true };
  }
  if (preset === "complex") {
    return { uuid: false, password: true, method: true, username: false, flow: false };
  }
  if (preset === "simple") {
    return { uuid: false, password: true, method: false, username: true, flow: false };
  }
  return { uuid: false, password: false, method: false, username: false, flow: false };
}

const btnBase =
  "inline-flex items-center justify-center gap-2 rounded-xl px-4 py-2.5 text-sm font-semibold transition-all duration-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-red-600/80 disabled:pointer-events-none disabled:opacity-50";

export type VpnInboundsPanelProps = {
  grpcConnected: boolean;
  onGoConnections: () => void;
  onOpenBookmarkConnect: () => void;
};

function VpnOnboarding({
  grpcConnected,
  sessionActive,
  onGoConnections,
  onOpenBookmarkConnect,
}: {
  grpcConnected: boolean;
  sessionActive: boolean;
  onGoConnections: () => void;
  onOpenBookmarkConnect: () => void;
}) {
  const { t } = useI18n();
  const steps = [
    {
      done: grpcConnected,
      label: t("vpn.step1Connections"),
      action: onGoConnections,
      actionLabel: t("vpn.goConnections"),
    },
    {
      done: sessionActive,
      label: t("vpn.step2Connect"),
      action: onOpenBookmarkConnect,
      actionLabel: t("vpn.openBookmarkConnect"),
    },
    {
      done: false,
      label: t("vpn.step3Create"),
      action: null as (() => void) | null,
      actionLabel: null as string | null,
    },
  ];

  return (
    <section className="rounded-lg border border-border-subtle bg-panel p-5 shadow-card">
      <h2 className="flex items-center gap-2 text-base font-semibold text-slate-100">
        <Shield className="h-5 w-5 text-red-500/90" />
        {t("sidebar.vpn")}
      </h2>
      <p className="mt-2 text-sm text-slate-400">{t("vpn.onboardingIntro")}</p>
      <ol className="mt-4 space-y-3">
        {steps.map((step, i) => (
          <li
            key={i}
            className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border-subtle/80 bg-black/20 px-3 py-2.5"
          >
            <div className="flex min-w-0 items-center gap-2">
              {step.done ? (
                <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" />
              ) : (
                <Circle className="h-4 w-4 shrink-0 text-slate-500" />
              )}
              <span className={`text-sm ${step.done ? "text-slate-300" : "text-slate-400"}`}>
                {step.label}
              </span>
            </div>
            {step.action && step.actionLabel && !step.done ? (
              <button
                type="button"
                onClick={step.action}
                className={`${btnBase} border border-red-800/50 bg-red-950/40 px-3 py-1.5 text-xs text-orange-100 hover:bg-red-950/60`}
              >
                {step.actionLabel}
              </button>
            ) : null}
          </li>
        ))}
      </ol>
    </section>
  );
}

export function VpnInboundsPanel({
  grpcConnected,
  onGoConnections,
  onOpenBookmarkConnect,
}: VpnInboundsPanelProps) {
  const { t } = useI18n();
  const { sessionActive, refreshSessionActive } = useControlApiSession();

  const [projectId, setProjectId] = useState("default");
  const [rows, setRows] = useState<ProxySessionRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [shareOpen, setShareOpen] = useState(false);
  const [addTimeOpen, setAddTimeOpen] = useState(false);
  const [addTimeRow, setAddTimeRow] = useState<ProxySessionRow | null>(null);
  const [addTimeHours, setAddTimeHours] = useState("4");
  const [revokeOpen, setRevokeOpen] = useState(false);
  const [revokeRow, setRevokeRow] = useState<ProxySessionRow | null>(null);
  const [shareData, setShareData] = useState<CreateProxySessionResponse | null>(null);
  const [shareIngressEnabled, setShareIngressEnabled] = useState(false);
  const [ingressExport, setIngressExport] = useState<IngressExport | null>(null);
  const [ingressExportLoading, setIngressExportLoading] = useState(false);
  const [keyModalOpen, setKeyModalOpen] = useState(false);
  const [keyModalData, setKeyModalData] = useState<KeyModalData | null>(null);
  const [busy, setBusy] = useState(false);
  const [noBootstrapWarning, setNoBootstrapWarning] = useState(false);

  const [boardLabel, setBoardLabel] = useState("");
  const [recipientPubkey, setRecipientPubkey] = useState("");
  const [preset, setPreset] = useState<ConnectionPreset>("stealth-rf");
  const [policy, setPolicy] = useState<PolicyFormState>({ ...PRESET_POLICY["stealth-rf"] });
  const [ingress, setIngress] = useState<IngressFormState>({
    enabled: false,
    protocol: "1",
    listen_port: "",
    listen_udp_port: "",
    config_json: "",
    tls_json: "",
  });
  const [realityForm, setRealityForm] = useState<RealityIngressFormState>(() =>
    defaultRealityIngressForm(),
  );
  const [activeTimeLimitEnabled, setActiveTimeLimitEnabled] = useState(false);
  const [activeHours, setActiveHours] = useState("8");
  const [activeTimeInputMode, setActiveTimeInputMode] = useState<ActiveTimeInputMode>("hours");
  const [activeEndDatetime, setActiveEndDatetime] = useState(() => datetimeLocalFromHours(4));
  const [wireConfigForm, setWireConfigForm] = useState<WireConfigFormState>(() =>
    randomWireConfigForm("stealth-rf"),
  );
  const [clientRulesForm, setClientRulesForm] = useState<ClientRulesFormState>(() =>
    clientRulesFormFromConnectionPreset("stealth-rf"),
  );

  const fillRandomCreateValues = useCallback(
    (p: ConnectionPreset = preset, ingressState = ingress) => {
      setBoardLabel(randomBoardLabel());
      setWireConfigForm(randomWireConfigForm(p));
      if (p === "stealth-rf") {
        setActiveTimeLimitEnabled(true);
        setActiveHours("4");
        setActiveTimeInputMode("datetime");
        setActiveEndDatetime(datetimeLocalFromHours(4));
        setPolicy({ ...stealthPresetPolicyForm() });
      }
      if (ingressState.enabled) {
        setIngress((prev) => ({
          ...prev,
          listen_port: String(randomIngressPort()),
          config_json: randomIngressConfigJson(prev.protocol),
          tls_json: prev.tls_json.trim() ? randomIngressTlsJson() : prev.tls_json,
        }));
      }
    },
    [preset, ingress],
  );

  const openCreateDialog = () => {
    resetCreateForm();
    fillRandomCreateValues("stealth-rf", {
      enabled: false,
      protocol: "1",
      listen_port: "",
      listen_udp_port: "",
      config_json: "",
      tls_json: "",
    });
    setCreateOpen(true);
  };

  const applyCreateTemplate = useCallback((prefill: CreateTemplatePrefill) => {
    setBoardLabel(prefill.board_label);
    setPreset(prefill.preset);
    setPolicy({ ...prefill.policy });
    setActiveTimeLimitEnabled(prefill.activeTimeLimitEnabled);
    setActiveHours(prefill.activeHours);
    setActiveTimeInputMode(prefill.activeTimeInputMode ?? "hours");
    setActiveEndDatetime(
      prefill.activeEndDatetime?.trim() ||
        (prefill.activeTimeLimitEnabled
          ? datetimeLocalFromHours(Number(prefill.activeHours) || 4)
          : ""),
    );
    setRecipientPubkey(prefill.recipient_client_pubkey_b64);
    setIngress({ ...prefill.ingress });
    setWireConfigForm(randomWireConfigForm(prefill.preset));
    setClientRulesForm(
      prefill.clientRules ?? clientRulesFormFromConnectionPreset(prefill.preset),
    );
  }, []);

  const applyPreset = (p: ConnectionPreset) => {
    setPreset(p);
    setPolicy({ ...PRESET_POLICY[p] });
    setWireConfigForm(randomWireConfigForm(p));
    setClientRulesForm(clientRulesFormFromConnectionPreset(p));
    if (p === "stealth-rf" || p === "reality-happ") {
      setActiveTimeLimitEnabled(true);
      setActiveHours("4");
      setActiveTimeInputMode("datetime");
      setActiveEndDatetime(datetimeLocalFromHours(4));
    } else {
      setActiveTimeLimitEnabled(false);
      setActiveHours("8");
      setActiveTimeInputMode("hours");
      setActiveEndDatetime("");
    }
    if (p === "reality-happ") {
      setRealityForm(defaultRealityIngressForm());
      setIngress({
        enabled: true,
        protocol: "1",
        listen_port: String(randomIngressPort()),
        listen_udp_port: "",
        config_json: randomRealityIngressConfigJson(),
        tls_json: "",
      });
    }
  };

  const resetCreateForm = () => {
    setBoardLabel("");
    setRecipientPubkey("");
    applyPreset("stealth-rf");
    setIngress({
      enabled: false,
      protocol: "1",
      listen_port: "",
      listen_udp_port: "",
      config_json: "",
      tls_json: "",
    });
  };

  const loadSubscriptionCache = async (sessionId: string): Promise<SubscriptionCache | null> => {
    try {
      const raw = await invoke<string | null>("proxy_session_subscription_load", {
        sessionId,
      });
      if (!raw) return null;
      return JSON.parse(raw) as SubscriptionCache;
    } catch {
      return null;
    }
  };

  const fetchGrpcPublicUrl = async (): Promise<string | null> => {
    try {
      const raw = await invoke<string>("control_api_fetch_bootstrap_hints_json");
      const h = JSON.parse(raw) as { grpc_public_url?: string | null };
      return h.grpc_public_url?.trim() || null;
    } catch {
      return null;
    }
  };

  const copyText = async (text: string, label: string) => {
    try {
      await copyToClipboard(text);
      toast.success(`${t("vpn.copied")}: ${label}`);
    } catch {
      toast.error(t("vpn.copyFailed"));
    }
  };

  const xrayJsonFromExport = (exp: IngressExport): string =>
    JSON.stringify(exp.xray_config, null, 2);

  const formatIngressExportError = (e: unknown): string => {
    const msg = String(e);
    if (
      msg.includes("DEPLOY_SUBSCRIPTION_PUBLIC_HOST") ||
      msg.toLowerCase().includes("subscription public host")
    ) {
      return t("vpn.xrayHostNotConfigured");
    }
    if (msg.includes("ingress is not enabled")) {
      return t("vpn.noIngressHint");
    }
    return msg;
  };

  const fetchIngressExport = async (sessionId: string): Promise<IngressExport> => {
    const raw = await invoke<string>("control_api_fetch_proxy_session_ingress_export_json", {
      projectId,
      sessionId,
    });
    return JSON.parse(raw) as IngressExport;
  };

  const subscriptionUrlForRow = async (row: ProxySessionRow): Promise<string | null> => {
    const cached = await loadSubscriptionCache(row.session_id);
    if (cached?.subscription_url?.trim()) {
      return cached.subscription_url.trim();
    }
    try {
      const exp = await fetchIngressExport(row.session_id);
      return exp.subscription_url?.trim() || null;
    } catch {
      return null;
    }
  };

  const copyXrayJsonForSession = async (sessionId: string, cached?: IngressExport | null) => {
    setBusy(true);
    try {
      const exp = cached ?? (await fetchIngressExport(sessionId));
      await copyText(xrayJsonFromExport(exp), t("vpn.xrayConfig"));
    } catch (e) {
      toast.error(formatIngressExportError(e));
    } finally {
      setBusy(false);
    }
  };

  const downloadXrayJsonForSession = async (
    sessionId: string,
    defaultName: string,
    cached?: IngressExport | null,
  ) => {
    setBusy(true);
    try {
      const exp = cached ?? (await fetchIngressExport(sessionId));
      const json = xrayJsonFromExport(exp);
      const saved = await invoke<boolean>("save_json_file_dialog", {
        content: json,
        defaultName,
      });
      if (saved) toast.success(t("vpn.exportSaved"));
      else await copyText(json, t("vpn.xrayConfig"));
    } catch (e) {
      toast.error(formatIngressExportError(e));
    } finally {
      setBusy(false);
    }
  };

  const copyShareUriForSession = async (sessionId: string, cached?: IngressExport | null) => {
    setBusy(true);
    try {
      const exp = cached ?? (await fetchIngressExport(sessionId));
      if (!exp.share_uri?.trim()) {
        toast.error(t("vpn.noShareUriHint"));
        return;
      }
      await copyText(exp.share_uri, t("vpn.shareUri"));
    } catch (e) {
      toast.error(formatIngressExportError(e));
    } finally {
      setBusy(false);
    }
  };

  const openKeyModalForSession = async (sessionId: string) => {
    setBusy(true);
    try {
      const exp = await fetchIngressExport(sessionId);
      setKeyModalData({
        xrayJson: JSON.stringify(exp.xray_config, null, 2),
        shareUri: exp.share_uri?.trim() || undefined,
        subscriptionUrl: exp.subscription_url?.trim() || undefined,
      });
      setKeyModalOpen(true);
    } catch (e) {
      toast.error(formatIngressExportError(e));
    } finally {
      setBusy(false);
    }
  };

  const exportSessionJson = async (row: ProxySessionRow) => {
    setBusy(true);
    try {
      const [token, cached, grpcUrl] = await Promise.all([
        invoke<string | null>("proxy_session_token_load", { sessionId: row.session_id }),
        loadSubscriptionCache(row.session_id),
        fetchGrpcPublicUrl(),
      ]);
      const json = JSON.stringify(
        buildVpnSessionExport(row, token, cached, grpcUrl),
        null,
        2,
      );
      const saved = await invoke<boolean>("save_json_file_dialog", {
        content: json,
        defaultName: `vpn-${row.board_label || row.session_id.slice(0, 8)}.json`,
      });
      if (saved) toast.success(t("vpn.exportSaved"));
      else await copyText(json, t("vpn.exportJson"));
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };

  const onImportTemplate = async () => {
    setBusy(true);
    try {
      const raw = await invoke<string | null>("pick_and_read_json_file");
      if (!raw?.trim()) return;
      const prefill = parseVpnCreateTemplate(JSON.parse(raw) as unknown);
      applyCreateTemplate(prefill);
      setCreateOpen(true);
      toast.success(t("vpn.importTemplateOk"));
    } catch (e) {
      toast.error(t("vpn.importInvalid"));
      console.error(e);
    } finally {
      setBusy(false);
    }
  };

  const onImportBundle = async () => {
    setBusy(true);
    try {
      const raw = await invoke<string | null>("pick_and_read_json_file");
      if (!raw?.trim()) return;
      const bundleJson = parseVpnBundleImport(JSON.parse(raw) as unknown);
      await invoke("control_api_apply_auth_vpn_bundle", { bundleJson });
      toast.success(t("vpn.importBundleOk"));
    } catch (e) {
      toast.error(t("vpn.importInvalid"));
      console.error(e);
    } finally {
      setBusy(false);
    }
  };

  const loadRows = useCallback(async () => {
    if (!sessionActive) return;
    setLoading(true);
    try {
      const pid = await invoke<string>("get_active_project");
      setProjectId(pid);
      const raw = await invoke<string>("control_api_fetch_proxy_sessions_json", {
        projectId: pid,
        limit: 100,
        offset: 0,
        revoked: false,
      });
      const page = JSON.parse(raw) as ProxySessionsPage;
      setRows(page.items ?? []);
    } catch (e) {
      toast.error(String(e));
      setRows([]);
    } finally {
      setLoading(false);
    }
  }, [sessionActive]);

  useEffect(() => {
    void refreshSessionActive();
  }, [refreshSessionActive]);

  useEffect(() => {
    void loadRows();
  }, [loadRows]);

  useEffect(() => {
    if (!shareOpen || !shareIngressEnabled || !shareData?.session_id) {
      setIngressExport(null);
      return;
    }
    let cancelled = false;
    void (async () => {
      setIngressExportLoading(true);
      try {
        const exp = await fetchIngressExport(shareData.session_id);
        if (!cancelled) setIngressExport(exp);
      } catch (e) {
        if (!cancelled) toast.error(formatIngressExportError(e));
      } finally {
        if (!cancelled) setIngressExportLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [shareOpen, shareIngressEnabled, shareData?.session_id, projectId]);

  const bundleJson = shareData?.auth_vpn_bundle ? JSON.stringify(shareData.auth_vpn_bundle) : "";
  const qrText =
    shareData?.bootstrap_url?.trim() ||
    (shareData?.auth_vpn_bundle as Record<string, unknown> | undefined)?.url?.toString() ||
    bundleJson;

  const onPasteMyPubkey = async () => {
    try {
      const pk = await invoke<string>("show_identity_pubkey");
      setRecipientPubkey(pk);
    } catch (e) {
      toast.error(String(e));
    }
  };

  const buildIngressBody = (): Record<string, unknown> | undefined => {
    if (!ingress.enabled) return undefined;
    const listenPort = Number(ingress.listen_port);
    if (!Number.isFinite(listenPort) || listenPort <= 0 || listenPort > 65535) {
      throw new Error(t("vpn.ingressPortInvalid"));
    }
    const cfgText = ingress.config_json.trim();
    if (!cfgText) {
      throw new Error(t("vpn.ingressConfigRequired"));
    }
    let config: Record<string, unknown>;
    try {
      config = JSON.parse(cfgText) as Record<string, unknown>;
    } catch {
      throw new Error(t("vpn.ingressConfigJson"));
    }
    let tls: Record<string, unknown> | undefined;
    if (preset === "reality-happ") {
      tls = buildRealityTlsHint(realityForm);
    } else {
      const tlsText = ingress.tls_json.trim();
      if (tlsText) {
        try {
          tls = JSON.parse(tlsText) as Record<string, unknown>;
        } catch {
          throw new Error(t("vpn.ingressTlsJson"));
        }
      }
    }
    const udpRaw = ingress.listen_udp_port.trim();
    const udp = udpRaw === "" ? undefined : Number(udpRaw);
    return {
      protocol: Number(ingress.protocol),
      listen_port: listenPort,
      listen_udp_port: udp != null && udp > 0 ? udp : undefined,
      config,
      tls,
    };
  };

  const onCreate = async () => {
    const label = boardLabel.trim();
    if (!label) {
      toast.error(t("vpn.boardLabelRequired"));
      return;
    }
    if (activeTimeLimitEnabled) {
      const resolved = resolveActiveTimeParams(
        activeTimeInputMode,
        activeHours,
        activeEndDatetime,
      );
      if (!resolved.ok) {
        toast.error(t(activeTimeErrorKey(resolved.error)));
        return;
      }
    }
    if ((preset === "extrem" || preset === "reality-happ") && !wireConfigForm.uuid.trim()) {
      toast.error(t("vpn.wireUuidRequired"));
      return;
    }
    if (preset === "complex" && !wireConfigForm.password.trim()) {
      toast.error(t("vpn.wirePasswordRequired"));
      return;
    }
    const ingressWasEnabled = ingress.enabled;
    setBusy(true);
    try {
      const ingressBody = buildIngressBody();
      if (ingressBody && preset === "reality-happ") {
        ingressBody.config = buildWireConfigBody(preset, wireConfigForm);
      }
      const activeResolved = activeTimeLimitEnabled
        ? resolveActiveTimeParams(activeTimeInputMode, activeHours, activeEndDatetime)
        : null;
      const body: Record<string, unknown> = {
        board_label: label,
        policy: buildPolicyForCreate(
          policy,
          activeTimeLimitEnabled,
          activeHours,
          activeResolved?.ok ? activeResolved.seconds : undefined,
        ),
        recipient_client_pubkey_b64: recipientPubkey.trim() || undefined,
      };
      if (preset !== "stealth-rf" && preset !== "reality-happ") {
        body.wire_mode = PRESET_WIRE_MODE[preset];
        body.wire_config = buildWireConfigBody(preset, wireConfigForm);
      }
      if (ingressBody) {
        body.ingress = ingressBody;
      }
      const clientSettingsForCreate =
        buildClientSettings(clientRulesForm) ?? {
          udp_relay_enabled: true,
          udp_relay_mode: "full",
        };
      body.client_settings = {
        udp_relay_enabled: true,
        udp_relay_mode: "full",
        ...clientSettingsForCreate,
      };
      const raw = await invoke<string>("control_api_create_proxy_session_json", {
        projectId,
        bodyJson: JSON.stringify(body),
      });
      const resp = JSON.parse(raw) as CreateProxySessionResponse;
      const clientSettings = buildClientSettings(clientRulesForm);
      const enrichedBundle = enrichAuthVpnBundle(
        resp.auth_vpn_bundle as Record<string, unknown> | null,
        clientSettings,
      );
      const enrichedResp: CreateProxySessionResponse = {
        ...resp,
        auth_vpn_bundle: enrichedBundle,
        auth_vpn_cmd: enrichedBundle ? buildAuthVpnCmd(enrichedBundle) : resp.auth_vpn_cmd,
      };
      const bundleUrl = (enrichedBundle as Record<string, unknown> | undefined)?.url;
      const hasBootstrap = Boolean(
        resp.bootstrap_url?.trim() || (typeof bundleUrl === "string" && bundleUrl.trim()),
      );
      setNoBootstrapWarning(!hasBootstrap);
      if (!hasBootstrap) {
        toast.warning(t("vpn.noBootstrapWarning"));
      }
      await invoke("proxy_session_token_save", {
        sessionId: resp.session_id,
        token: resp.session_token,
      });
      await invoke("proxy_session_subscription_save", {
        sessionId: enrichedResp.session_id,
        subscriptionJson: JSON.stringify({
          auth_vpn_bundle: enrichedResp.auth_vpn_bundle ?? null,
          bootstrap_url: enrichedResp.bootstrap_url ?? null,
          catalog_url: enrichedResp.catalog_url ?? null,
          auth_vpn_cmd: enrichedResp.auth_vpn_cmd ?? null,
          subscription_token: enrichedResp.subscription_token ?? null,
          subscription_url: enrichedResp.subscription_url ?? null,
          pirate_bootstrap_url: enrichedResp.pirate_bootstrap_url ?? null,
        }),
      });
      setShareIngressEnabled(ingressWasEnabled);
      setShareData({ ...enrichedResp, board_label: label });
      setShareOpen(true);
      setCreateOpen(false);
      resetCreateForm();
      await loadRows();
      toast.success(t("vpn.sessionCreated"));
      notifyIngressReload(resp.ingress_reload, t);
    } catch (e) {
      toast.error(formatVpnCreateError(e, t("vpn.createDeployServerHint")));
    } finally {
      setBusy(false);
    }
  };

  const openRevoke = (row: ProxySessionRow) => {
    setRevokeRow(row);
    setRevokeOpen(true);
  };

  const onRevokeConfirm = async () => {
    if (!revokeRow) return;
    setBusy(true);
    try {
      const raw = await invoke<string>("control_api_revoke_proxy_session_json", {
        projectId,
        sessionId: revokeRow.session_id,
      });
      const resp = JSON.parse(raw) as { revoked: number; ingress_reload?: IngressReloadStatus | null };
      setRevokeOpen(false);
      setRevokeRow(null);
      await loadRows();
      toast.success(t("vpn.sessionRevoked"));
      notifyIngressReload(resp.ingress_reload, t);
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };

  const openAddTime = (row: ProxySessionRow) => {
    setAddTimeRow(row);
    setAddTimeHours("4");
    setAddTimeOpen(true);
  };

  const onAddTime = async () => {
    if (!addTimeRow) return;
    const hours = Number(addTimeHours.trim());
    if (!Number.isFinite(hours) || hours <= 0) {
      toast.error(t("vpn.activeHoursRequired"));
      return;
    }
    const policy = buildPolicyForAddTime(addTimeRow, hours);
    if (!policy) {
      toast.error(t("vpn.addTimeInvalid"));
      return;
    }
    setBusy(true);
    try {
      await invoke("control_api_patch_proxy_session_json", {
        projectId,
        sessionId: addTimeRow.session_id,
        bodyJson: JSON.stringify({ policy }),
      });
      setAddTimeOpen(false);
      setAddTimeRow(null);
      await loadRows();
      toast.success(t("vpn.addTimeSuccess"));
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };

  if (!sessionActive) {
    return (
      <VpnOnboarding
        grpcConnected={grpcConnected}
        sessionActive={sessionActive}
        onGoConnections={onGoConnections}
        onOpenBookmarkConnect={onOpenBookmarkConnect}
      />
    );
  }

  const authVpnCmd =
    shareData?.auth_vpn_cmd ?? (bundleJson ? `pirate-vpn auth '${bundleJson}'` : "");

  const presetButtons: { id: ConnectionPreset; label: string; hint: string }[] = [
    { id: "reality-happ", label: t("vpn.presetRealityHapp"), hint: t("vpn.presetRealityHappHint") },
    { id: "stealth-rf", label: t("vpn.presetStealthRf"), hint: t("vpn.presetStealthRfHint") },
    { id: "simple", label: t("vpn.presetSimple"), hint: t("vpn.presetSimpleHint") },
    { id: "complex", label: t("vpn.presetComplex"), hint: t("vpn.presetComplexHint") },
    { id: "extrem", label: t("vpn.presetExtrem"), hint: t("vpn.presetExtremHint") },
  ];

  return (
    <section className="rounded-lg border border-border-subtle bg-panel p-5 shadow-card">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="flex items-center gap-2 text-base font-semibold text-slate-100">
            <Shield className="h-5 w-5 text-red-500/90" />
            {t("sidebar.vpn")}
          </h2>
          <p className="mt-1 text-xs text-slate-500">{t("vpn.intro")}</p>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => void loadRows()}
            disabled={loading || busy}
            className={`${btnBase} border border-border-subtle bg-panel-raised text-slate-200 hover:bg-red-950/30`}
          >
            {loading ? <Loader2 className="h-4 w-4 animate-spin" /> : <RefreshCw className="h-4 w-4" />}
            {t("vpn.refresh")}
          </button>
          <button
            type="button"
            onClick={() => void onImportTemplate()}
            disabled={busy}
            className={`${btnBase} border border-border-subtle bg-panel-raised text-xs text-slate-200 hover:bg-red-950/30`}
          >
            <Upload className="h-4 w-4" />
            {t("vpn.importTemplate")}
          </button>
          <button
            type="button"
            onClick={() => void onImportBundle()}
            disabled={busy}
            className={`${btnBase} border border-border-subtle bg-panel-raised text-xs text-slate-200 hover:bg-red-950/30`}
          >
            <Upload className="h-4 w-4" />
            {t("vpn.importBundle")}
          </button>
          <button
            type="button"
            onClick={openCreateDialog}
            disabled={busy}
            className={`${btnBase} border border-red-800/60 bg-red-950/50 text-orange-100 hover:bg-red-950/70`}
          >
            <Plus className="h-4 w-4" />
            {t("vpn.create")}
          </button>
        </div>
      </div>

      <div className="mt-4 overflow-x-auto">
        <table className="w-full min-w-[880px] text-left text-sm">
          <thead>
            <tr className="border-b border-border-subtle text-xs uppercase tracking-wide text-slate-500">
              <th className="px-2 py-2">{t("vpn.colId")}</th>
              <th className="px-2 py-2">{t("vpn.colSession")}</th>
              <th className="px-2 py-2">{t("vpn.colActiveTime")}</th>
              <th className="px-2 py-2">{t("vpn.colTraffic")}</th>
              <th className="px-2 py-2">{t("vpn.colPubkey")}</th>
              <th className="px-2 py-2" />
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 ? (
              <tr>
                <td colSpan={6} className="px-2 py-6 text-center text-slate-500">
                  {t("vpn.noSessions")}
                </td>
              </tr>
            ) : (
              rows.map((row) => {
                const budget = formatActiveBudget(row);
                return (
                  <tr key={row.session_id} className="border-b border-border-subtle/60 text-slate-300">
                    <td className="px-2 py-2 font-medium text-orange-100/90">{row.board_label || "—"}</td>
                    <td className="px-2 py-2">
                      <code className="text-xs text-slate-400">{row.session_id.slice(0, 12)}…</code>
                    </td>
                    <td className="px-2 py-2 text-xs">
                      {budget ? (
                        <span
                          className={
                            budget.exhausted
                              ? "text-rose-400"
                              : budget.warning
                                ? "text-amber-300"
                                : "text-slate-400"
                          }
                        >
                          {budget.text}
                          {budget.exhausted ? ` (${t("vpn.activeTimeExhausted")})` : ""}
                          {budget.showPersistedHint ? (
                            <span className="block text-[10px] text-slate-500">
                              {t("vpn.activeTimePersistedHint")}
                            </span>
                          ) : null}
                        </span>
                      ) : (
                        <span className="text-slate-500">{formatActiveTimeMs(row.active_ms ?? 0)}</span>
                      )}
                    </td>
                    <td className="px-2 py-2 text-xs text-slate-500">
                      {row.bytes_in ?? 0} / {row.bytes_out ?? 0}
                    </td>
                    <td className="max-w-[160px] truncate px-2 py-2 text-xs text-slate-500">
                      {row.client_pubkey_b64
                        ? `${row.client_pubkey_b64.slice(0, 16)}…`
                        : t("vpn.awaitingClaim")}
                    </td>
                    <td className="px-2 py-2 text-right">
                      <div className="flex justify-end gap-1">
                        {row.policy?.limit_duration_by_active_time ? (
                          <button
                            type="button"
                            disabled={busy || row.revoked}
                            onClick={() => openAddTime(row)}
                            title={t("vpn.addTime")}
                            className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
                          >
                            <Clock className="h-3.5 w-3.5" />
                          </button>
                        ) : null}
                        {row.ingress_protocol != null ? (
                          <>
                            <button
                              type="button"
                              disabled={busy || row.revoked}
                              onClick={() => void copyXrayJsonForSession(row.session_id)}
                              title={t("vpn.copyXrayJson")}
                              className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
                            >
                              <Copy className="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              disabled={busy || row.revoked}
                              onClick={() =>
                                void downloadXrayJsonForSession(
                                  row.session_id,
                                  `xray-${row.board_label || row.session_id.slice(0, 8)}.json`,
                                )
                              }
                              title={t("vpn.downloadXrayJson")}
                              className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
                            >
                              <Download className="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              disabled={busy || row.revoked}
                              onClick={() => void copyShareUriForSession(row.session_id)}
                              title={t("vpn.copyShareUri")}
                              className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
                            >
                              <Key className="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              disabled={busy || row.revoked}
                              onClick={async () => {
                                const url = await subscriptionUrlForRow(row);
                                if (url) await copyText(url, t("vpn.subscriptionUrl"));
                                else toast.error(t("vpn.ingressExportUnavailable"));
                              }}
                              title={t("vpn.copySubscriptionUrl")}
                              className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
                            >
                              <QrCode className="h-3.5 w-3.5" />
                            </button>
                          </>
                        ) : (
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => void exportSessionJson(row)}
                            title={t("vpn.exportJson")}
                            className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
                          >
                            <Download className="h-3.5 w-3.5" />
                          </button>
                        )}
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => openRevoke(row)}
                          className={`${btnBase} border border-red-900/40 bg-red-950/30 px-2 py-1 text-xs text-red-200 hover:bg-red-950/50`}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                          {t("vpn.revoke")}
                        </button>
                      </div>
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>

      <ModalDialog open={createOpen} onClose={() => setCreateOpen(false)} closeOnBackdrop={!busy}>
        <div className="max-h-[90vh] w-full max-w-lg overflow-y-auto rounded-xl border border-border-subtle bg-panel p-5 shadow-card">
          <h3 className="flex items-center gap-2 text-lg font-semibold text-slate-100">
            <UserPlus className="h-5 w-5 text-red-400" />
            {t("vpn.newSession")}
          </h3>

          <div className="mt-4 flex flex-wrap items-start justify-between gap-2">
            <span className="text-xs font-medium text-slate-400">{t("vpn.presetTitle")}</span>
            <button
              type="button"
              disabled={busy}
              onClick={() => fillRandomCreateValues()}
              className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
            >
              <Shuffle className="h-3.5 w-3.5" />
              {t("vpn.generateAll")}
            </button>
          </div>
          <div className="mt-2 flex flex-wrap gap-2">
              {presetButtons.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  title={p.hint}
                  onClick={() => applyPreset(p.id)}
                  className={`${btnBase} border px-3 py-1.5 text-xs ${
                    preset === p.id
                      ? "border-red-700/70 bg-red-950/60 text-orange-100"
                      : "border-border-subtle bg-panel-raised text-slate-300 hover:bg-red-950/25"
                  }`}
                >
                  {p.label}
                </button>
              ))}
            </div>
            <p className="mt-1 text-xs text-slate-500">
              {presetButtons.find((p) => p.id === preset)?.hint}
            </p>

          <label className="mt-4 block text-xs font-medium text-slate-400">
            {t("vpn.boardLabel")}
            <div className="mt-1 flex gap-2">
              <input
                value={boardLabel}
                onChange={(e) => setBoardLabel(e.target.value)}
                className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-black/40 px-3 py-2 text-sm text-slate-100"
                placeholder="vpn-a8f3k2m1"
              />
              <button
                type="button"
                title={t("vpn.regenerateId")}
                onClick={() => setBoardLabel(randomBoardLabel())}
                className={btnSmall}
              >
                <Shuffle className="h-3.5 w-3.5" />
              </button>
            </div>
          </label>

          {preset !== "stealth-rf" ? (
            <div className="mt-4 rounded-lg border border-border-subtle/60 bg-black/15 px-3 py-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-xs font-medium text-slate-400">{t("vpn.wireSecretsTitle")}</span>
                <button
                  type="button"
                  onClick={() => setWireConfigForm(randomWireConfigForm(preset))}
                  className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
                >
                  <Shuffle className="h-3.5 w-3.5" />
                  {t("vpn.generateRandom")}
                </button>
              </div>
              <div className="mt-3 grid gap-2 sm:grid-cols-2">
                {wireFieldsVisible(preset).uuid ? (
                  <label className="text-xs text-slate-500 sm:col-span-2">
                    {t("vpn.wireUuid")}
                    <div className="mt-1 flex gap-2">
                      <input
                        value={wireConfigForm.uuid}
                        onChange={(e) =>
                          setWireConfigForm((prev) => ({ ...prev, uuid: e.target.value }))
                        }
                        className="min-w-0 flex-1 rounded border border-border-subtle bg-black/40 px-2 py-1 font-mono text-xs text-slate-200"
                      />
                      <button
                        type="button"
                        onClick={() =>
                          setWireConfigForm((prev) => ({ ...prev, uuid: randomUuid() }))
                        }
                        className={btnSmall}
                      >
                        <Shuffle className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </label>
                ) : null}
                {wireFieldsVisible(preset).password ? (
                  <label className="text-xs text-slate-500 sm:col-span-2">
                    {t("vpn.wirePassword")}
                    <div className="mt-1 flex gap-2">
                      <input
                        value={wireConfigForm.password}
                        onChange={(e) =>
                          setWireConfigForm((prev) => ({ ...prev, password: e.target.value }))
                        }
                        className="min-w-0 flex-1 rounded border border-border-subtle bg-black/40 px-2 py-1 font-mono text-xs text-slate-200"
                      />
                      <button
                        type="button"
                        onClick={() =>
                          setWireConfigForm((prev) => ({ ...prev, password: randomPassword() }))
                        }
                        className={btnSmall}
                      >
                        <Shuffle className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </label>
                ) : null}
                {wireFieldsVisible(preset).method ? (
                  <label className="text-xs text-slate-500">
                    {t("vpn.wireMethod")}
                    <input
                      value={wireConfigForm.method}
                      onChange={(e) =>
                        setWireConfigForm((prev) => ({ ...prev, method: e.target.value }))
                      }
                      className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                    />
                  </label>
                ) : null}
                {wireFieldsVisible(preset).username ? (
                  <label className="text-xs text-slate-500">
                    {t("vpn.wireUsername")}
                    <div className="mt-1 flex gap-2">
                      <input
                        value={wireConfigForm.username}
                        onChange={(e) =>
                          setWireConfigForm((prev) => ({ ...prev, username: e.target.value }))
                        }
                        className="min-w-0 flex-1 rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                      />
                      <button
                        type="button"
                        onClick={() =>
                          setWireConfigForm((prev) => ({ ...prev, username: randomToken(8) }))
                        }
                        className={btnSmall}
                      >
                        <Shuffle className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </label>
                ) : null}
                {wireFieldsVisible(preset).flow ? (
                  <label className="text-xs text-slate-500 sm:col-span-2">
                    {t("vpn.wireFlow")}
                    <input
                      value={wireConfigForm.flow}
                      onChange={(e) =>
                        setWireConfigForm((prev) => ({ ...prev, flow: e.target.value }))
                      }
                      className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                    />
                  </label>
                ) : null}
              </div>
            </div>
          ) : null}

          <div className="mt-4 rounded-lg border border-border-subtle/60 bg-black/15 px-3 py-3">
            <span className="text-xs font-medium text-slate-400">{t("vpn.policyTitle")}</span>
            <div className="mt-2 flex flex-wrap gap-2">
              <button
                type="button"
                onClick={() => setActiveTimeLimitEnabled(false)}
                className={`${btnBase} border px-3 py-1 text-xs ${
                  !activeTimeLimitEnabled
                    ? "border-red-700/70 bg-red-950/60 text-orange-100"
                    : "border-border-subtle bg-panel-raised text-slate-300"
                }`}
              >
                {t("vpn.accessUnlimited")}
              </button>
              <button
                type="button"
                onClick={() => {
                  setActiveTimeLimitEnabled(true);
                  if (!activeEndDatetime.trim()) {
                    setActiveEndDatetime(datetimeLocalFromHours(Number(activeHours) || 4));
                  }
                }}
                className={`${btnBase} border px-3 py-1 text-xs ${
                  activeTimeLimitEnabled
                    ? "border-red-700/70 bg-red-950/60 text-orange-100"
                    : "border-border-subtle bg-panel-raised text-slate-300"
                }`}
              >
                {t("vpn.accessActiveHours")}
              </button>
            </div>
            {activeTimeLimitEnabled ? (
              <div className="mt-3">
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      setActiveTimeInputMode("hours");
                    }}
                    className={`${btnBase} border px-2 py-1 text-xs ${
                      activeTimeInputMode === "hours"
                        ? "border-red-700/70 bg-red-950/60 text-orange-100"
                        : "border-border-subtle bg-panel-raised text-slate-300"
                    }`}
                  >
                    {t("vpn.activeTimeModeHours")}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setActiveTimeInputMode("datetime");
                      if (!activeEndDatetime.trim()) {
                        setActiveEndDatetime(datetimeLocalFromHours(Number(activeHours) || 4));
                      }
                    }}
                    className={`${btnBase} border px-2 py-1 text-xs ${
                      activeTimeInputMode === "datetime"
                        ? "border-red-700/70 bg-red-950/60 text-orange-100"
                        : "border-border-subtle bg-panel-raised text-slate-300"
                    }`}
                  >
                    {t("vpn.activeTimeModeDatetime")}
                  </button>
                </div>
                {activeTimeInputMode === "hours" ? (
                  <>
                    <label className="mt-3 block text-xs text-slate-500">
                      {t("vpn.activeHours")}
                      <input
                        type="number"
                        min={0.25}
                        step={0.25}
                        value={activeHours}
                        onChange={(e) => {
                          const v = e.target.value;
                          setActiveHours(v);
                          const n = Number(v);
                          if (Number.isFinite(n) && n > 0) {
                            setActiveEndDatetime(datetimeLocalFromHours(n));
                          }
                        }}
                        className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                      />
                    </label>
                    <div className="mt-2 flex flex-wrap gap-1">
                      {ACTIVE_HOUR_PRESETS.map((h) => (
                        <button
                          key={h}
                          type="button"
                          onClick={() => {
                            setActiveHours(String(h));
                            setActiveEndDatetime(datetimeLocalFromHours(h));
                          }}
                          className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
                        >
                          {
                            (
                              {
                                1: t("vpn.presetHour1"),
                                4: t("vpn.presetHour4"),
                                8: t("vpn.presetHour8"),
                                24: t("vpn.presetHour24"),
                                72: t("vpn.presetHour72"),
                              } as const
                            )[h]
                          }
                        </button>
                      ))}
                    </div>
                  </>
                ) : (
                  <label className="mt-3 block text-xs text-slate-500">
                    {t("vpn.activeEndDatetime")}
                    <input
                      type="datetime-local"
                      min={datetimeLocalMinValue()}
                      value={activeEndDatetime}
                      onChange={(e) => {
                        const v = e.target.value;
                        setActiveEndDatetime(v);
                        const h = activeHoursFromDatetime(v);
                        if (h != null) {
                          setActiveHours(String(Math.round(h * 100) / 100));
                        }
                      }}
                      className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                    />
                  </label>
                )}
                {(() => {
                  const preview = resolveActiveTimeParams(
                    activeTimeInputMode,
                    activeHours,
                    activeEndDatetime,
                  );
                  if (!preview.ok) {
                    return null;
                  }
                  return (
                    <p className="mt-2 text-xs text-amber-200/90">
                      {t("vpn.activeTimeCalculated")}: {formatActiveTimePreview(preview.hours, preview.seconds)}
                    </p>
                  );
                })()}
                <p className="mt-2 text-xs text-slate-500">
                  {activeTimeInputMode === "datetime"
                    ? t("vpn.fieldHelp.activeTimeDatetime")
                    : t("vpn.fieldHelp.activeTime")}
                </p>
              </div>
            ) : null}
            <details className="mt-3">
              <summary className="cursor-pointer text-xs text-slate-500">{t("vpn.trafficTotal")}</summary>
              <div className="mt-2 grid gap-2 sm:grid-cols-2">
                <label className="text-xs text-slate-500">
                  {t("vpn.maxDurationSec")}
                  <input
                    value={policy.max_session_duration_sec}
                    onChange={(e) =>
                      setPolicy((prev: PolicyFormState) => ({ ...prev, max_session_duration_sec: e.target.value }))
                    }
                    disabled={activeTimeLimitEnabled}
                    className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200 disabled:opacity-50"
                    placeholder="-1"
                  />
                </label>
                <label className="text-xs text-slate-500">
                  {t("vpn.trafficTotal")}
                  <input
                    value={policy.traffic_total_bytes}
                    onChange={(e) =>
                      setPolicy((prev: PolicyFormState) => ({ ...prev, traffic_total_bytes: e.target.value }))
                    }
                    className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                    placeholder="-1"
                  />
                </label>
                <label className="text-xs text-slate-500">
                  {t("vpn.trafficIn")}
                  <input
                    value={policy.traffic_bytes_in_limit}
                    onChange={(e) =>
                      setPolicy((prev: PolicyFormState) => ({ ...prev, traffic_bytes_in_limit: e.target.value }))
                    }
                    className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                    placeholder="-1"
                  />
                </label>
                <label className="text-xs text-slate-500">
                  {t("vpn.trafficOut")}
                  <input
                    value={policy.traffic_bytes_out_limit}
                    onChange={(e) =>
                      setPolicy((prev: PolicyFormState) => ({ ...prev, traffic_bytes_out_limit: e.target.value }))
                    }
                    className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                    placeholder="-1"
                  />
                </label>
              </div>
            </details>
          </div>

          <div className="mt-4 rounded-lg border border-border-subtle/60 bg-black/15 px-3 py-3">
            <span className="text-xs font-medium text-slate-400">{t("vpn.clientRulesTitle")}</span>
            <p className="mt-1 text-xs text-slate-500">{t("vpn.clientRulesHint")}</p>
            <label className="mt-3 flex items-center gap-2 text-xs text-slate-400">
              <input
                type="checkbox"
                checked={clientRulesForm.enabled}
                onChange={(e) =>
                  setClientRulesForm((prev) => ({ ...prev, enabled: e.target.checked }))
                }
              />
              {t("vpn.clientRulesEnable")}
            </label>
            {clientRulesForm.enabled ? (
              <div className="mt-3 space-y-2">
                <label className="block text-xs text-slate-500">
                  {t("vpn.clientRulesPreset")}
                  <select
                    value={clientRulesForm.preset}
                    onChange={(e) =>
                      setClientRulesForm((prev) => ({
                        ...prev,
                        preset: e.target.value as TrafficRulesPreset,
                      }))
                    }
                    className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                  >
                    <option value="combined">{t("vpn.clientRulesPresetCombined")}</option>
                    <option value="ru-full-only">{t("vpn.clientRulesPresetRuFullOnly")}</option>
                    <option value="anti-adw-only">{t("vpn.clientRulesPresetAntiAdw")}</option>
                    <option value="none">{t("vpn.clientRulesPresetNone")}</option>
                  </select>
                </label>
                <label className="block text-xs text-slate-500">
                  {t("vpn.clientRulesOurExtra")}
                  <textarea
                    rows={4}
                    value={clientRulesForm.ourExtraText}
                    onChange={(e) =>
                      setClientRulesForm((prev) => ({ ...prev, ourExtraText: e.target.value }))
                    }
                    className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 font-mono text-xs text-slate-200"
                    placeholder="accounts.google.com&#10;*.googleapis.com"
                  />
                </label>
                <label className="block text-xs text-slate-500">
                  {t("vpn.clientRulesPassExtra")}
                  <textarea
                    rows={3}
                    value={clientRulesForm.passExtraText}
                    onChange={(e) =>
                      setClientRulesForm((prev) => ({ ...prev, passExtraText: e.target.value }))
                    }
                    className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 font-mono text-xs text-slate-200"
                    placeholder="cursor.sh&#10;*.cursor.sh"
                  />
                </label>
              </div>
            ) : null}
          </div>

          <details className="mt-3 rounded-lg border border-border-subtle/60 bg-black/15 px-3 py-2">
            <summary className="cursor-pointer text-xs font-medium text-slate-400">
              {t("vpn.ingressTitle")}
            </summary>
            <label className="mt-3 flex items-center gap-2 text-xs text-slate-400">
              <input
                type="checkbox"
                checked={ingress.enabled}
                onChange={(e) => {
                  const enabled = e.target.checked;
                  setIngress((prev) => {
                    if (!enabled) {
                      return { ...prev, enabled: false };
                    }
                    return {
                      ...prev,
                      enabled: true,
                      listen_port: prev.listen_port.trim() || String(randomIngressPort()),
                      config_json: prev.config_json.trim() || randomIngressConfigJson(prev.protocol),
                    };
                  });
                }}
              />
              {t("vpn.ingressEnable")}
            </label>
            {ingress.enabled ? (
              <div className="mt-3 space-y-2">
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={() =>
                      setIngress((prev) => ({
                        ...prev,
                        listen_port: String(randomIngressPort()),
                        config_json: randomIngressConfigJson(prev.protocol),
                      }))
                    }
                    className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
                  >
                    <Shuffle className="h-3.5 w-3.5" />
                    {t("vpn.generateIngressValues")}
                  </button>
                </div>
                <label className="block text-xs text-slate-500">
                  {t("vpn.ingressProtocol")}
                  <select
                    value={ingress.protocol}
                    onChange={(e) => setIngress((prev) => ({ ...prev, protocol: e.target.value }))}
                    className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                  >
                    <option value="1">VLESS</option>
                    <option value="2">VMess</option>
                    <option value="3">Trojan</option>
                    <option value="4">Shadowsocks</option>
                    <option value="5">SOCKS</option>
                    <option value="6">Hysteria2</option>
                  </select>
                </label>
                <label className="block text-xs text-slate-500">
                  {t("vpn.ingressPort")}
                  <div className="mt-1 flex gap-2">
                    <input
                      type="number"
                      min={1}
                      max={65535}
                      value={ingress.listen_port}
                      onChange={(e) => setIngress((prev) => ({ ...prev, listen_port: e.target.value }))}
                      className="min-w-0 flex-1 rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                    />
                    <button
                      type="button"
                      onClick={() =>
                        setIngress((prev) => ({
                          ...prev,
                          listen_port: String(randomIngressPort()),
                        }))
                      }
                      className={btnSmall}
                    >
                      <Shuffle className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </label>
                <label className="block text-xs text-slate-500">
                  {t("vpn.ingressUdp")}
                  <input
                    type="number"
                    min={0}
                    max={65535}
                    value={ingress.listen_udp_port}
                    onChange={(e) =>
                      setIngress((prev) => ({ ...prev, listen_udp_port: e.target.value }))
                    }
                    className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                  />
                </label>
                <label className="block text-xs text-slate-500">
                  {t("vpn.ingressConfig")}
                  <div className="mt-1 flex flex-col gap-2 sm:flex-row">
                    <textarea
                      rows={3}
                      value={ingress.config_json}
                      onChange={(e) => setIngress((prev) => ({ ...prev, config_json: e.target.value }))}
                      className="min-w-0 flex-1 rounded border border-border-subtle bg-black/40 px-2 py-1 font-mono text-xs text-slate-200"
                    />
                    <button
                      type="button"
                      onClick={() =>
                        setIngress((prev) => ({
                          ...prev,
                          config_json:
                            preset === "reality-happ"
                              ? randomRealityIngressConfigJson()
                              : randomIngressConfigJson(prev.protocol),
                        }))
                      }
                      className={`${btnSmall} self-start`}
                    >
                      <Shuffle className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </label>
                {preset === "reality-happ" ? (
                  <div className="space-y-2 rounded-lg border border-border-subtle/60 bg-black/20 p-3">
                    <p className="text-xs text-slate-400">{t("vpn.realityIngressHint")}</p>
                    <label className="block text-xs text-slate-500">
                      {t("vpn.realityDest")}
                      <input
                        type="text"
                        value={realityForm.dest}
                        onChange={(e) =>
                          setRealityForm((prev) => ({ ...prev, dest: e.target.value }))
                        }
                        className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                      />
                    </label>
                    <label className="block text-xs text-slate-500">
                      {t("vpn.realityFingerprint")}
                      <select
                        value={realityForm.fingerprint}
                        onChange={(e) =>
                          setRealityForm((prev) => ({ ...prev, fingerprint: e.target.value }))
                        }
                        className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                      >
                        <option value="random">random</option>
                        <option value="chrome">chrome</option>
                        <option value="firefox">firefox</option>
                        <option value="safari">safari</option>
                      </select>
                    </label>
                    <label className="block text-xs text-slate-500">
                      {t("vpn.realitySpiderX")}
                      <input
                        type="text"
                        value={realityForm.spider_x}
                        onChange={(e) =>
                          setRealityForm((prev) => ({ ...prev, spider_x: e.target.value }))
                        }
                        className="mt-1 w-full rounded border border-border-subtle bg-black/40 px-2 py-1 text-sm text-slate-200"
                      />
                    </label>
                  </div>
                ) : (
                <label className="block text-xs text-slate-500">
                  {t("vpn.ingressTls")}
                  <div className="mt-1 flex flex-col gap-2 sm:flex-row">
                    <textarea
                      rows={2}
                      value={ingress.tls_json}
                      onChange={(e) => setIngress((prev) => ({ ...prev, tls_json: e.target.value }))}
                      className="min-w-0 flex-1 rounded border border-border-subtle bg-black/40 px-2 py-1 font-mono text-xs text-slate-200"
                    />
                    <button
                      type="button"
                      onClick={() =>
                        setIngress((prev) => ({ ...prev, tls_json: randomIngressTlsJson() }))
                      }
                      className={`${btnSmall} self-start`}
                    >
                      <Shuffle className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </label>
                )}
              </div>
            ) : null}
          </details>

          <p className="mt-3 text-xs text-slate-500">{t("vpn.unclaimedHint")}</p>
          <details className="mt-2">
            <summary className="cursor-pointer text-xs text-slate-400">{t("vpn.advancedPubkey")}</summary>
            <label className="mt-2 block text-xs font-medium text-slate-400">
              {t("vpn.clientPubkey")}
              <textarea
                value={recipientPubkey}
                onChange={(e) => setRecipientPubkey(e.target.value)}
                rows={2}
                className="mt-1 w-full rounded-lg border border-border-subtle bg-black/40 px-3 py-2 font-mono text-xs text-slate-100"
              />
            </label>
            <button
              type="button"
              onClick={() => void onPasteMyPubkey()}
              className={`${btnBase} mt-2 border border-border-subtle bg-panel-raised text-xs text-slate-300`}
            >
              {t("vpn.pasteMyPubkey")}
            </button>
          </details>
          <div className="mt-5 flex flex-wrap justify-end gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={async () => {
                try {
                  const json = JSON.stringify(
                    buildVpnCreateConfigExport({
                      board_label: boardLabel,
                      preset,
                      policy,
                      activeTimeLimitEnabled,
                      activeHours,
                      activeTimeInputMode,
                      activeEndDatetime,
                      recipient_client_pubkey_b64: recipientPubkey,
                      ingress,
                      clientRules: clientRulesForm,
                    }),
                    null,
                    2,
                  );
                  const saved = await invoke<boolean>("save_json_file_dialog", {
                    content: json,
                    defaultName: `vpn-template-${boardLabel.trim() || "new"}.json`,
                  });
                  if (saved) toast.success(t("vpn.exportSaved"));
                  else await copyText(json, t("vpn.exportTemplate"));
                } catch (e) {
                  toast.error(String(e));
                }
              }}
              className={`${btnBase} border border-border-subtle bg-panel-raised text-xs text-slate-300`}
            >
              <Download className="h-3.5 w-3.5" />
              {t("vpn.exportTemplate")}
            </button>
            <button
              type="button"
              onClick={() => setCreateOpen(false)}
              disabled={busy}
              className={`${btnBase} border border-border-subtle bg-panel-raised text-slate-300`}
            >
              {t("vpn.cancel")}
            </button>
            <button
              type="button"
              onClick={() => void onCreate()}
              disabled={busy}
              className={`${btnBase} border border-red-800/60 bg-red-950/50 text-orange-100`}
            >
              {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Check className="h-4 w-4" />}
              {t("vpn.create")}
            </button>
          </div>
        </div>
      </ModalDialog>

      <ModalDialog open={shareOpen} onClose={() => setShareOpen(false)}>
        <div className="w-full max-w-2xl rounded-xl border border-border-subtle bg-panel p-5 shadow-card">
          <h3 className="text-lg font-semibold text-slate-100">{t("vpn.shareTitle")}</h3>
          <p className="mt-2 text-xs text-amber-400/90">{t("vpn.shareHint")}</p>
          {shareData?.auth_vpn_bundle &&
          !("auth" in (shareData.auth_vpn_bundle as Record<string, unknown>)) ? (
            <p className="mt-2 text-xs text-rose-300/90">{t("vpn.bundleNoAuth")}</p>
          ) : null}
          {noBootstrapWarning ? (
            <p className="mt-2 text-xs text-rose-300/90">{t("vpn.noBootstrapWarning")}</p>
          ) : null}

          {qrText ? (
            <div className="mt-4 flex flex-col items-center gap-2 sm:flex-row sm:items-start">
              <React.Suspense
                fallback={
                  <div className="flex h-[280px] w-[280px] items-center justify-center rounded border border-border-subtle bg-black/30">
                    <Loader2 className="h-6 w-6 animate-spin text-slate-400" />
                  </div>
                }
              >
                <VpnBundleQr text={qrText} />
              </React.Suspense>
              <div className="min-w-0 flex-1 space-y-3">
                {shareData?.bootstrap_url ? (
                  <div>
                    <span className="text-xs text-slate-500">bootstrap_url</span>
                    <div className="mt-1 flex gap-2">
                      <code className="flex-1 truncate rounded border border-border-subtle bg-black/40 px-2 py-1 text-xs text-orange-200">
                        {shareData.bootstrap_url}
                      </code>
                      <button
                        type="button"
                        onClick={() => void copyText(shareData.bootstrap_url!, "bootstrap_url")}
                        className={`${btnBase} shrink-0 border border-border-subtle p-2`}
                      >
                        <Copy className="h-4 w-4" />
                      </button>
                    </div>
                  </div>
                ) : null}
                {shareData?.catalog_url ? (
                  <div>
                    <span className="text-xs text-slate-500">catalog_url</span>
                    <div className="mt-1 flex gap-2">
                      <code className="flex-1 truncate rounded border border-border-subtle bg-black/40 px-2 py-1 text-xs text-orange-200">
                        {shareData.catalog_url}
                      </code>
                      <button
                        type="button"
                        onClick={() => void copyText(shareData.catalog_url!, "catalog_url")}
                        className={`${btnBase} shrink-0 border border-border-subtle p-2`}
                      >
                        <Copy className="h-4 w-4" />
                      </button>
                    </div>
                  </div>
                ) : null}
              </div>
            </div>
          ) : null}

          {bundleJson ? (
            <div className="mt-3">
              <span className="text-xs text-slate-500">auth_vpn_bundle</span>
              <pre className="mt-1 max-h-40 overflow-auto rounded border border-border-subtle bg-black/40 p-2 text-xs text-slate-300">
                {bundleJson}
              </pre>
              <div className="mt-2 flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    if (!shareData) return;
                    const grpcUrl = await fetchGrpcPublicUrl();
                    const json = JSON.stringify(
                      buildVpnSessionExport(
                        {
                          session_id: shareData.session_id,
                          board_label: shareData.board_label || shareData.public_id || "",
                          client_pubkey_b64: "",
                          created_at_unix_ms: Date.now(),
                          expires_at_unix_ms: 0,
                          revoked: false,
                        },
                        shareData.session_token,
                        {
                          auth_vpn_bundle: shareData.auth_vpn_bundle ?? undefined,
                          bootstrap_url: shareData.bootstrap_url ?? undefined,
                          catalog_url: shareData.catalog_url ?? undefined,
                          auth_vpn_cmd: shareData.auth_vpn_cmd ?? undefined,
                        },
                        grpcUrl,
                      ),
                      null,
                      2,
                    );
                    const saved = await invoke<boolean>("save_json_file_dialog", {
                      content: json,
                      defaultName: `vpn-session-${shareData.session_id.slice(0, 8)}.json`,
                    });
                    if (saved) toast.success(t("vpn.exportSaved"));
                    else await copyText(json, t("vpn.exportJson"));
                  }}
                  className={`${btnBase} border border-border-subtle bg-panel-raised text-xs`}
                >
                  <Download className="h-3.5 w-3.5" />
                  {t("vpn.exportJson")}
                </button>
                <button
                  type="button"
                  onClick={() => void copyText(bundleJson, "bundle")}
                  className={`${btnBase} border border-border-subtle bg-panel-raised text-xs`}
                >
                  <Copy className="h-3.5 w-3.5" />
                  {t("vpn.copyJson")}
                </button>
                {qrText ? (
                  <button
                    type="button"
                    onClick={() => void copyText(qrText, "QR")}
                    className={`${btnBase} border border-border-subtle bg-panel-raised text-xs`}
                  >
                    <QrCode className="h-3.5 w-3.5" />
                    {t("vpn.copyQrPayload")}
                  </button>
                ) : null}
              </div>
            </div>
          ) : null}
          {authVpnCmd ? (
            <div className="mt-3">
              <span className="text-xs text-slate-500">pirate-vpn auth</span>
              <pre className="mt-1 overflow-x-auto rounded border border-border-subtle bg-black/40 p-2 text-xs text-slate-300">
                {authVpnCmd}
              </pre>
              <button
                type="button"
                onClick={() => void copyText(authVpnCmd, "command")}
                className={`${btnBase} mt-2 border border-border-subtle bg-panel-raised text-xs`}
              >
                <Copy className="h-3.5 w-3.5" />
                {t("vpn.copyCommand")}
              </button>
            </div>
          ) : null}

          {shareIngressEnabled ? (
            <div className="mt-4 rounded-lg border border-border-subtle/80 bg-black/20 p-3">
              <h4 className="text-sm font-medium text-slate-200">{t("vpn.xrayExportTitle")}</h4>
              <p className="mt-1 text-xs text-slate-500">{t("vpn.xrayExportHint")}</p>
              {ingressExportLoading ? (
                <div className="mt-3 flex items-center gap-2 text-xs text-slate-400">
                  <Loader2 className="h-4 w-4 animate-spin" />
                  …
                </div>
              ) : null}
              {(shareData?.subscription_url || ingressExport?.subscription_url) ? (
                <div className="mt-3">
                  <span className="text-xs text-slate-500">{t("vpn.subscriptionUrl")}</span>
                  <div className="mt-1 flex gap-2">
                    <code className="flex-1 truncate rounded border border-border-subtle bg-black/40 px-2 py-1 text-xs text-orange-200">
                      {shareData?.subscription_url || ingressExport?.subscription_url}
                    </code>
                    <button
                      type="button"
                      onClick={() =>
                        void copyText(
                          (shareData?.subscription_url || ingressExport?.subscription_url)!,
                          t("vpn.subscriptionUrl"),
                        )
                      }
                      className={`${btnBase} shrink-0 border border-border-subtle p-2`}
                    >
                      <Copy className="h-4 w-4" />
                    </button>
                  </div>
                </div>
              ) : null}
              {ingressExport?.share_uri ? (
                <div className="mt-3">
                  <span className="text-xs text-slate-500">{t("vpn.shareUri")}</span>
                  <pre className="mt-1 max-h-24 overflow-auto rounded border border-border-subtle bg-black/40 p-2 text-xs text-slate-300">
                    {ingressExport.share_uri}
                  </pre>
                </div>
              ) : ingressExport && !ingressExportLoading ? (
                <p className="mt-2 text-xs text-slate-500">{t("vpn.noShareUriHint")}</p>
              ) : null}
              <div className="mt-3 flex flex-wrap gap-2">
                <button
                  type="button"
                  disabled={busy || ingressExportLoading || !shareData?.session_id}
                  onClick={() =>
                    shareData &&
                    void copyXrayJsonForSession(shareData.session_id, ingressExport)
                  }
                  className={`${btnBase} border border-border-subtle bg-panel-raised text-xs`}
                >
                  <Copy className="h-3.5 w-3.5" />
                  {t("vpn.copyXrayJson")}
                </button>
                <button
                  type="button"
                  disabled={busy || ingressExportLoading || !shareData?.session_id}
                  onClick={() =>
                    shareData &&
                    void downloadXrayJsonForSession(
                      shareData.session_id,
                      `xray-${shareData.board_label || shareData.session_id.slice(0, 8)}.json`,
                      ingressExport,
                    )
                  }
                  className={`${btnBase} border border-border-subtle bg-panel-raised text-xs`}
                >
                  <Download className="h-3.5 w-3.5" />
                  {t("vpn.downloadXrayJson")}
                </button>
                <button
                  type="button"
                  disabled={
                    busy ||
                    ingressExportLoading ||
                    !ingressExport?.share_uri ||
                    !shareData?.session_id
                  }
                  onClick={() =>
                    shareData &&
                    void copyShareUriForSession(shareData.session_id, ingressExport)
                  }
                  className={`${btnBase} border border-border-subtle bg-panel-raised text-xs`}
                >
                  <Key className="h-3.5 w-3.5" />
                  {t("vpn.copyShareUri")}
                </button>
                <button
                  type="button"
                  disabled={busy || ingressExportLoading || !shareData?.session_id}
                  onClick={() => shareData && void openKeyModalForSession(shareData.session_id)}
                  className={`${btnBase} border border-border-subtle bg-panel-raised text-xs`}
                >
                  <Key className="h-3.5 w-3.5" />
                  {t("vpn.showKey")}
                </button>
              </div>
            </div>
          ) : null}

          <div className="mt-4 flex justify-end">
            <button
              type="button"
              onClick={() => setShareOpen(false)}
              className={`${btnBase} border border-red-800/60 bg-red-950/50 text-orange-100`}
            >
              {t("vpn.done")}
            </button>
          </div>
        </div>
      </ModalDialog>

      <ModalDialog open={keyModalOpen} onClose={() => setKeyModalOpen(false)}>
        <div className="w-full max-w-2xl rounded-xl border border-border-subtle bg-panel p-5 shadow-card">
          <h3 className="flex items-center gap-2 text-lg font-semibold text-slate-100">
            <Key className="h-5 w-5 text-red-400" />
            {t("vpn.showKey")}
          </h3>
          {keyModalData?.subscriptionUrl ? (
            <div className="mt-4">
              <span className="text-xs text-slate-500">{t("vpn.subscriptionUrl")}</span>
              <pre className="mt-1 max-h-20 overflow-auto rounded border border-border-subtle bg-black/40 p-2 text-xs text-slate-300">
                {keyModalData.subscriptionUrl}
              </pre>
              <button
                type="button"
                onClick={() => void copyText(keyModalData.subscriptionUrl!, t("vpn.subscriptionUrl"))}
                className={`${btnBase} mt-2 border border-border-subtle bg-panel-raised text-xs`}
              >
                <Copy className="h-3.5 w-3.5" />
                {t("vpn.copySubscriptionUrl")}
              </button>
            </div>
          ) : null}
          {keyModalData?.shareUri ? (
            <div className="mt-4">
              <span className="text-xs text-slate-500">{t("vpn.shareUri")}</span>
              <pre className="mt-1 max-h-32 overflow-auto rounded border border-border-subtle bg-black/40 p-2 text-xs text-slate-300">
                {keyModalData.shareUri}
              </pre>
              <button
                type="button"
                onClick={() => void copyText(keyModalData.shareUri!, t("vpn.shareUri"))}
                className={`${btnBase} mt-2 border border-border-subtle bg-panel-raised text-xs`}
              >
                <Copy className="h-3.5 w-3.5" />
                {t("vpn.copyShareUri")}
              </button>
            </div>
          ) : null}
          {keyModalData?.xrayJson ? (
            <div className="mt-4">
              <span className="text-xs text-slate-500">{t("vpn.xrayConfig")}</span>
              <pre className="mt-1 max-h-64 overflow-auto rounded border border-border-subtle bg-black/40 p-2 text-xs text-slate-300">
                {keyModalData.xrayJson}
              </pre>
              <button
                type="button"
                onClick={() => void copyText(keyModalData.xrayJson, t("vpn.xrayConfig"))}
                className={`${btnBase} mt-2 border border-border-subtle bg-panel-raised text-xs`}
              >
                <Copy className="h-3.5 w-3.5" />
                {t("vpn.copyXrayJson")}
              </button>
            </div>
          ) : null}
          <div className="mt-4 flex justify-end">
            <button
              type="button"
              onClick={() => setKeyModalOpen(false)}
              className={`${btnBase} border border-red-800/60 bg-red-950/50 text-orange-100`}
            >
              {t("vpn.done")}
            </button>
          </div>
        </div>
      </ModalDialog>

      <ModalDialog
        open={revokeOpen}
        onClose={() => {
          if (!busy) {
            setRevokeOpen(false);
            setRevokeRow(null);
          }
        }}
        closeOnBackdrop={!busy}
        role="alertdialog"
      >
        <div className="w-full max-w-md rounded-xl border border-border-subtle bg-panel p-5 shadow-card">
          <h3 className="flex items-center gap-2 text-lg font-semibold text-slate-100">
            <Trash2 className="h-5 w-5 text-red-400" />
            {t("vpn.revoke")}
          </h3>
          <p className="mt-2 text-sm text-slate-400">{t("vpn.revokeConfirm")}</p>
          {revokeRow ? (
            <p className="mt-2 text-xs text-slate-500">
              {revokeRow.board_label || revokeRow.session_id.slice(0, 12)}
            </p>
          ) : null}
          <div className="mt-4 flex justify-end gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setRevokeOpen(false);
                setRevokeRow(null);
              }}
              className={`${btnBase} border border-border-subtle bg-panel-raised text-slate-300`}
            >
              {t("vpn.cancel")}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void onRevokeConfirm()}
              className={`${btnBase} border border-red-800/60 bg-red-950/50 text-red-200`}
            >
              {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Trash2 className="h-4 w-4" />}
              {t("vpn.revoke")}
            </button>
          </div>
        </div>
      </ModalDialog>

      <ModalDialog open={addTimeOpen} onClose={() => setAddTimeOpen(false)} closeOnBackdrop={!busy}>
        <div className="w-full max-w-md rounded-xl border border-border-subtle bg-panel p-5 shadow-card">
          <h3 className="flex items-center gap-2 text-lg font-semibold text-slate-100">
            <Clock className="h-5 w-5 text-red-400" />
            {t("vpn.addTimeTitle")}
          </h3>
          {addTimeRow ? (
            <p className="mt-2 text-sm text-slate-400">
              {addTimeRow.board_label || addTimeRow.session_id.slice(0, 12)}
              {formatActiveBudget(addTimeRow)
                ? ` — ${formatActiveBudget(addTimeRow)?.text}`
                : null}
            </p>
          ) : null}
          <p className="mt-2 text-xs text-slate-500">{t("vpn.fieldHelp.addTime")}</p>
          <label className="mt-4 block text-xs font-medium text-slate-400">
            {t("vpn.activeHours")}
            <input
              type="number"
              min={0.25}
              step={0.25}
              value={addTimeHours}
              onChange={(e) => setAddTimeHours(e.target.value)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-black/40 px-3 py-2 text-sm text-slate-100"
            />
          </label>
          <div className="mt-2 flex flex-wrap gap-1">
            {ACTIVE_HOUR_PRESETS.map((h) => (
              <button
                key={h}
                type="button"
                onClick={() => setAddTimeHours(String(h))}
                className={`${btnBase} border border-border-subtle bg-panel-raised px-2 py-1 text-xs text-slate-300`}
              >
                {
                  (
                    {
                      1: t("vpn.presetHour1"),
                      4: t("vpn.presetHour4"),
                      8: t("vpn.presetHour8"),
                      24: t("vpn.presetHour24"),
                      72: t("vpn.presetHour72"),
                    } as const
                  )[h]
                }
              </button>
            ))}
          </div>
          <div className="mt-4 flex justify-end gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => setAddTimeOpen(false)}
              className={`${btnBase} border border-border-subtle bg-panel-raised text-slate-300`}
            >
              {t("vpn.cancel")}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void onAddTime()}
              className={`${btnBase} border border-red-800/60 bg-red-950/50 text-orange-100`}
            >
              {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Clock className="h-4 w-4" />}
              {t("vpn.addTime")}
            </button>
          </div>
        </div>
      </ModalDialog>
    </section>
  );
}
