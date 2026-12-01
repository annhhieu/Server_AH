const KEY_STORAGE = "ah_admin_key";
const TENANT_STORAGE = "ah_tenant_id";
const BOOT_STORAGE = "ah_boot_id";

export function getKey() {
  return localStorage.getItem(KEY_STORAGE) || "";
}

export function setKey(key) {
  localStorage.setItem(KEY_STORAGE, key || "");
}

export function getTenantId() {
  return localStorage.getItem(TENANT_STORAGE) || "";
}

export function setTenantId(id) {
  localStorage.setItem(TENANT_STORAGE, id || "");
}

export function getBootId() {
  return sessionStorage.getItem(BOOT_STORAGE) || localStorage.getItem(BOOT_STORAGE) || "";
}

export function setBootId(id) {
  if (id) {
    sessionStorage.setItem(BOOT_STORAGE, id);
    localStorage.setItem(BOOT_STORAGE, id);
  }
}

export function clearSession() {
  localStorage.removeItem(KEY_STORAGE);
  localStorage.removeItem(TENANT_STORAGE);
  localStorage.removeItem(BOOT_STORAGE);
  sessionStorage.removeItem(BOOT_STORAGE);
}

/** Drop immortal legacy keys that survived earlier builds. */
export function scrubLegacyKey() {
  const key = getKey();
  if (key === "ah_admin_dev_change_me" || key.startsWith("ah_admin_")) {
    clearSession();
    return true;
  }
  return false;
}

export async function fetchBootId() {
  const res = await fetch("/api/v1/auth/boot");
  if (!res.ok) throw new Error("boot check failed");
  const data = await res.json();
  return data.boot_id;
}

/**
 * Compare local boot_id with server. Returns true if session must end.
 * On first sighting (no local boot yet) stores the current id without kicking.
 */
export async function serverRestarted() {
  const remote = await fetchBootId();
  const local = getBootId();
  if (!local) {
    setBootId(remote);
    return false;
  }
  if (local !== remote) {
    clearSession();
    setBootId(remote);
    return true;
  }
  return false;
}

/** Telemetry list may be a bare array (legacy) or `{ points|data: [] }`. */
export function normalizeTelemetryList(payload) {
  if (Array.isArray(payload)) return payload;
  if (payload && Array.isArray(payload.points)) return payload.points;
  if (payload && Array.isArray(payload.data)) return payload.data;
  return [];
}

export async function api(
  path,
  { method = "GET", body, key, skipAuthRedirect = false, signal } = {},
) {
  const token = key ?? getKey();
  const res = await fetch(path, {
    method,
    headers: {
      Authorization: `Bearer ${token}`,
      "Content-Type": "application/json",
    },
    body: body ? JSON.stringify(body) : undefined,
    signal,
  });
  const text = await res.text();
  let data = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    data = text;
  }
  if (!res.ok) {
    if (res.status === 401 && !skipAuthRedirect && !path.includes("/auth/login")) {
      clearSession();
      if (!window.location.pathname.startsWith("/login")) {
        window.location.assign("/login");
      }
    }
    const msg = typeof data === "string" ? data : data?.message || JSON.stringify(data);
    const err = new Error(msg || res.statusText);
    err.status = res.status;
    throw err;
  }
  return data;
}
