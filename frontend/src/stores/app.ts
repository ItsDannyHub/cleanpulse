import { defineStore } from 'pinia'
import { api } from '../api/client'
import { nativeBridge, type WindowMode } from '../api/native'

export type GraphMetric = 'latency' | 'speed' | 'connections'

export interface TelemetryPoint {
  ts: number
  source: string
  rttMs: number | null
  baselineRttMs: number | null
  downBps: number
  upBps: number
  conns: number | null
}

export interface LogEntry {
  ts: string
  level: string
  source: string
  message: string
}

function normalizePoint(p: any): TelemetryPoint {
  return {
    ts: Number(p?.ts || Date.now()),
    source: String(p?.source || 'idle'),
    rttMs: p?.rtt_ms != null ? Number(p.rtt_ms) : null,
    baselineRttMs: p?.baseline_rtt_ms != null ? Number(p.baseline_rtt_ms) : null,
    downBps: Number(p?.down_bps || 0),
    upBps: Number(p?.up_bps || 0),
    conns: p?.active_conns != null ? Number(p.active_conns) : null,
  }
}

const initNative = nativeBridge.getInitialState()
const savedMode = (initNative.mode || localStorage.getItem('cleanpulse_window_mode') || 'expanded') as WindowMode
const savedMetric = (localStorage.getItem('cleanpulse_graph_metric') || 'latency') as GraphMetric

export const useAppStore = defineStore('app', {
  state: () => ({
    status: null as any,
    pool: [] as any[],
    sources: [] as any[],
    warp: null as any,
    routing: null as any,
    lan: null as any,
    settings: null as any,
    windscribe: null as any,
    wsResults: [] as any[],
    speedo: null as any,
    speedoLastProbe: null as any,
    logs: [] as LogEntry[],
    telemetry: [] as TelemetryPoint[],
    probeProgress: null as any,
    wsProgress: null as any,
    wsConnected: false,
    toast: null as { message: string; type: 'ok' | 'err' | 'warn' } | null,
    logDrawerOpen: false,
    windowMode: savedMode,
    alwaysOnTop: Boolean(initNative.always_on_top),
    graphMetric: savedMetric,
    showQuickStart: false,
    activeTab: 'dashboard' as 'dashboard' | 'sources' | 'speedo' | 'windscribe' | 'routing' | 'lan' | 'settings',
  }),
  getters: {
    proMode: (s) => s.windowMode === 'pro',
  },
  actions: {
    applyBodyModeClass(mode: WindowMode) {
      document.documentElement.classList.toggle('slim-mode', mode === 'slim')
      document.body.classList.toggle('slim-mode', mode === 'slim')
    },
    setWindowMode(mode: WindowMode, notifyNative = true) {
      this.windowMode = mode
      localStorage.setItem('cleanpulse_window_mode', mode)
      this.applyBodyModeClass(mode)
      if (mode !== 'pro') this.logDrawerOpen = false
      if (notifyNative) nativeBridge.setWindowMode(mode)
    },
    setProMode(v: boolean) {
      this.setWindowMode(v ? 'pro' : 'expanded')
    },
    toggleAlwaysOnTop() {
      this.alwaysOnTop = !this.alwaysOnTop
      nativeBridge.setAlwaysOnTop(this.alwaysOnTop)
    },
    setGraphMetric(m: GraphMetric) {
      this.graphMetric = m
      localStorage.setItem('cleanpulse_graph_metric', m)
    },
    cycleGraphMetric() {
      const order: GraphMetric[] = ['latency', 'speed', 'connections']
      const next = order[(order.indexOf(this.graphMetric) + 1) % order.length]
      this.setGraphMetric(next)
    },
    notify(message: string, type: 'ok' | 'err' | 'warn' = 'ok') {
      this.toast = { message, type }
      setTimeout(() => {
        if (this.toast?.message === message) this.toast = null
      }, 3600)
    },
    async bootstrap() {
      this.applyBodyModeClass(this.windowMode)
      window.__cleanpulseSetMode = (mode) => this.setWindowMode(mode, false)
      window.__cleanpulseSetTop = (enabled) => { this.alwaysOnTop = enabled }

      await Promise.allSettled([
        this.refreshStatus(),
        this.refreshPool(),
        this.refreshSources(),
        this.refreshWarp(),
        this.refreshRouting(),
        this.refreshLan(),
        this.refreshSettings(),
        this.refreshSpeedo(),
        this.refreshLogs(),
        this.refreshTelemetry(),
      ])
      this.connectWs()
    },
    async refreshTelemetry() {
      try {
        const list = await api.getTelemetry()
        this.telemetry = (list || []).map(normalizePoint).slice(-60)
      } catch {}
    },
    async refreshSpeedo() {
      try {
        const res = await api.getSpeedoStatus()
        this.speedo = res.status
        this.speedoLastProbe = res.last_probe
      } catch {}
    },
    async refreshStatus() {
      try { this.status = await api.getStatus() } catch {}
    },
    async refreshPool() {
      try { this.pool = await api.getPool() } catch {}
    },
    async refreshSources() {
      try { this.sources = await api.listSources() } catch {}
    },
    async refreshWarp() {
      try { this.warp = await api.getWarp() } catch {}
    },
    async refreshRouting() {
      try { this.routing = await api.getRouting() } catch {}
    },
    async refreshLan() {
      try { this.lan = await api.getLan() } catch {}
    },
    async refreshSettings() {
      try { this.settings = await api.getSettings() } catch {}
    },
    async refreshWindscribe() {
      try {
        this.windscribe = await api.getWindscribeStatus()
        this.wsResults = await api.getWindscribeResults()
      } catch {}
    },
    async refreshLogs() {
      try { this.logs = await api.getLogs(120) } catch {}
    },
    connectWs() {
      const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
      const ws = new WebSocket(`${proto}//${window.location.host}/api/v1/ws`)
      ws.onopen = () => { this.wsConnected = true }
      ws.onclose = () => {
        this.wsConnected = false
        setTimeout(() => this.connectWs(), 3000)
      }
      ws.onmessage = (ev) => {
        try {
          const msg = JSON.parse(ev.data)
          if (msg.type === 'telemetry') {
            this.telemetry.push(normalizePoint(msg.payload))
            if (this.telemetry.length > 60) this.telemetry.shift()
          } else if (msg.type === 'log') {
            this.logs.unshift(msg.payload)
            if (this.logs.length > 200) this.logs.pop()
          } else if (msg.type === 'probe_progress') {
            this.probeProgress = msg.payload
            if (msg.payload.done >= msg.payload.total) {
              setTimeout(() => { this.probeProgress = null }, 3000)
            }
          } else if (msg.type === 'pool_updated') {
            this.pool = msg.payload?.routes || []
            this.refreshStatus()
          } else if (msg.type === 'failover') {
            this.notify(`${msg.payload.from_tag} → ${msg.payload.to_tag}`, 'warn')
            this.refreshStatus()
          } else if (msg.type === 'status_changed') {
            this.refreshStatus()
          } else if (msg.type === 'windscribe_progress') {
            this.wsProgress = msg.payload
            if (msg.payload.result) this.refreshWindscribe()
          } else if (msg.type === 'speedo_status') {
            this.speedo = msg.payload
            this.refreshStatus()
          } else if (msg.type === 'speedo_health') {
            this.speedoLastProbe = msg.payload
          }
        } catch {}
      }
    },
  },
})
