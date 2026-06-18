import { describe, expect, it } from "vitest";
import { normalizeHostDeployEnvContent } from "./normalizeHostDeployEnv";

describe("normalizeHostDeployEnvContent", () => {
  it("fixes https://127.0.0.1 direct URL", () => {
    const { content, fixes } = normalizeHostDeployEnvContent(
      "DEPLOY_CONTROL_API_DIRECT_URL=https://127.0.0.1\nCONTROL_API_PORT=8080\n",
    );
    expect(content).toContain("DEPLOY_CONTROL_API_DIRECT_URL=http://127.0.0.1:8080");
    expect(fixes.some((f) => f.includes("DEPLOY_CONTROL_API_DIRECT_URL"))).toBe(true);
  });

  it("adds DEPLOY_BOOTSTRAP_PUBLIC_HOST from control-api public URL", () => {
    const { content, fixes } = normalizeHostDeployEnvContent(
      "DEPLOY_CONTROL_API_PUBLIC_URL=https://shop.example.com\n",
    );
    expect(content).toContain("DEPLOY_BOOTSTRAP_PUBLIC_HOST=https://shop.example.com");
    expect(fixes.some((f) => f.includes("DEPLOY_BOOTSTRAP_PUBLIC_HOST"))).toBe(true);
  });

  it("warns when gRPC public URL uses :443 with ngix-grpc-http", () => {
    const input = [
      "CONTROL_API_PORT=8080",
      "DEPLOY_CONTROL_API_DIRECT_URL=http://127.0.0.1:8080",
      "DEPLOY_CONTROL_API_PUBLIC_URL=https://shop.example.com",
      "DEPLOY_BOOTSTRAP_PUBLIC_HOST=https://shop.example.com",
      "DEPLOY_GRPC_PUBLIC_URL=https://shop.example.com:443",
      "",
    ].join("\n");
    const { fixes, warnings, content } = normalizeHostDeployEnvContent(input);
    expect(fixes).toHaveLength(0);
    expect(warnings.some((w) => w.includes(":50051") && w.includes("ngix-grpc-http"))).toBe(true);
    expect(content).toBe(input);
  });

  it("does not re-serialize env when only warnings are present", () => {
    const json =
      '{"194.221.250.50":"web.telegram.org","149.154.167.50":"web.telegram.org"}';
    const input = [
      "CONTROL_API_PORT=8080",
      "DEPLOY_CONTROL_API_DIRECT_URL=http://127.0.0.1:8080",
      "DEPLOY_CONTROL_API_PUBLIC_URL=https://shop.example.com",
      "DEPLOY_BOOTSTRAP_PUBLIC_HOST=https://shop.example.com",
      "DEPLOY_GRPC_PUBLIC_URL=https://shop.example.com:443",
      `DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON='${json}'`,
      "",
    ].join("\n");
    const { fixes, warnings, content } = normalizeHostDeployEnvContent(input);
    expect(fixes).toHaveLength(0);
    expect(warnings.length).toBeGreaterThan(0);
    expect(content).toBe(input);
  });
});
