<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import ServiceBadges from './ServiceBadges.vue'
import { Globe, ShieldCheck } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()

const activeEntry = computed(() => {
  const tag = store.status?.active_route
  if (!tag) return null
  return store.pool.find((p) => p.tag === tag) || null
})

const score = computed(() => activeEntry.value?.score ?? 0)
const ringOffset = computed(() => {
  const circ = 2 * Math.PI * 36
  return circ - (Math.min(Math.max(score.value, 0), 100) / 100) * circ
})
const scoreColor = computed(() => (score.value >= 75 ? '#10b981' : score.value >= 40 ? '#f59e0b' : '#ef4444'))
</script>

<template>
  <div class="card p-5">
    <div class="flex flex-wrap items-start justify-between gap-4">
      <div class="space-y-2">
        <div class="flex items-center gap-2 text-xs text-slate-400">
          <Globe class="h-4 w-4 text-[#F4F4F5]" />
          <span>{{ t('dashboard.activeRoute') }}</span>
        </div>
        <h2 class="text-lg font-semibold text-slate-100">
          {{ activeEntry?.name || store.status?.active_route || t('dashboard.noRoute') }}
        </h2>
        <div class="grid grid-cols-2 gap-x-6 gap-y-1.5 text-xs sm:grid-cols-4">
          <div>
            <span class="text-slate-500">{{ t('dashboard.egressIp') }}</span>
            <div class="font-mono text-slate-200">{{ activeEntry?.egress_ip || store.status?.egress_ip || '—' }}</div>
          </div>
          <div>
            <span class="text-slate-500">{{ t('dashboard.country') }}</span>
            <div class="font-medium text-slate-200">{{ activeEntry?.country || store.status?.country || '—' }}</div>
          </div>
          <div>
            <span class="text-slate-500">{{ t('dashboard.protocol') }}</span>
            <div class="uppercase text-[#F4F4F5]">{{ activeEntry?.protocol || store.status?.mode || 'mixed' }}</div>
          </div>
          <div>
            <span class="text-slate-500">{{ t('dashboard.listenAddr') }}</span>
            <div class="font-mono text-slate-200">{{ store.status?.listen_addr || '127.0.0.1:10818' }}</div>
          </div>
        </div>
        <div class="pt-1">
          <ServiceBadges
            :gemini="activeEntry?.gemini_ok"
            :google="activeEntry?.google_clean"
            :youtube="activeEntry?.youtube_ok"
            :telegram="activeEntry?.telegram_ok"
            :github="activeEntry?.github_ok"
          />
        </div>
      </div>

      <!-- Score Ring -->
      <div class="relative flex h-24 w-24 shrink-0 items-center justify-center">
        <svg class="h-24 w-24 -rotate-90" viewBox="0 0 84 84">
          <circle cx="42" cy="42" r="36" fill="none" stroke="#1E1E22" stroke-width="6" />
          <circle
            cx="42"
            cy="42"
            r="36"
            fill="none"
            :stroke="scoreColor"
            stroke-width="6"
            stroke-linecap="round"
            :stroke-dasharray="2 * Math.PI * 36"
            :stroke-dashoffset="ringOffset"
          />
        </svg>
        <div class="absolute text-center" dir="ltr">
          <div class="text-xl font-bold text-slate-100">{{ score.toFixed(0) }}</div>
          <div class="text-[10px] text-slate-400">/ 100</div>
        </div>
      </div>
    </div>

    <div class="mt-4 flex items-center gap-2 rounded-[6px] border border-[#3F3F46] bg-[#18181B] px-3 py-2 text-[11px] text-[#F4F4F5]">
      <ShieldCheck class="h-4 w-4 shrink-0 text-[#F4F4F5]" />
      <span>{{ t('dashboard.safetyNote') }}</span>
    </div>
  </div>
</template>
