import {
  deleteVpnClientRelease,
  fetchVpnClientReleases,
  patchVpnClientMinVersion,
  publishVpnClientRelease,
  unpublishVpnClientRelease,
  uploadVpnClientReleaseArtifact,
} from "../api/client.js";
import type { VpnClientReleaseRow } from "../api/types.js";
import { ApiRequestError } from "../api/types.js";
import { t } from "../i18n/index.js";

function el<T extends HTMLElement>(id: string): T | null {
  return document.getElementById(id) as T | null;
}

function showError(msg: string): void {
  const p = el<HTMLParagraphElement>("vpn-client-error");
  if (!p) return;
  if (!msg) {
    p.hidden = true;
    p.textContent = "";
    return;
  }
  p.hidden = false;
  p.textContent = msg;
}

function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KiB`;
  return `${(n / (1024 * 1024)).toFixed(1)} MiB`;
}

function renderRow(row: VpnClientReleaseRow): HTMLTableRowElement {
  const tr = document.createElement("tr");
  const pub = row.published
    ? `<span class="ok-text">${t("vpnClient.published")}</span>`
    : `<span class="muted">${t("vpnClient.draft")}</span>`;
  tr.innerHTML = `
    <td>${row.version}</td>
    <td>${row.platform}</td>
    <td>${row.arch}</td>
    <td>${row.artifact_kind}</td>
    <td>${formatBytes(row.size_bytes)}</td>
    <td>${pub}</td>
    <td class="actions-cell"></td>
  `;
  const actions = tr.querySelector(".actions-cell") as HTMLTableCellElement;
  if (!row.published) {
    const pubBtn = document.createElement("button");
    pubBtn.type = "button";
    pubBtn.className = "ghost";
    pubBtn.textContent = t("vpnClient.publish");
    pubBtn.addEventListener("click", () => void onPublish(row.id));
    actions.appendChild(pubBtn);
  } else {
    const unpubBtn = document.createElement("button");
    unpubBtn.type = "button";
    unpubBtn.className = "ghost";
    unpubBtn.textContent = t("vpnClient.unpublish");
    unpubBtn.addEventListener("click", () => void onUnpublish(row.id));
    actions.appendChild(unpubBtn);
  }
  const delBtn = document.createElement("button");
  delBtn.type = "button";
  delBtn.className = "ghost danger-text";
  delBtn.textContent = t("vpnClient.delete");
  delBtn.addEventListener("click", () => void onDelete(row.id));
  actions.appendChild(delBtn);
  return tr;
}

async function onPublish(id: number): Promise<void> {
  showError("");
  try {
    await publishVpnClientRelease(id, true);
    await loadVpnClientReleases();
  } catch (e) {
    showError(e instanceof ApiRequestError ? e.message : String(e));
  }
}

async function onUnpublish(id: number): Promise<void> {
  showError("");
  try {
    await unpublishVpnClientRelease(id);
    await loadVpnClientReleases();
  } catch (e) {
    showError(e instanceof ApiRequestError ? e.message : String(e));
  }
}

async function onDelete(id: number): Promise<void> {
  if (!window.confirm(t("vpnClient.deleteConfirm"))) return;
  showError("");
  try {
    await deleteVpnClientRelease(id);
    await loadVpnClientReleases();
  } catch (e) {
    showError(e instanceof ApiRequestError ? e.message : String(e));
  }
}

export async function loadVpnClientReleases(): Promise<void> {
  const tbody = el<HTMLTableSectionElement>("vpn-client-tbody");
  const minInput = el<HTMLInputElement>("vpn-client-min-version");
  if (!tbody) return;
  showError("");
  tbody.innerHTML = `<tr><td colspan="7" class="muted">${t("loading")}</td></tr>`;
  try {
    const data = await fetchVpnClientReleases();
    if (minInput && document.activeElement !== minInput) {
      minInput.value = data.min_version;
    }
    tbody.replaceChildren();
    if (!data.releases.length) {
      const tr = document.createElement("tr");
      tr.innerHTML = `<td colspan="7" class="muted">${t("vpnClient.empty")}</td>`;
      tbody.appendChild(tr);
      return;
    }
    for (const row of data.releases) {
      tbody.appendChild(renderRow(row));
    }
  } catch (e) {
    tbody.replaceChildren();
    const tr = document.createElement("tr");
    tr.innerHTML = `<td colspan="7" class="danger-text">${e instanceof ApiRequestError ? e.message : String(e)}</td>`;
    tbody.appendChild(tr);
  }
}

async function onApplyMinVersion(): Promise<void> {
  const minInput = el<HTMLInputElement>("vpn-client-min-version");
  if (!minInput) return;
  const v = minInput.value.trim();
  if (!v) return;
  showError("");
  try {
    await patchVpnClientMinVersion(v);
    await loadVpnClientReleases();
  } catch (e) {
    showError(e instanceof ApiRequestError ? e.message : String(e));
  }
}

async function onUpload(): Promise<void> {
  const fileInput = el<HTMLInputElement>("vpn-client-file");
  const versionInput = el<HTMLInputElement>("vpn-client-version");
  const platformSelect = el<HTMLSelectElement>("vpn-client-platform");
  const archSelect = el<HTMLSelectElement>("vpn-client-arch");
  const progress = el<HTMLParagraphElement>("vpn-client-upload-progress");
  if (!fileInput?.files?.[0] || !versionInput || !platformSelect || !archSelect) {
    showError(t("vpnClient.uploadMissing"));
    return;
  }
  const file = fileInput.files[0];
  const version = versionInput.value.trim();
  if (!version) {
    showError(t("vpnClient.versionRequired"));
    return;
  }
  showError("");
  if (progress) {
    progress.hidden = false;
    progress.textContent = t("vpnClient.uploading");
  }
  try {
    await uploadVpnClientReleaseArtifact({
      file,
      version,
      platform: platformSelect.value,
      arch: archSelect.value,
      onProgress: (received, total) => {
        if (progress) {
          progress.textContent = `${t("vpnClient.uploading")} ${Math.round((received / total) * 100)}%`;
        }
      },
    });
    fileInput.value = "";
    if (progress) progress.hidden = true;
    await loadVpnClientReleases();
  } catch (e) {
    if (progress) progress.hidden = true;
    showError(e instanceof ApiRequestError ? e.message : String(e));
  }
}

export function bindVpnClientTab(): void {
  el<HTMLButtonElement>("vpn-client-refresh")?.addEventListener("click", () => {
    void loadVpnClientReleases();
  });
  el<HTMLButtonElement>("vpn-client-apply-min")?.addEventListener("click", () => {
    void onApplyMinVersion();
  });
  el<HTMLButtonElement>("vpn-client-upload")?.addEventListener("click", () => {
    void onUpload();
  });
}
