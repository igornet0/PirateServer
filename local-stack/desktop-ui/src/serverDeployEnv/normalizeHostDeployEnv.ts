import { parseDotEnv, serializeDotEnv } from "./parseSerialize";

function defaultControlApiPort(map: Map<string, string>): string {
  const raw = map.get("CONTROL_API_PORT")?.trim();
  if (raw && /^\d+$/.test(raw)) return raw;
  return "8080";
}

/** Normalize loopback direct URL for nginx proxy_pass (must be http://127.0.0.1:PORT). */
export function normalizeControlApiDirectUrl(raw: string, port: string): string {
  const t = raw.trim().replace(/\/+$/, "");
  if (!t) return `http://127.0.0.1:${port}`;
  if (t === "https://127.0.0.1" || t === "http://127.0.0.1") {
    return `http://127.0.0.1:${port}`;
  }
  if (
    (t === "https://[::1]" || t === "http://[::1]") &&
    !t.includes(`:${port}`)
  ) {
    return `http://127.0.0.1:${port}`;
  }
  if (t.startsWith("https://127.0.0.1") && !/:8080$/.test(t)) {
    return `http://127.0.0.1:${port}`;
  }
  return t;
}

/**
 * Fix common host deploy env mistakes before save (e.g. DIRECT_URL=https://127.0.0.1).
 * Returns updated .env text, applied fixes, and non-mutating warnings.
 */
export function normalizeHostDeployEnvContent(content: string): {
  content: string;
  fixes: string[];
  warnings: string[];
} {
  const map = parseDotEnv(content);
  const fixes: string[] = [];
  const warnings: string[] = [];
  const port = defaultControlApiPort(map);

  const directKey = "DEPLOY_CONTROL_API_DIRECT_URL";
  const directBefore = map.get(directKey)?.trim() ?? "";
  const directAfter = normalizeControlApiDirectUrl(directBefore, port);
  if (directAfter !== directBefore) {
    map.set(directKey, directAfter);
    fixes.push(
      directBefore
        ? `${directKey}: ${directBefore} → ${directAfter}`
        : `${directKey}: (set) ${directAfter}`,
    );
  } else if (!directBefore) {
    map.set(directKey, directAfter);
    fixes.push(`${directKey}: (set) ${directAfter}`);
  }

  const publicKey = "DEPLOY_CONTROL_API_PUBLIC_URL";
  const pubBefore = map.get(publicKey)?.trim() ?? "";
  const grpcKey = "DEPLOY_GRPC_PUBLIC_URL";
  const grpcBefore = map.get(grpcKey)?.trim() ?? "";
  if (!pubBefore && grpcBefore.startsWith("https://")) {
    try {
      const u = new URL(grpcBefore);
      const inferred = `https://${u.hostname}`;
      map.set(publicKey, inferred);
      fixes.push(`${publicKey}: (set) ${inferred} from DEPLOY_GRPC_PUBLIC_URL`);
    } catch {
      /* ignore */
    }
  }

  const pubAfter = map.get(publicKey)?.trim() ?? pubBefore;
  const bootstrapKey = "DEPLOY_BOOTSTRAP_PUBLIC_HOST";
  const bootstrapBefore = map.get(bootstrapKey)?.trim() ?? "";
  if (!bootstrapBefore && pubAfter) {
    map.set(bootstrapKey, pubAfter);
    fixes.push(`${bootstrapKey}: (set) ${pubAfter} from DEPLOY_CONTROL_API_PUBLIC_URL`);
  }

  if (grpcBefore) {
    try {
      const u = new URL(grpcBefore);
      const grpcPort =
        u.port || (u.protocol === "https:" ? "443" : u.protocol === "http:" ? "80" : "");
      if (grpcPort === "443" && u.protocol === "https:") {
        const suggested = `https://${u.hostname}:50051`;
        warnings.push(
          `${grpcKey}: for ngix-grpc-http use ${suggested} (not :443 unless gRPC is on 443)`,
        );
      }
    } catch {
      /* ignore */
    }
  }

  if (fixes.length === 0) {
    return { content, fixes, warnings };
  }
  return { content: serializeDotEnv(map), fixes, warnings };
}
