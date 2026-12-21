export interface ApiEnvelope<T> {
  ok: boolean
  data?: T
  error?: string
}

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`/api/v1${path}`, {
    headers: { 'Content-Type': 'application/json', ...(init?.headers || {}) },
    ...init,
  })
  const json = (await res.json()) as ApiEnvelope<T>
  if (!res.ok || !json.ok) {
    throw new Error(json.error || `HTTP ${res.status}`)
  }
  return json.data as T
}

export const api = {
  getStatus: () => req<any>('/status'),
  coreStart: (mode = 'mixed') => req<any>('/core/start', { method: 'POST', body: JSON.stringify({ mode }) }),
  coreStop: () => req<any>('/core/stop', { method: 'POST', body: JSON.stringify({}) }),
  coreFailover: (reason = 'manual') => req<any>('/core/failover', { method: 'POST', body: JSON.stringify({ reason }) }),

  listSources: () => req<any[]>('/sources'),
  createSource: (payload: { name: string; url?: string; raw_uris?: string; refresh_min?: number; fetch_via_proxy?: boolean }) =>
    req<any>('/sources', { method: 'POST', body: JSON.stringify(payload) }),
  deleteSource: (id: string) => req<any>(`/sources/${id}`, { method: 'DELETE' }),
  refreshSource: (id: string) => req<any>(`/sources/${id}/refresh`, { method: 'POST' }),

  listNodes: (limit = 100) => req<any[]>(`/nodes?limit=${limit}`),
  probeRun: (payload: { profile?: string; batch_size?: number; limit?: number }) =>
    req<any>('/probe/run', { method: 'POST', body: JSON.stringify(payload) }),
  probeStop: () => req<any>('/probe/stop', { method: 'POST' }),

  getPool: () => req<any[]>('/pool'),
  selectPool: (tag: string) => req<any>('/pool/select', { method: 'POST', body: JSON.stringify({ tag }) }),

  getWarp: () => req<any>('/warp'),
  configureWarp: (payload: { enabled: boolean; mode?: string; country?: string; auto_detour?: boolean; force?: boolean }) =>
    req<any>('/warp/config', { method: 'POST', body: JSON.stringify(payload) }),

  getSpeedoStatus: () => req<any>('/speedo/status'),
  probeSpeedo: () => req<any>('/speedo/probe', { method: 'POST' }),
  setSpeedoCoexistence: (mode: 'yield' | 'auto_takeover' | 'manual') =>
    req<any>('/speedo/coexistence', { method: 'PUT', body: JSON.stringify({ mode }) }),

  getWindscribeStatus: () => req<any>('/windscribe/status'),
  getWindscribeResults: () => req<any[]>('/windscribe/results'),
  windscribeScan: (payload: { locations: string[]; protocols: string[]; max_ports_per_proto?: number; amneziawg_preset?: string }) =>
    req<any>('/windscribe/scan', { method: 'POST', body: JSON.stringify(payload) }),
  windscribeStop: () => req<any>('/windscribe/stop', { method: 'POST' }),
  windscribeConnect: (payload: { location: string; protocol: string; port?: number }) =>
    req<any>('/windscribe/connect', { method: 'POST', body: JSON.stringify(payload) }),
  windscribeDisconnect: () => req<any>('/windscribe/disconnect', { method: 'POST' }),

  getRouting: () => req<any>('/routing'),
  updateRouting: (payload: any) => req<any>('/routing', { method: 'PUT', body: JSON.stringify(payload) }),
  updateRulesets: () => req<any>('/routing/rulesets/update', { method: 'POST' }),

  getLan: () => req<any>('/lan'),
  updateLan: (payload: any) => req<any>('/lan', { method: 'PUT', body: JSON.stringify(payload) }),

  getSettings: () => req<any>('/settings'),
  updateSettings: (payload: any) => req<any>('/settings', { method: 'PUT', body: JSON.stringify(payload) }),
  installBinary: (name: string) => req<any>(`/binaries/${name}/install`, { method: 'POST' }),

  getLogs: (limit = 100) => req<any[]>(`/logs?limit=${limit}`),
  getTelemetry: () => req<any[]>('/telemetry'),
}
