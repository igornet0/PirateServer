import { describe, expect, it } from "vitest";
import {
  buildAuthVpnCmd,
  buildClientSettings,
  buildPolicyForAddTime,
  buildPolicyForCreate,
  buildRealityTlsHint,
  buildWireConfigBody,
  clientRulesFormFromConnectionPreset,
  clientRulesFromClientSettings,
  enrichAuthVpnBundle,
  parseLinesToHosts,
  randomWireConfigForm,
  resolveActiveTimeParams,
  stealthPresetPolicyForm,
  toDatetimeLocalValue,
  buildVpnCreateConfigExport,
  buildVpnSessionExport,
  durationSecToHours,
  formatActiveBudget,
  formatVpnCreateError,
  hoursToDurationSec,
  isDeployServerGatewayError,
  parseVpnBundleImport,
  parseVpnCreateTemplate,
} from "./vpnSessionExport";

describe("hoursToDurationSec", () => {
  it("converts hours to seconds", () => {
    expect(hoursToDurationSec(8)).toBe(28800);
    expect(hoursToDurationSec(1)).toBe(3600);
  });
});

describe("buildPolicyForCreate", () => {
  const base = {
    max_session_duration_sec: "-1",
    traffic_total_bytes: "-1",
    traffic_bytes_in_limit: "-1",
    traffic_bytes_out_limit: "-1",
    limit_duration_by_active_time: false,
  };

  it("sets active time policy from hours", () => {
    const p = buildPolicyForCreate(base, true, "8");
    expect(p.max_session_duration_sec).toBe(28800);
    expect(p.limit_duration_by_active_time).toBe(true);
  });

  it("keeps unlimited when active limit disabled", () => {
    const p = buildPolicyForCreate(base, false, "8");
    expect(p.max_session_duration_sec).toBe(-1);
    expect(p.limit_duration_by_active_time).toBe(false);
  });
});

describe("formatActiveBudget", () => {
  it("formats used vs budget hours", () => {
    const row = {
      session_id: "s",
      board_label: "u",
      client_pubkey_b64: "",
      created_at_unix_ms: 0,
      expires_at_unix_ms: 0,
      revoked: false,
      active_ms: 7_200_000,
      policy: {
        max_session_duration_sec: 28800,
        limit_duration_by_active_time: true,
        traffic_total_bytes: -1,
        traffic_bytes_in_limit: -1,
        traffic_bytes_out_limit: -1,
      },
    };
    const f = formatActiveBudget(row);
    expect(f?.text).toBe("2.0h / 8.0h");
    expect(f?.warning).toBe(false);
  });

  it("hints when exhausted in DB but tunnels still online", () => {
    const row = {
      session_id: "s",
      board_label: "u",
      client_pubkey_b64: "",
      created_at_unix_ms: 0,
      expires_at_unix_ms: 0,
      revoked: false,
      active_ms: 3_600_000,
      proxy_tunnels_online: 2,
      policy: {
        max_session_duration_sec: 3600,
        limit_duration_by_active_time: true,
        traffic_total_bytes: -1,
        traffic_bytes_in_limit: -1,
        traffic_bytes_out_limit: -1,
      },
    };
    const f = formatActiveBudget(row);
    expect(f?.exhausted).toBe(true);
    expect(f?.showPersistedHint).toBe(true);
  });
});

describe("parseVpnCreateTemplate", () => {
  it("parses pirate-vpn-create-config", () => {
    const prefill = parseVpnCreateTemplate({
      type: "pirate-vpn-create-config",
      version: 1,
      board_label: "user32",
      preset: "stealth-rf",
      policy: {
        max_session_duration_sec: 14400,
        limit_duration_by_active_time: true,
        traffic_total_bytes: -1,
        traffic_bytes_in_limit: -1,
        traffic_bytes_out_limit: -1,
      },
      active_time_limit_enabled: true,
      active_hours: 4,
    });
    expect(prefill.board_label).toBe("user32");
    expect(prefill.activeTimeLimitEnabled).toBe(true);
    expect(prefill.activeHours).toBe("4");
  });

  it("parses stealth template with 4h active time budget", () => {
    const prefill = parseVpnCreateTemplate({
      type: "pirate-vpn-create-config",
      version: 1,
      board_label: "",
      board_label_random: true,
      preset: "stealth-rf",
      policy: {
        max_session_duration_sec: 14400,
        limit_duration_by_active_time: true,
        traffic_total_bytes: -1,
        traffic_bytes_in_limit: -1,
        traffic_bytes_out_limit: -1,
      },
      active_time_limit_enabled: true,
      active_hours: 4,
      ingress: null,
      recipient_client_pubkey_b64: "",
    });
    expect(prefill.preset).toBe("stealth-rf");
    expect(prefill.activeTimeLimitEnabled).toBe(true);
    expect(prefill.activeHours).toBe("4");
    expect(prefill.policy.max_session_duration_sec).toBe("14400");
    expect(prefill.policy.limit_duration_by_active_time).toBe(true);
  });

  it("generates random board_label when board_label_random is true", () => {
    const prefill = parseVpnCreateTemplate({
      type: "pirate-vpn-create-config",
      version: 1,
      board_label: "",
      board_label_random: true,
      preset: "stealth-rf",
      policy: {
        max_session_duration_sec: -1,
        limit_duration_by_active_time: false,
        traffic_total_bytes: -1,
        traffic_bytes_in_limit: -1,
        traffic_bytes_out_limit: -1,
      },
    });
    expect(prefill.board_label).toMatch(/^vpn-[a-z0-9]{8}$/);
    expect(prefill.board_label_random).toBe(true);
  });
});

describe("parseVpnBundleImport", () => {
  it("extracts auth_vpn_bundle object", () => {
    const bundle = { id: "u", url: "https://x/y", key: "tok" };
    const s = parseVpnBundleImport({ auth_vpn_bundle: bundle });
    expect(JSON.parse(s)).toEqual(bundle);
  });

  it("accepts bare bundle", () => {
    const bundle = { id: "u", url: "https://x/y", key: "tok" };
    expect(JSON.parse(parseVpnBundleImport(bundle))).toEqual(bundle);
  });
});

describe("buildVpnSessionExport", () => {
  it("includes bundle and token", () => {
    const o = buildVpnSessionExport(
      {
        session_id: "sid",
        board_label: "u",
        client_pubkey_b64: "",
        created_at_unix_ms: 0,
        expires_at_unix_ms: 1,
        revoked: false,
        wire_mode: 0,
        active_ms: 0,
      },
      "secret",
      { auth_vpn_bundle: { id: "u", url: "https://h", key: "k" } },
      "https://grpc:50051",
    );
    expect(o.type).toBe("pirate-proxy-session");
    expect(o.session_token).toBe("secret");
    expect(o.grpc_url).toBe("https://grpc:50051");
  });
});

describe("durationSecToHours", () => {
  it("converts back", () => {
    expect(durationSecToHours(28800)).toBe(8);
  });
});

describe("resolveActiveTimeParams", () => {
  it("computes seconds from datetime-local until future", () => {
    const nowMs = 1_700_000_000_000;
    const endMs = nowMs + 4 * 3_600_000;
    const end = toDatetimeLocalValue(new Date(endMs));
    const r = resolveActiveTimeParams("datetime", "", end, nowMs);
    expect(r.ok).toBe(true);
    if (r.ok) {
      expect(r.seconds).toBeGreaterThanOrEqual(14_340);
      expect(r.seconds).toBeLessThanOrEqual(14_400);
      expect(r.hours).toBeCloseTo(4, 1);
    }
  });

  it("rejects past datetime", () => {
    const nowMs = 1_700_000_000_000;
    const end = toDatetimeLocalValue(new Date(nowMs - 60_000));
    const r = resolveActiveTimeParams("datetime", "", end, nowMs);
    expect(r.ok).toBe(false);
    if (!r.ok) {
      expect(r.error).toBe("past");
    }
  });
});

describe("randomWireConfigForm", () => {
  it("generates uuid for extrem preset", () => {
    const f = randomWireConfigForm("extrem");
    expect(f.uuid).toMatch(
      /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i,
    );
  });

  it("buildRealityTlsHint matches API shape", () => {
    expect(
      buildRealityTlsHint({
        dest: "www.oracle.com",
        fingerprint: "random",
        spider_x: "/",
      }),
    ).toEqual({
      mode: "reality",
      dest: "www.oracle.com",
      fingerprint: "random",
      spider_x: "/",
    });
  });

  it("buildWireConfigBody maps form to API shape", () => {
    const f = randomWireConfigForm("complex");
    const body = buildWireConfigBody("complex", f);
    expect(body.password).toBe(f.password);
    expect(body.method).toBe("aes-256-gcm");
  });
});

describe("stealthPresetPolicyForm", () => {
  it("uses 4h active time budget", () => {
    const p = stealthPresetPolicyForm();
    expect(p.max_session_duration_sec).toBe("14400");
    expect(p.limit_duration_by_active_time).toBe(true);
  });
});

describe("buildPolicyForAddTime", () => {
  it("extends max_session_duration_sec by added hours", () => {
    const row = {
      session_id: "s",
      board_label: "u",
      client_pubkey_b64: "",
      created_at_unix_ms: 0,
      expires_at_unix_ms: 0,
      revoked: false,
      active_ms: 3_600_000,
      policy: {
        max_session_duration_sec: 14400,
        limit_duration_by_active_time: true,
        traffic_total_bytes: -1,
        traffic_bytes_in_limit: -1,
        traffic_bytes_out_limit: -1,
      },
    };
    const p = buildPolicyForAddTime(row, 4);
    expect(p?.max_session_duration_sec).toBe(14400 + 14400);
    expect(p?.limit_duration_by_active_time).toBe(true);
  });

  it("returns null when session has no active-time policy", () => {
    const row = {
      session_id: "s",
      board_label: "u",
      client_pubkey_b64: "",
      created_at_unix_ms: 0,
      expires_at_unix_ms: 0,
      revoked: false,
      policy: {
        max_session_duration_sec: -1,
        limit_duration_by_active_time: false,
        traffic_total_bytes: -1,
        traffic_bytes_in_limit: -1,
        traffic_bytes_out_limit: -1,
      },
    };
    expect(buildPolicyForAddTime(row, 4)).toBeNull();
  });
});

describe("buildVpnCreateConfigExport", () => {
  it("exports template type", () => {
    const o = buildVpnCreateConfigExport({
      board_label: "u",
      preset: "stealth-rf",
      policy: {
        max_session_duration_sec: "-1",
        traffic_total_bytes: "-1",
        traffic_bytes_in_limit: "-1",
        traffic_bytes_out_limit: "-1",
        limit_duration_by_active_time: false,
      },
      activeTimeLimitEnabled: true,
      activeHours: "8",
      recipient_client_pubkey_b64: "",
      ingress: {
        enabled: false,
        protocol: "1",
        listen_port: "",
        listen_udp_port: "",
        config_json: "",
        tls_json: "",
      },
    });
    expect(o.type).toBe("pirate-vpn-create-config");
    expect((o.policy as { max_session_duration_sec: number }).max_session_duration_sec).toBe(
      28800,
    );
  });
});

describe("buildClientSettings", () => {
  it("builds combined RF rules with extras", () => {
    const cs = buildClientSettings({
      enabled: true,
      preset: "combined",
      ourExtraText: "accounts.google.com\n# comment\n\n*.auth0.com",
      passExtraText: "cursor.sh",
    });
    expect(cs).not.toBeNull();
    const dr = (cs!.default_rules as Record<string, unknown>) ?? {};
    expect(dr.block_json).toBe("@anti-adw");
    expect(dr.pass_json).toBe("@ru-full");
    expect(dr.our_json).toBe("@ru-block-domain");
    expect(dr.our_extra).toEqual(["accounts.google.com", "*.auth0.com"]);
    expect(dr.pass_extra).toEqual(["cursor.sh"]);
    expect(cs!.traffic_rule_source).toBe("bundles");
  });

  it("returns null when rules disabled", () => {
    expect(
      buildClientSettings({
        enabled: false,
        preset: "combined",
        ourExtraText: "",
        passExtraText: "",
      }),
    ).toBeNull();
  });

  it("builds ru-full-only preset", () => {
    const cs = buildClientSettings({
      enabled: true,
      preset: "ru-full-only",
      ourExtraText: "",
      passExtraText: "cursor.sh",
    });
    expect(cs).not.toBeNull();
    const dr = (cs!.default_rules as Record<string, unknown>) ?? {};
    expect(dr.pass_json).toBe("@ru-full");
    expect(dr.block_json).toBeUndefined();
    expect(dr.our_json).toBeUndefined();
    expect(dr.pass_extra).toEqual(["cursor.sh"]);
  });
});

describe("clientRulesFromClientSettings", () => {
  it("recognizes ru-full-only preset", () => {
    const form = clientRulesFromClientSettings({
      traffic_rule_source: "bundles",
      default_rules: { pass_json: "@ru-full" },
    });
    expect(form?.preset).toBe("ru-full-only");
    expect(form?.enabled).toBe(true);
  });
});

describe("enrichAuthVpnBundle", () => {
  it("embeds client_settings into bundle", () => {
    const bundle = { id: "u", url: "https://h/b", key: "tok" };
    const cs = buildClientSettings(clientRulesFormFromConnectionPreset("stealth-rf"));
    const out = enrichAuthVpnBundle(bundle, cs);
    expect(out?.client_settings).toEqual(cs);
    expect(buildAuthVpnCmd(out!)).toContain("client_settings");
  });
});

describe("parseLinesToHosts", () => {
  it("skips blank and comment lines", () => {
    expect(parseLinesToHosts("a.com\n\n# skip\nb.com")).toEqual(["a.com", "b.com"]);
  });
});

describe("formatVpnCreateError", () => {
  const hint =
    "Check deploy-server and GRPC_ENDPOINT (http://127.0.0.1:50052).";

  it("detects deploy-server gateway errors", () => {
    expect(isDeployServerGatewayError("transport error (HTTP 502 / bad_gateway)")).toBe(
      true,
    );
    expect(isDeployServerGatewayError("board label required")).toBe(false);
  });

  it("appends hint for gateway errors", () => {
    const out = formatVpnCreateError(
      "transport error (HTTP 502 / bad_gateway)",
      hint,
    );
    expect(out).toContain("transport error");
    expect(out).toContain(hint);
  });

  it("passes through unrelated errors", () => {
    expect(formatVpnCreateError("board label required", hint)).toBe(
      "board label required",
    );
  });
});
