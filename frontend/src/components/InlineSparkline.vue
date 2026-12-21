<script setup lang="ts">
import { computed } from 'vue'
import { useAppStore } from '../stores/app'

const store = useAppStore()

const W = 72
const H = 20

const series = computed<(number | null)[]>(() => {
  const m = store.graphMetric
  const slice = store.telemetry.slice(-24)
  return slice.map((p) => {
    if (m === 'latency') return p.rttMs
    if (m === 'speed') return p.downBps / 1024
    return p.conns
  })
})

const line = computed(() => {
  const vals = series.value.filter((v): v is number => v != null && Number.isFinite(v))
  if (vals.length === 0) return null
  const max = Math.max(store.graphMetric === 'latency' ? 100 : store.graphMetric === 'speed' ? 32 : 10, ...vals)
  const n = series.value.length
  const step = Math.max(n - 1, 1)
  let d = ''
  let started = false
  let lastX = 0
  let lastY = 0
  for (let i = 0; i < n; i++) {
    const v = series.value[i]
    if (v == null || !Number.isFinite(v)) {
      started = false
      continue
    }
    const x = 3 + (i / step) * (W - 6)
    const y = H - 3 - Math.min(Math.max(v / max, 0), 1) * (H - 6)
    d += `${started ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)} `
    started = true
    lastX = x
    lastY = y
  }
  return d ? { d: d.trim(), lastX, lastY } : null
})
</script>

<template>
  <button
    @click="store.cycleGraphMetric()"
    :title="`Metric: ${store.graphMetric} (click to toggle)`"
    class="inline-flex h-[22px] w-[74px] shrink-0 items-center justify-center rounded-[4px] border border-[#232327] bg-[#0D0D0F] transition-colors hover:border-[#3F3F46]"
    dir="ltr"
  >
    <svg :viewBox="`0 0 ${W} ${H}`" class="h-[20px] w-[72px] block">
      <line x1="0" :y1="H / 2" :x2="W" :y2="H / 2" stroke="#1E1E22" stroke-width="0.75" />
      <path
        v-if="line"
        :d="line.d"
        fill="none"
        stroke="#22C55E"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <circle v-if="line" :cx="line.lastX" :cy="line.lastY" r="2" fill="#22C55E" />
    </svg>
  </button>
</template>
