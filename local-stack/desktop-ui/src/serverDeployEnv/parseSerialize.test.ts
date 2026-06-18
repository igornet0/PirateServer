import { describe, expect, it } from "vitest";
import { escapeEnvValue, parseDotEnv, serializeDotEnv } from "./parseSerialize";

const JSON_FALLBACK =
  '{"194.221.250.50":"web.telegram.org","149.154.167.50":"web.telegram.org"}';

describe("parseDotEnv / escapeEnvValue round-trip", () => {
  it("parses double-quoted JSON with escaped inner quotes", () => {
    const content = `DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON="{\\"194.221.250.50\\":\\"web.telegram.org\\"}"\n`;
    const map = parseDotEnv(content);
    expect(map.get("DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON")).toBe(
      '{"194.221.250.50":"web.telegram.org"}',
    );
  });

  it("parses single-quoted JSON without escapes", () => {
    const content = `DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON='${JSON_FALLBACK}'\n`;
    const map = parseDotEnv(content);
    expect(map.get("DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON")).toBe(JSON_FALLBACK);
  });

  it("serializes JSON with single quotes", () => {
    expect(escapeEnvValue(JSON_FALLBACK)).toBe(`'${JSON_FALLBACK}'`);
  });

  it("round-trips JSON through parse → serialize → parse without growing escapes", () => {
    let content = `DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON='${JSON_FALLBACK}'\n`;
    for (let i = 0; i < 5; i++) {
      const map = parseDotEnv(content);
      expect(map.get("DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON")).toBe(JSON_FALLBACK);
      content = serializeDotEnv(map);
    }
    expect(content).toContain(`DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON='${JSON_FALLBACK}'`);
    expect(content).not.toMatch(/\\\\/);
  });

  it("recovers from previously corrupted double-escaped JSON", () => {
    const corrupted =
      'DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON="{\\"194.221.250.50\\":\\"web.telegram.org\\"}"\n';
    const map = parseDotEnv(corrupted);
    const value = map.get("DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON") ?? "";
    expect(value).toBe('{"194.221.250.50":"web.telegram.org"}');
    const reserialized = serializeDotEnv(map);
    expect(reserialized).toContain(
      `DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON='{"194.221.250.50":"web.telegram.org"}'`,
    );
  });

  it("round-trips paths with backslashes via double quotes", () => {
    const path = "C:\\Program Files\\pirate\\keys.json";
    const content = `MY_PATH="${path.replace(/\\/g, "\\\\")}"\n`;
    const map = parseDotEnv(content);
    expect(map.get("MY_PATH")).toBe(path);
    const out = escapeEnvValue(path);
    expect(parseDotEnv(`MY_PATH=${out}\n`).get("MY_PATH")).toBe(path);
  });

  it("round-trips newlines in double-quoted values", () => {
    const value = "line1\nline2";
    const content = `MULTI="line1\\nline2"\n`;
    expect(parseDotEnv(content).get("MULTI")).toBe(value);
    expect(parseDotEnv(`MULTI=${escapeEnvValue(value)}\n`).get("MULTI")).toBe(value);
  });
});
