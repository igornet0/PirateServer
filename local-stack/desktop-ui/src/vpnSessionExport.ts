export type ConnectionPreset = "simple" | "complex" | "extrem" | "stealth-rf" | "reality-happ";

export type ProxyPolicyOut = {
  max_session_duration_sec: number;
  traffic_total_bytes: number;
  traffic_bytes_in_limit: number;
  traffic_bytes_out_limit: number;
  limit_duration_by_active_time: boolean;
  never_expires?: boolean;
};

export type ProxySessionRow = {
  session_id: string;
  board_label: string;
  client_pubkey_b64: string;
  created_at_unix_ms: number;
  expires_at_unix_ms: number;
  revoked: boolean;
  wire_mode?: number | null;
  wire_config?: Record<string, unknown> | null;
  policy?: ProxyPolicyOut;
  bytes_in?: number;
  bytes_out?: number;
  active_ms?: number;
  proxy_tunnels_online?: number | null;
  proxy_tunnels_total?: number | null;
  ingress_protocol?: number | null;
  ingress_listen_port?: number | null;
  ingress_listen_udp_port?: number | null;
  ingress_config?: Record<string, unknown> | null;
  ingress_tls?: Record<string, unknown> | null;
};

export type SubscriptionCache = {
  auth_vpn_bundle?: Record<string, unknown>;
  bootstrap_url?: string;
  catalog_url?: string;
  auth_vpn_cmd?: string;
  subscription_token?: string;
  subscription_url?: string;
  pirate_bootstrap_url?: string;
};

export type IngressExport = {
  xray_config: unknown;
  share_uri?: string | null;
  subscription_url?: string | null;
};

export type PolicyFormState = {
  max_session_duration_sec: string;
  traffic_total_bytes: string;
  traffic_bytes_in_limit: string;
  traffic_bytes_out_limit: string;
  limit_duration_by_active_time: boolean;
};

export type IngressFormState = {
  enabled: boolean;
  protocol: string;
  listen_port: string;
  listen_udp_port: string;
  config_json: string;
  tls_json: string;
};

/** Happ / x-ui style VLESS+REALITY+Vision (server generates keys). */
export type RealityIngressFormState = {
  dest: string;
  fingerprint: string;
  spider_x: string;
};

export const DEFAULT_REALITY_DEST = "www.oracle.com";

export function defaultRealityIngressForm(): RealityIngressFormState {
  return {
    dest: DEFAULT_REALITY_DEST,
    fingerprint: "random",
    spider_x: "/",
  };
}

export function buildRealityTlsHint(form: RealityIngressFormState): Record<string, unknown> {
  return {
    mode: "reality",
    dest: form.dest.trim() || DEFAULT_REALITY_DEST,
    fingerprint: form.fingerprint.trim() || "random",
    spider_x: form.spider_x.trim() || "/",
  };
}

export function randomRealityIngressConfigJson(): string {
  return JSON.stringify(
    { uuid: randomUuid(), flow: "xtls-rprx-vision" },
    null,
    2,
  );
}

export type ActiveTimeInputMode = "hours" | "datetime";

export type TrafficRulesPreset =
  | "combined"
  | "ru-full-only"
  | "anti-adw-only"
  | "none";

export type ClientRulesFormState = {
  enabled: boolean;
  preset: TrafficRulesPreset;
  ourExtraText: string;
  passExtraText: string;
};

export type CreateTemplatePrefill = {
  board_label: string;
  board_label_random?: boolean;
  preset: ConnectionPreset;
  policy: PolicyFormState;
  activeTimeLimitEnabled: boolean;
  activeHours: string;
  activeTimeInputMode?: ActiveTimeInputMode;
  activeEndDatetime?: string;
  recipient_client_pubkey_b64: string;
  ingress: IngressFormState;
  clientRules?: ClientRulesFormState;
};

export type WireConfigFormState = {
  uuid: string;
  password: string;
  method: string;
  username: string;
  flow: string;
};

const RANDOM_TOKEN_CHARS = "abcdefghijklmnopqrstuvwxyz0123456789";
const RANDOM_PASSWORD_CHARS =
  "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/** Random client profile id for stealth session create (e.g. `vpn-a8f3k2m1`). */
export function randomBoardLabel(): string {
  let suffix = "";
  for (let i = 0; i < 8; i += 1) {
    suffix += RANDOM_TOKEN_CHARS.charAt(
      Math.floor(Math.random() * RANDOM_TOKEN_CHARS.length),
    );
  }
  return `vpn-${suffix}`;
}

export function randomToken(length: number): string {
  let out = "";
  for (let i = 0; i < length; i += 1) {
    out += RANDOM_TOKEN_CHARS.charAt(
      Math.floor(Math.random() * RANDOM_TOKEN_CHARS.length),
    );
  }
  return out;
}

export function randomPassword(length = 24): string {
  let out = "";
  for (let i = 0; i < length; i += 1) {
    out += RANDOM_PASSWORD_CHARS.charAt(
      Math.floor(Math.random() * RANDOM_PASSWORD_CHARS.length),
    );
  }
  return out;
}

export function randomUuid(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
    const r = Math.floor(Math.random() * 16);
    const v = c === "x" ? r : (r & 0x3) | 0x8;
    return v.toString(16);
  });
}

/** Ephemeral high port for sing-box ingress listen. */
export function randomIngressPort(): number {
  return 30_000 + Math.floor(Math.random() * 30_000);
}

export function emptyWireConfigForm(): WireConfigFormState {
  return { uuid: "", password: "", method: "aes-256-gcm", username: "", flow: "xtls-rprx-vision" };
}

export function randomWireConfigForm(preset: ConnectionPreset): WireConfigFormState {
  const base = emptyWireConfigForm();
  if (preset === "extrem" || preset === "reality-happ") {
    return { ...base, uuid: randomUuid(), flow: "xtls-rprx-vision" };
  }
  if (preset === "complex") {
    return { ...base, password: randomPassword(16), method: "aes-256-gcm" };
  }
  if (preset === "simple") {
    return { ...base, username: randomToken(8), password: randomPassword(16) };
  }
  return base;
}

export function buildWireConfigBody(
  preset: ConnectionPreset,
  form: WireConfigFormState,
): Record<string, unknown> {
  if (preset === "stealth-rf") {
    return {};
  }
  if (preset === "extrem" || preset === "reality-happ") {
    const o: Record<string, unknown> = { uuid: form.uuid.trim() };
    if (form.flow.trim()) {
      o.flow = form.flow.trim();
    }
    return o;
  }
  if (preset === "complex") {
    return {
      password: form.password.trim(),
      method: form.method.trim() || "aes-256-gcm",
    };
  }
  if (preset === "simple") {
    const o: Record<string, unknown> = {};
    if (form.username.trim()) {
      o.username = form.username.trim();
    }
    if (form.password.trim()) {
      o.password = form.password.trim();
    }
    return o;
  }
  return {};
}

/** One line per domain or pattern; `#` lines are ignored. */
export function parseLinesToHosts(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith("#"));
}

export function hostsToLines(hosts: string[]): string {
  return hosts.join("\n");
}

export function trafficRulesPresetForConnection(
  preset: ConnectionPreset,
): TrafficRulesPreset {
  if (preset === "stealth-rf" || preset === "extrem" || preset === "reality-happ") {
    return "combined";
  }
  if (preset === "complex") {
    return "anti-adw-only";
  }
  return "none";
}

export function defaultRulesEnabledForConnection(preset: ConnectionPreset): boolean {
  return preset !== "simple";
}

export function clientRulesFormFromConnectionPreset(
  preset: ConnectionPreset,
): ClientRulesFormState {
  return {
    enabled: defaultRulesEnabledForConnection(preset),
    preset: trafficRulesPresetForConnection(preset),
    ourExtraText: "",
    passExtraText: "",
  };
}

function rulesPathsForPreset(preset: TrafficRulesPreset): {
  block_json?: string;
  pass_json?: string;
  our_json?: string;
} {
  switch (preset) {
    case "combined":
      return {
        block_json: "@anti-adw",
        pass_json: "@ru-full",
        our_json: "@ru-block-domain",
      };
    case "ru-full-only":
      return { pass_json: "@ru-full" };
    case "anti-adw-only":
      return { block_json: "@anti-adw" };
    default:
      return {};
  }
}

/** Build `client_settings` for auth bundle; `null` when rules are disabled. */
export function buildClientSettings(
  form: ClientRulesFormState,
): Record<string, unknown> | null {
  if (!form.enabled || form.preset === "none") {
    return { udp_relay_enabled: true, udp_relay_mode: "full" };
  }
  const paths = rulesPathsForPreset(form.preset);
  const ourExtra = parseLinesToHosts(form.ourExtraText);
  const passExtra = parseLinesToHosts(form.passExtraText);
  const defaultRules: Record<string, unknown> = { ...paths };
  if (ourExtra.length > 0) {
    defaultRules.our_extra = ourExtra;
  }
  if (passExtra.length > 0) {
    defaultRules.pass_extra = passExtra;
  }
  return {
    traffic_rule_source: "bundles",
    fail_closed: false,
    udp_relay_enabled: true,
    udp_relay_mode: "full",
    default_rules: defaultRules,
  };
}

export function buildClientSettingsWithUdp(
  form: ClientRulesFormState,
  udpRelayEnabled = true,
): Record<string, unknown> | null {
  const base = buildClientSettings(form);
  if (!base) {
    if (!udpRelayEnabled) {
      return { udp_relay_enabled: false, udp_relay_mode: "full" };
    }
    return { udp_relay_enabled: true, udp_relay_mode: "full" };
  }
  return { ...base, udp_relay_enabled: udpRelayEnabled, udp_relay_mode: "full" };
}

export function enrichAuthVpnBundle(
  bundle: Record<string, unknown> | null | undefined,
  clientSettings: Record<string, unknown> | null,
): Record<string, unknown> | null {
  if (!bundle) {
    return null;
  }
  if (!clientSettings) {
    return { ...bundle };
  }
  return { ...bundle, client_settings: clientSettings };
}

export function buildAuthVpnCmd(bundle: Record<string, unknown>): string {
  return `pirate-vpn auth '${JSON.stringify(bundle)}'`;
}

export function clientRulesFromClientSettings(
  cs: Record<string, unknown> | undefined,
): ClientRulesFormState | null {
  if (!cs) {
    return null;
  }
  const dr = (cs.default_rules as Record<string, unknown> | undefined) ?? {};
  let preset: TrafficRulesPreset = "none";
  if (
    dr.block_json === "@anti-adw" &&
    dr.pass_json === "@ru-full" &&
    dr.our_json === "@ru-block-domain"
  ) {
    preset = "combined";
  } else if (
    dr.pass_json === "@ru-full" &&
    !dr.block_json &&
    !dr.our_json
  ) {
    preset = "ru-full-only";
  } else if (dr.block_json === "@anti-adw" && !dr.pass_json && !dr.our_json) {
    preset = "anti-adw-only";
  } else if (Object.keys(dr).length > 0) {
    preset = "combined";
  }
  const ourExtra = Array.isArray(dr.our_extra)
    ? (dr.our_extra as unknown[]).map(String)
    : [];
  const passExtra = Array.isArray(dr.pass_extra)
    ? (dr.pass_extra as unknown[]).map(String)
    : [];
  return {
    enabled: preset !== "none" || ourExtra.length > 0 || passExtra.length > 0,
    preset,
    ourExtraText: hostsToLines(ourExtra),
    passExtraText: hostsToLines(passExtra),
  };
}

/** Stealth shop template defaults: 4 h active-time budget, unlimited traffic. */
export function stealthPresetPolicyForm(): PolicyFormState {
  return {
    max_session_duration_sec: "14400",
    traffic_total_bytes: "-1",
    traffic_bytes_in_limit: "-1",
    traffic_bytes_out_limit: "-1",
    limit_duration_by_active_time: true,
  };
}

export function randomIngressConfigJson(protocol: string): string {
  const proto = Number(protocol);
  if (proto === 4) {
    return JSON.stringify(
      { password: randomPassword(16), method: "aes-256-gcm" },
      null,
      2,
    );
  }
  if (proto === 3) {
    return JSON.stringify({ password: randomPassword(16) }, null, 2);
  }
  if (proto === 5) {
    return JSON.stringify(
      { username: randomToken(8), password: randomPassword(12) },
      null,
      2,
    );
  }
  if (proto === 6) {
    return JSON.stringify({ password: randomPassword(16) }, null, 2);
  }
  return JSON.stringify({ uuid: randomUuid() }, null, 2);
}

export function randomIngressTlsJson(): string {
  return JSON.stringify(
    {
      enabled: true,
      server_name: `${randomToken(8)}.local`,
    },
    null,
    2,
  );
}

function resolveBoardLabelFromTemplate(
  rawLabel: unknown,
  boardLabelRandom: boolean,
): string {
  const label = String(rawLabel ?? "").trim();
  if (label) {
    return label;
  }
  if (boardLabelRandom) {
    return randomBoardLabel();
  }
  return "";
}

const PRESET_BY_WIRE_MODE: Record<number, ConnectionPreset> = {
  0: "stealth-rf",
  5: "simple",
  4: "complex",
  1: "extrem",
};

const WIRE_MODE_BY_PRESET: Record<ConnectionPreset, number> = {
  "stealth-rf": 0,
  "reality-happ": 0,
  simple: 5,
  complex: 4,
  extrem: 1,
};

export function hoursToDurationSec(hours: number): number {
  return Math.round(hours * 3600);
}

export function durationSecToHours(sec: number): number {
  return sec / 3600;
}

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

/** Value for `<input type="datetime-local">` in local timezone (minute precision). */
export function toDatetimeLocalValue(d: Date): string {
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}T${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

export function datetimeLocalMinValue(now = new Date()): string {
  return toDatetimeLocalValue(now);
}

export function datetimeLocalFromHours(hours: number, now = new Date()): string {
  return toDatetimeLocalValue(new Date(now.getTime() + hours * 3_600_000));
}

/** Seconds from now until `datetime-local` value; `null` if empty, invalid, or in the past. */
export function activeSecondsUntilDatetime(
  datetimeLocal: string,
  nowMs = Date.now(),
): number | null {
  const raw = datetimeLocal.trim();
  if (!raw) {
    return null;
  }
  const ms = new Date(raw).getTime();
  if (!Number.isFinite(ms)) {
    return null;
  }
  const sec = Math.ceil((ms - nowMs) / 1000);
  if (sec <= 0) {
    return null;
  }
  return sec;
}

export function activeHoursFromDatetime(datetimeLocal: string, nowMs = Date.now()): number | null {
  const sec = activeSecondsUntilDatetime(datetimeLocal, nowMs);
  if (sec == null) {
    return null;
  }
  return sec / 3600;
}

export type ActiveTimeResolveError = "empty" | "invalid" | "past" | "hours_invalid";

export type ActiveTimeResolveResult =
  | { ok: true; hours: number; seconds: number; datetimeLocal?: string }
  | { ok: false; error: ActiveTimeResolveError };

export function resolveActiveTimeParams(
  mode: ActiveTimeInputMode,
  hoursStr: string,
  datetimeLocal: string,
  nowMs = Date.now(),
): ActiveTimeResolveResult {
  if (mode === "datetime") {
    const raw = datetimeLocal.trim();
    if (!raw) {
      return { ok: false, error: "empty" };
    }
    const ms = new Date(raw).getTime();
    if (!Number.isFinite(ms)) {
      return { ok: false, error: "invalid" };
    }
    const sec = activeSecondsUntilDatetime(raw, nowMs);
    if (sec == null) {
      return { ok: false, error: "past" };
    }
    return { ok: true, hours: sec / 3600, seconds: sec, datetimeLocal: raw };
  }
  const hours = Number(hoursStr.trim());
  if (!Number.isFinite(hours) || hours <= 0) {
    return { ok: false, error: "hours_invalid" };
  }
  return { ok: true, hours, seconds: hoursToDurationSec(hours) };
}

export function formatActiveTimePreview(hours: number, seconds: number): string {
  const h = hours >= 10 ? hours.toFixed(1) : hours.toFixed(2);
  return `${h} h (${seconds} s)`;
}

export function formatActiveTimeMs(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m`;
  return `${totalSec}s`;
}

export function formatActiveBudget(row: ProxySessionRow): {
  text: string;
  warning: boolean;
  exhausted: boolean;
  /** DB exhausted while tunnels still online (persisted lags in-flight). */
  showPersistedHint?: boolean;
} | null {
  const policy = row.policy;
  if (!policy?.limit_duration_by_active_time) return null;
  const sec = policy.max_session_duration_sec;
  if (sec <= 0) return null;
  const budgetMs = sec * 1000;
  const usedMs = Math.max(0, row.active_ms ?? 0);
  const usedH = (usedMs / 3_600_000).toFixed(1);
  const budgetH = (budgetMs / 3_600_000).toFixed(1);
  const pct = budgetMs > 0 ? usedMs / budgetMs : 0;
  const exhausted = usedMs >= budgetMs;
  const online = row.proxy_tunnels_online ?? 0;
  return {
    text: `${usedH}h / ${budgetH}h`,
    warning: pct >= 0.8 && usedMs < budgetMs,
    exhausted,
    showPersistedHint: exhausted && online > 0,
  };
}

export function buildPolicyForCreate(
  policy: PolicyFormState,
  activeTimeLimitEnabled: boolean,
  activeHours: string,
  activeSecondsOverride?: number,
): {
  max_session_duration_sec: number;
  traffic_total_bytes: number;
  traffic_bytes_in_limit: number;
  traffic_bytes_out_limit: number;
  limit_duration_by_active_time: boolean;
} {
  const numOrNeg1 = (raw: string) => {
    const t = raw.trim();
    if (t === "") return -1;
    const n = Number(t);
    return Number.isFinite(n) ? n : -1;
  };
  if (activeTimeLimitEnabled) {
    const hours = Number(activeHours.trim());
    const sec =
      activeSecondsOverride ??
      (Number.isFinite(hours) && hours > 0 ? hoursToDurationSec(hours) : -1);
    return {
      max_session_duration_sec: sec,
      traffic_total_bytes: numOrNeg1(policy.traffic_total_bytes),
      traffic_bytes_in_limit: numOrNeg1(policy.traffic_bytes_in_limit),
      traffic_bytes_out_limit: numOrNeg1(policy.traffic_bytes_out_limit),
      limit_duration_by_active_time: true,
    };
  }
  return {
    max_session_duration_sec: numOrNeg1(policy.max_session_duration_sec),
    traffic_total_bytes: numOrNeg1(policy.traffic_total_bytes),
    traffic_bytes_in_limit: numOrNeg1(policy.traffic_bytes_in_limit),
    traffic_bytes_out_limit: numOrNeg1(policy.traffic_bytes_out_limit),
    limit_duration_by_active_time: false,
  };
}

/** Increase active-time budget by `addHours` (does not reset `active_ms`). */
export function buildPolicyForAddTime(
  row: ProxySessionRow,
  addHours: number,
): ProxyPolicyOut | null {
  const policy = row.policy;
  if (!policy?.limit_duration_by_active_time) return null;
  const currentSec = policy.max_session_duration_sec;
  if (!Number.isFinite(currentSec) || currentSec <= 0) return null;
  if (!Number.isFinite(addHours) || addHours <= 0) return null;
  return {
    max_session_duration_sec: currentSec + hoursToDurationSec(addHours),
    traffic_total_bytes: policy.traffic_total_bytes,
    traffic_bytes_in_limit: policy.traffic_bytes_in_limit,
    traffic_bytes_out_limit: policy.traffic_bytes_out_limit,
    limit_duration_by_active_time: true,
    never_expires: policy.never_expires,
  };
}

export function buildVpnSessionExport(
  row: ProxySessionRow,
  sessionToken: string | null | undefined,
  cached: SubscriptionCache | null | undefined,
  grpcUrl: string | null | undefined,
): Record<string, unknown> {
  const o: Record<string, unknown> = {
    type: "pirate-proxy-session",
    version: 1,
    session_id: row.session_id,
    session_token: sessionToken ?? null,
    board_label: row.board_label,
    wire_mode: row.wire_mode ?? null,
    wire_config: row.wire_config ?? null,
    expires_at_unix_ms: row.expires_at_unix_ms,
    policy: row.policy ?? null,
    active_ms: row.active_ms ?? 0,
  };
  if (grpcUrl) o.grpc_url = grpcUrl;
  if (cached?.bootstrap_url) o.bootstrap_url = cached.bootstrap_url;
  if (cached?.catalog_url) o.catalog_url = cached.catalog_url;
  if (cached?.auth_vpn_bundle) o.auth_vpn_bundle = cached.auth_vpn_bundle;
  if (cached?.auth_vpn_cmd) o.auth_vpn_cmd = cached.auth_vpn_cmd;
  return o;
}

export function buildVpnCreateConfigExport(input: {
  board_label: string;
  preset: ConnectionPreset;
  policy: PolicyFormState;
  activeTimeLimitEnabled: boolean;
  activeHours: string;
  activeTimeInputMode?: ActiveTimeInputMode;
  activeEndDatetime?: string;
  recipient_client_pubkey_b64: string;
  ingress: IngressFormState;
  clientRules?: ClientRulesFormState;
}): Record<string, unknown> {
  const resolved = input.activeTimeLimitEnabled
    ? resolveActiveTimeParams(
        input.activeTimeInputMode ?? "hours",
        input.activeHours,
        input.activeEndDatetime ?? "",
      )
    : null;
  const policy = buildPolicyForCreate(
    input.policy,
    input.activeTimeLimitEnabled,
    input.activeHours,
    resolved?.ok ? resolved.seconds : undefined,
  );
  let ingress: Record<string, unknown> | null = null;
  if (input.ingress.enabled) {
    ingress = {
      protocol: Number(input.ingress.protocol),
      listen_port: Number(input.ingress.listen_port),
      listen_udp_port: input.ingress.listen_udp_port.trim()
        ? Number(input.ingress.listen_udp_port)
        : undefined,
      config: JSON.parse(input.ingress.config_json || "{}") as Record<string, unknown>,
      tls: input.ingress.tls_json.trim()
        ? (JSON.parse(input.ingress.tls_json) as Record<string, unknown>)
        : undefined,
    };
  }
  const clientSettings = input.clientRules
    ? buildClientSettings(input.clientRules)
    : null;
  const o: Record<string, unknown> = {
    type: "pirate-vpn-create-config",
    version: 1,
    board_label: input.board_label,
    preset: input.preset,
    policy,
    active_time_limit_enabled: input.activeTimeLimitEnabled,
    active_hours: input.activeTimeLimitEnabled ? Number(input.activeHours) : null,
    active_time_input_mode: input.activeTimeLimitEnabled
      ? (input.activeTimeInputMode ?? "hours")
      : null,
    active_end_at:
      input.activeTimeLimitEnabled &&
      (input.activeTimeInputMode ?? "hours") === "datetime" &&
      input.activeEndDatetime?.trim()
        ? input.activeEndDatetime.trim()
        : null,
    ingress,
    recipient_client_pubkey_b64: input.recipient_client_pubkey_b64.trim() || "",
    wire_mode: WIRE_MODE_BY_PRESET[input.preset],
  };
  if (input.clientRules) {
    o.client_rules = input.clientRules;
  }
  if (clientSettings) {
    o.client_settings = clientSettings;
  }
  return o;
}

function policyToForm(p: Record<string, unknown> | ProxyPolicyOut): PolicyFormState {
  return {
    max_session_duration_sec: String(p.max_session_duration_sec ?? "-1"),
    traffic_total_bytes: String(p.traffic_total_bytes ?? "-1"),
    traffic_bytes_in_limit: String(p.traffic_bytes_in_limit ?? "-1"),
    traffic_bytes_out_limit: String(p.traffic_bytes_out_limit ?? "-1"),
    limit_duration_by_active_time: Boolean(p.limit_duration_by_active_time),
  };
}

function ingressFromApi(ingress: Record<string, unknown> | null | undefined): IngressFormState {
  if (!ingress) {
    return {
      enabled: false,
      protocol: "1",
      listen_port: "",
      listen_udp_port: "",
      config_json: "",
      tls_json: "",
    };
  }
  return {
    enabled: true,
    protocol: String(ingress.protocol ?? "1"),
    listen_port: String(ingress.listen_port ?? ""),
    listen_udp_port:
      ingress.listen_udp_port != null ? String(ingress.listen_udp_port) : "",
    config_json: ingress.config
      ? JSON.stringify(ingress.config, null, 2)
      : "",
    tls_json: ingress.tls ? JSON.stringify(ingress.tls, null, 2) : "",
  };
}

export function parseVpnCreateTemplate(raw: unknown): CreateTemplatePrefill {
  if (!raw || typeof raw !== "object") {
    throw new Error("invalid JSON");
  }
  const o = raw as Record<string, unknown>;
  if (o.type === "pirate-vpn-create-config") {
    const preset = (o.preset as ConnectionPreset) ?? "stealth-rf";
    const policyRaw = (o.policy as Record<string, unknown>) ?? {};
    const boardLabelRandom = o.board_label_random === true;
    const activeEnabled =
      o.active_time_limit_enabled === true ||
      policyRaw.limit_duration_by_active_time === true;
    let activeHours = "8";
    let activeTimeInputMode: ActiveTimeInputMode = "hours";
    let activeEndDatetime = "";
    if (typeof o.active_end_at === "string" && o.active_end_at.trim()) {
      activeTimeInputMode = "datetime";
      activeEndDatetime = o.active_end_at.trim();
      const h = activeHoursFromDatetime(activeEndDatetime);
      if (h != null) {
        activeHours = String(Math.round(h * 100) / 100);
      }
    } else if (o.active_time_input_mode === "datetime") {
      activeTimeInputMode = "datetime";
    } else if (typeof o.active_hours === "number" && o.active_hours > 0) {
      activeHours = String(o.active_hours);
      activeEndDatetime = datetimeLocalFromHours(o.active_hours);
    } else if (
      activeEnabled &&
      typeof policyRaw.max_session_duration_sec === "number" &&
      policyRaw.max_session_duration_sec > 0
    ) {
      activeHours = String(durationSecToHours(policyRaw.max_session_duration_sec));
      activeEndDatetime = datetimeLocalFromHours(Number(activeHours));
    }
    const clientRules =
      (o.client_rules as ClientRulesFormState | undefined) ??
      clientRulesFromClientSettings(
        o.client_settings as Record<string, unknown> | undefined,
      ) ??
      clientRulesFormFromConnectionPreset(preset);
    return {
      board_label: resolveBoardLabelFromTemplate(o.board_label, boardLabelRandom),
      board_label_random: boardLabelRandom,
      preset,
      policy: policyToForm(policyRaw),
      activeTimeLimitEnabled: activeEnabled,
      activeHours,
      activeTimeInputMode,
      activeEndDatetime,
      recipient_client_pubkey_b64: String(o.recipient_client_pubkey_b64 ?? ""),
      ingress: ingressFromApi(o.ingress as Record<string, unknown> | undefined),
      clientRules,
    };
  }
  if (o.type === "pirate-proxy-session" && !o.session_id) {
    const wm = typeof o.wire_mode === "number" ? o.wire_mode : 0;
    const preset = PRESET_BY_WIRE_MODE[wm] ?? "stealth-rf";
    const policyRaw = (o.policy as Record<string, unknown>) ?? {};
    const activeEnabled = policyRaw.limit_duration_by_active_time === true;
    let activeHours = "8";
    if (
      activeEnabled &&
      typeof policyRaw.max_session_duration_sec === "number" &&
      policyRaw.max_session_duration_sec > 0
    ) {
      activeHours = String(durationSecToHours(policyRaw.max_session_duration_sec));
    }
    return {
      board_label: String(o.board_label ?? ""),
      preset,
      policy: policyToForm(policyRaw),
      activeTimeLimitEnabled: activeEnabled,
      activeHours,
      recipient_client_pubkey_b64: "",
      ingress: {
        enabled: false,
        protocol: "1",
        listen_port: "",
        listen_udp_port: "",
        config_json: "",
        tls_json: "",
      },
    };
  }
  if (o.board_label && o.policy) {
    const policyRaw = o.policy as Record<string, unknown>;
    const activeEnabled = policyRaw.limit_duration_by_active_time === true;
    let activeHours = "8";
    if (
      activeEnabled &&
      typeof policyRaw.max_session_duration_sec === "number" &&
      policyRaw.max_session_duration_sec > 0
    ) {
      activeHours = String(durationSecToHours(policyRaw.max_session_duration_sec));
    }
    return {
      board_label: String(o.board_label),
      preset: "stealth-rf",
      policy: policyToForm(policyRaw),
      activeTimeLimitEnabled: activeEnabled,
      activeHours,
      recipient_client_pubkey_b64: String(o.recipient_client_pubkey_b64 ?? ""),
      ingress: ingressFromApi(o.ingress as Record<string, unknown> | undefined),
    };
  }
  throw new Error("unsupported template format");
}

/** True when control-api could not reach deploy-server (VPN session create/update). */
export function isDeployServerGatewayError(msg: string): boolean {
  const lower = msg.toLowerCase();
  return (
    lower.includes("bad_gateway") ||
    lower.includes("deploy-server") ||
    lower.includes("transport error") ||
    lower.includes("grpc_endpoint")
  );
}

export function formatVpnCreateError(raw: unknown, hint: string): string {
  const msg = String(raw ?? "").trim();
  if (!msg) {
    return hint;
  }
  if (isDeployServerGatewayError(msg)) {
    return `${msg}\n${hint}`;
  }
  return msg;
}

export function parseVpnBundleImport(raw: unknown): string {
  if (!raw || typeof raw !== "object") {
    throw new Error("invalid JSON");
  }
  const o = raw as Record<string, unknown>;
  if (o.auth_vpn_bundle && typeof o.auth_vpn_bundle === "object") {
    return JSON.stringify(o.auth_vpn_bundle);
  }
  if (o.type === "pirate-proxy-session" && o.auth_vpn_bundle) {
    return JSON.stringify(o.auth_vpn_bundle);
  }
  if (o.id && o.url && o.key) {
    return JSON.stringify(o);
  }
  throw new Error("no auth_vpn_bundle in JSON");
}
