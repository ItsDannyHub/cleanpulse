<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore, type GraphMetric } from '../stores/app'

const store = useAppStore()
const { t } = useI18n()

const tabs: { id: GraphMetric; labelKey: string }[] = [
  { id: 'latency', labelKey: 'linear.latency' },
  { id: 'speed', labelKey: 'linear.speed' },
  { id: 'connections', labelKey: 'linear.connections' },
]

function formatRate(bps: number): string {
  if (bps >= 1024 * 1024) return `${(bps / (1024 * 1024)).toFixed(2)} MB/s`
  return `${(bps / 1024).toFixed(1)} KB/s`
}

const latest = computed(() => store.telemetry[store.telemetry.length - 1] || null)

const W = 680
const H = 136
const PAD_L = 44
const PAD_R = 10
const PAD_T = 10
const PAD_B = 10
const PLOT_W = W - PAD_L - PAD_R
const PLOT_H = H - PAD_T - PAD_B

const primarySeries = computed<(number | null)[]>(() => {
  const m = store.graphMetric
  return store.telemetry.map((p) => {
    if (m === 'latency') return p.rttMs
    if (m === 'speed') return p.downBps / 1024
    return p.conns
  })
})

const secondarySeries = computed<(number | null)[]>(() => {
  const m = store.graphMetric
  return store.telemetry.map((p) => {
    if (m === 'latency') return p.baselineRttMs
    if (m === 'speed') return p.upBps / 1024
    return null
  })
})

const maxVal = computed(() => {
  const vals = [...primarySeries.value, ...secondarySeries.value].filter((v): v is number => v != null && Number.isFinite(v))
  const rawMax = vals.length ? Math.max(...vals) : 0
  if (store.graphMetric === 'latency') return Math.max(100, Math.ceil((rawMax * 1.25) / 50) * 50)
  if (store.graphMetric === 'speed') return Math.max(32, Math.ceil((rawMax * 1.25) / 16) * 16)
  return Math.max(10, Math.ceil((rawMax * 1.3) / 5) * 5)
})

const yTicks = computed(() => {
  const m = maxVal.value
  return [m, m * 0.66, m * 0.33, 0].map((val, i) => ({
    y: PAD_T + (i / 3) * PLOT_H,
    label:
      store.graphMetric === 'speed' && val >= 1024
        ? `${(val / 1024).toFixed(1)}M`
        : `${Math.round(val)}`,
  }))
})

function buildLine(series: (number | null)[]): { d: string; lastX: number; lastY: number } | null {
  const n = series.length
  if (n === 0) return null
  const maxSlots = Math.max(n - 1, 1)
  let d = ''
  let started = false
  let lastX = 0
  let lastY = 0
  for (let i = 0; i < n; i++) {
    const v = series[i]
    if (v == null || !Number.isFinite(v)) {
      started = false
      continue
    }
    const x = PAD_L + (i / maxSlots) * PLOT_W
    const y = PAD_T + PLOT_H - Math.min(Math.max(v / maxVal.value, 0), 1) * PLOT_H
    d += `${started ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)} `
    started = true
    lastX = x
    lastY = y
  }
  return d ? { d: d.trim(), lastX, lastY } : null
}

const primaryLine = computed(() => buildLine(primarySeries.value))
const secondaryLine = computed(() => buildLine(secondarySeries.value))

const sourceLabel = computed(() => {
  const src = latest.value?.source
  if (src === 'sing-box') return 'sing-box · 19090'
  if (src === 'speedo') return 'Speedo · adapter bytes'
  return 'idle'
})
</script>

<template>
  <section class="rounded-[6px] border border-[#232327] bg-[#111113] p-3.5">
    <!-- Panel Header -->
    <div class="mb-2.5 flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-3">
        <span class="text-[12px] font-medium text-[#F4F4F5]">{{ t('linear.liveTelemetry') }}</span>
        <!-- Segmented Metric Switcher -->
        <div class="inline-flex rounded-[4px] border border-[#232327] bg-[#0A0A0B] p-0.5 text-[11px]">
          <button
            v-for="tab in tabs"
            :key="tab.id"
            @click="store.setGraphMetric(tab.id)"
            class="rounded-[3px] px-2 py-0.5 font-medium transition-colors"
            :class="
              store.graphMetric === tab.id
                ? 'bg-[#232327] text-[#F4F4F5]'
                : 'text-[#71717A] hover:text-[#F4F4F5]'
            "
          >
            {{ t(tab.labelKey) }}
          </button>
        </div>
      </div>

      <!-- Right-aligned Tabular Readouts -->
      <div class="flex flex-wrap items-center gap-3.5 text-[11px] font-mono num-ltr">
        <span class="text-[#22C55E]">
          {{ latest?.rttMs != null ? `${Math.round(latest.rttMs)} ms` : '— ms' }}
        </span>
        <span class="text-[#F4F4F5]">
          <span class="text-[#71717A] me-1">DL</span>{{ latest ? formatRate(latest.downBps) : '0.0 KB/s' }}
        </span>
        <span class="text-[#A1A1AA]">
          <span class="text-[#71717A] me-1">UL</span>{{ latest ? formatRate(latest.upBps) : '0.0 KB/s' }}
        </span>
        <span class="text-[#A1A1AA]">
          {{ latest?.conns != null ? `${latest.conns} ${t('linear.connUnit')}` : `— ${t('linear.connUnit')}` }}
        </span>
      </div>
    </div>

    <!-- Sharp Line Graph Canvas (always LTR) -->
    <div class="relative rounded-[4px] border border-[#232327] bg-[#0D0D0F] p-1" dir="ltr">
      <svg :viewBox="`0 0 ${W} ${H}`" class="h-[136px] w-full block">
        <!-- Horizontal gridlines + Y ticks -->
        <g v-for="(tick, idx) in yTicks" :key="idx">
          <line
            :x1="PAD_L"
            :y1="tick.y"
            :x2="W - PAD_R"
            :y2="tick.y"
            stroke="#1E1E22"
            stroke-width="1"
          />
          <text
            :x="PAD_L - 8"
            :y="tick.y + 3"
            text-anchor="end"
            fill="#52525B"
            font-size="10"
            font-family="ui-monospace, SFMono-Regular, Menlo, monospace"
          >
            {{ tick.label }}
          </text>
        </g>

        <!-- Secondary line (Upload / Baseline RTT) -->
        <path
          v-if="secondaryLine"
          :d="secondaryLine.d"
          fill="none"
          stroke="#52525B"
          stroke-width="1.25"
          stroke-linejoin="round"
          stroke-linecap="round"
        />

        <!-- Primary line (Latency / Download / Connections) -->
        <path
          v-if="primaryLine"
          :d="primaryLine.d"
          fill="none"
          stroke="#22C55E"
          stroke-width="1.5"
          stroke-linejoin="round"
          stroke-linecap="round"
        />

        <!-- Live right-edge dot -->
        <circle
          v-if="primaryLine"
          :cx="primaryLine.lastX"
          :cy="primaryLine.lastY"
          r="2.75"
          fill="#22C55E"
        />
      </svg>

      <div
        v-if="!primaryLine"
        class="pointer-events-none absolute inset-0 flex items-center justify-center text-[11px] text-[#52525B]"
      >
        {{ t('linear.noData') }}
      </div>
    </div>

    <div class="mt-1.5 flex items-center justify-between text-[10px] text-[#52525B] font-mono" dir="ltr">
      <span>{{ sourceLabel }}</span>
      <span>60s · {{ store.telemetry.length }} samples</span>
    </div>
  </section>
</template>
