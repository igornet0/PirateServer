export type ControlApiPrefillInput = {
  /** Saved HTTP base when bookmark matches active gRPC connection. */
  savedBase?: string;
  sameServerAsActive: boolean;
  /** From host deploy env (JWT): DEPLOY_CONTROL_API_PUBLIC_URL */
  hostEnvPublicUrl?: string | null;
  /** From GetStatus: DEPLOY_CONTROL_API_PUBLIC_URL */
  serverPublicUrl?: string | null;
  /** From GetStatus: DEPLOY_CONTROL_API_DIRECT_URL (loopback skipped for remote desktop). */
  serverDirectUrl?: string | null;
  grpcBookmarkUrl: string;
};

function hostAuthorityFromGrpcUrl(endpoint: string): string | null {
  const s = endpoint.trim();
  if (!s) return null;
  let authority = s
    .replace(/^https:\/\//i, "")
    .replace(/^http:\/\//i, "");
  const slash = authority.indexOf("/");
  if (slash >= 0) authority = authority.slice(0, slash);
  authority = authority.trim();
  if (!authority) return null;
  if (authority.endsWith(":50051")) {
    authority = authority.slice(0, authority.length - ":50051".length);
  } else if (authority.startsWith("[")) {
    const close = authority.indexOf("]");
    if (close > 0) {
      const tail = authority.slice(close + 1);
      if (tail.startsWith(":")) {
        authority = authority.slice(0, close + 1);
      }
    }
  } else {
    const colon = authority.lastIndexOf(":");
    if (colon > 0 && authority.indexOf(":") === colon) {
      authority = authority.slice(0, colon);
    }
  }
  return authority;
}

function isPrivateOrLanHost(authority: string): boolean {
  let host = authority;
  if (host.startsWith("[")) {
    const close = host.indexOf("]");
    host = close > 0 ? host.slice(1, close) : host;
  }
  if (
    /^127\./.test(host) ||
    /^10\./.test(host) ||
    /^192\.168\./.test(host) ||
    /^172\.(1[6-9]|2\d|3[0-1])\./.test(host) ||
    /^localhost$/i.test(host) ||
    host === "::1" ||
    /^fe80:/i.test(host)
  ) {
    return true;
  }
  return false;
}

function isLoopbackControlApiBase(base: string): boolean {
  const t = base.trim().toLowerCase();
  return (
    t.startsWith("http://127.0.0.1") ||
    t.startsWith("https://127.0.0.1") ||
    t.startsWith("http://localhost") ||
    t.startsWith("https://localhost") ||
    t.includes("://[::1]")
  );
}

/** True when saved base matches a stale gRPC-derived heuristic (e.g. :8080 on a public host). */
export function isHeuristic8080ControlApiBase(savedBase: string, grpcUrl: string): boolean {
  const normalized = savedBase.trim().replace(/\/+$/, "");
  const h = suggestControlApiFromGrpcUrl(grpcUrl);
  if (h && normalized === h.replace(/\/+$/, "")) return true;
  if (/:8080$/.test(normalized)) {
    const authority = hostAuthorityFromGrpcUrl(grpcUrl);
    if (authority && normalized === `http://${authority}:8080`.replace(/\/+$/, "")) {
      return true;
    }
  }
  return false;
}

/**
 * Priority: saved (unless heuristic :8080) → host env public → GetStatus public → GetStatus direct (non-loopback) → gRPC heuristic.
 */
export function resolveControlApiPrefill(input: ControlApiPrefillInput): string {
  const saved = input.sameServerAsActive ? input.savedBase?.trim() ?? "" : "";
  if (saved && !isHeuristic8080ControlApiBase(saved, input.grpcBookmarkUrl)) {
    return saved;
  }

  const hostEnv = input.hostEnvPublicUrl?.trim();
  if (hostEnv) return hostEnv;

  const pub = input.serverPublicUrl?.trim();
  if (pub) return pub;

  const direct = input.serverDirectUrl?.trim();
  if (direct && !isLoopbackControlApiBase(direct)) return direct;

  return suggestControlApiFromGrpcUrl(input.grpcBookmarkUrl) ?? "";
}

/**
 * Best-effort control-api HTTP base from a deploy-server gRPC URL.
 * Standard gRPC port `:50051` → control-api `:8080` for plain HTTP (direct bind).
 * HTTPS gRPC URLs map to host-only (nginx on :443). Other authorities without a port stay host-only.
 */
export function suggestControlApiFromGrpcUrl(endpoint: string): string | null {
  const s = endpoint.trim();
  if (!s) return null;
  const isHttps = /^https:\/\//i.test(s);
  const scheme = isHttps ? "https" : "http";

  let authority = s
    .replace(/^https:\/\//i, "")
    .replace(/^http:\/\//i, "");
  const slash = authority.indexOf("/");
  if (slash >= 0) authority = authority.slice(0, slash);
  authority = authority.trim();
  if (!authority) return null;

  let strippedStandardGrpc = false;
  if (authority.endsWith(":50051")) {
    authority = authority.slice(0, authority.length - ":50051".length);
    strippedStandardGrpc = true;
  } else if (authority.startsWith("[")) {
    const close = authority.indexOf("]");
    if (close > 0) {
      const tail = authority.slice(close + 1);
      if (tail.startsWith(":")) {
        authority = authority.slice(0, close + 1);
      }
    }
  } else {
    const colon = authority.lastIndexOf(":");
    if (colon > 0 && authority.indexOf(":") === colon) {
      authority = authority.slice(0, colon);
    }
  }

  if (strippedStandardGrpc) {
    // HTTPS gRPC URL usually means public nginx on :443, not loopback :8080.
    if (isHttps) {
      return `${scheme}://${authority}`;
    }
    // Public hostname with ngix-grpc-http: control-api on :443, gRPC TLS on :50051.
    if (!isPrivateOrLanHost(authority)) {
      return `https://${authority}`;
    }
    return `${scheme}://${authority}:8080`;
  }
  return `${scheme}://${authority}`;
}
