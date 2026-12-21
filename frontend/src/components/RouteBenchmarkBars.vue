<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import ServiceBadges from './ServiceBadges.vue'

const store = useAppStore()
const { t } = useI18n()

function barClass(score: number) {
  if (score >= 75) return 'bg-[#22C55E]'
  if (score >= 40) return 'bg-amber-500'
  return 'bg-[#EF4444]'
}

async function selectRoute(tag: string) {
  try {
    await api.selectPool(tag)
    store.notify(`Active route → ${tag}`)
    await store.refreshStatus()
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}
</script>

<template>
  <div class="card p-5">
    <div class="mb-4 flex items-center justify-between">
      <h3 class="text-sm font-semibold text-slate-200">{{ t('dashboard.warmPool') }}</h3>
      <span class="text-xs text-slate-400 font-mono" dir="ltr">{{ store.pool.length }} / 5</span>
    </div>

    <div v-if="!store.pool.length" class="rounded-[6px] border border-dashed border-[#232327] p-6 text-center text-sm text-slate-400">
      {{ t('dashboard.warmPoolEmpty') }}
    </div>

    <div v-else class="space-y-3">
      <div
        v-for="r in store.pool"
        :key="r.tag"
        class="rounded-[6px] border border-[#232327] bg-[#0D0D0F] p-3.5 transition hover:border-slate-600"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <span class="rounded-md bg-slate-800 px-2 py-0.5 font-mono text-[11px] text-[#F4F4F5]">{{ r.tag }}</span>
            <span class="font-medium text-slate-100">{{ r.name }}</span>
            <span class="rounded bg-slate-800/80 px-1.5 py-0.5 text-[10px] uppercase text-slate-300">{{ r.protocol }}</span>
            <span v-if="r.is_detour" class="rounded bg-purple-500/20 px-1.5 py-0.5 text-[10px] text-purple-300">WARP Detour</span>
          </div>
          <div class="flex items-center gap-3 text-xs">
            <span class="font-mono text-slate-300">{{ r.rtt_ms ?? '—' }} ms</span>
            <span class="font-mono text-slate-400">±{{ r.jitter_ms ?? '—' }} ms</span>
            <span class="font-mono text-[#22C55E]">{{ r.speed_kbps ? `${r.speed_kbps} KB/s` : '—' }}</span>
            <span class="font-bold text-slate-100">{{ Number(r.score).toFixed(1) }}</span>
            <button
              v-if="store.status?.active_route === r.tag"
              disabled
              class="rounded-lg border border-[#22C55E]/35 bg-[#22C55E]/10 px-2.5 py-1 text-[11px] font-medium text-[#22C55E]"
            >
              {{ t('dashboard.active') }}
            </button>
            <button v-else @click="selectRoute(r.tag)" class="btn-secondary px-2.5 py-1 text-[11px]">
              {{ t('dashboard.switch') }}
            </button>
          </div>
        </div>

        <div class="my-2.5 h-2 w-full overflow-hidden rounded-full bg-[#0D0D0F]">
          <div class="h-full rounded-full transition-all duration-300" :class="barClass(r.score)" :style="{ width: `${Math.min(Math.max(r.score, 2), 100)}%` }"></div>
        </div>

        <div class="flex flex-wrap items-center justify-between gap-2">
          <ServiceBadges :gemini="r.gemini_ok" :google="r.google_clean" :youtube="r.youtube_ok" :telegram="r.telegram_ok" :github="r.github_ok" />
          <span class="font-mono text-[11px] text-slate-400">{{ r.egress_ip || '—' }} {{ r.country ? `(${r.country})` : '' }}</span>
        </div>
      </div>
    </div>
  </div>
</template>
