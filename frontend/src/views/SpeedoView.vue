<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import ServiceBadges from '../components/ServiceBadges.vue'
import { Activity, AlertTriangle, RefreshCw, ShieldCheck } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()
const probing = ref(false)

onMounted(() => {
  store.refreshSpeedo()
})

async function setMode(mode: 'yield' | 'auto_takeover' | 'manual') {
  try {
    await api.setSpeedoCoexistence(mode)
    await store.refreshSpeedo()
    store.notify(`Coexistence: ${mode}`)
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function runHealthCheck() {
  probing.value = true
  try {
    await api.probeSpeedo()
    await store.refreshSpeedo()
    store.notify('Speedo health check complete')
  } catch (e: any) {
    store.notify(e.message, 'err')
  } finally {
    probing.value = false
  }
}
</script>

<template>
  <div class="space-y-5">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <h2 class="text-base font-semibold text-slate-100">{{ t('speedo.title') }}</h2>
        <p class="text-xs text-slate-400">{{ t('speedo.subtitle') }}</p>
      </div>
      <div class="flex items-center gap-2">
        <button @click="store.refreshSpeedo()" class="btn-secondary text-xs">
          <RefreshCw class="h-3.5 w-3.5" /> {{ t('speedo.refresh') }}
        </button>
        <button @click="runHealthCheck" :disabled="probing || !store.speedo?.connected" class="btn-primary text-xs">
          <Activity class="h-3.5 w-3.5" :class="{ 'animate-pulse': probing }" />
          {{ probing ? t('speedo.probing') : t('speedo.probeBtn') }}
        </button>
      </div>
    </div>

    <div v-if="store.speedo?.coexistence_warning" class="flex items-start gap-3 rounded-[6px] border border-[#D97706]/35 bg-[#D97706]/10 p-4 text-xs text-[#D97706]">
      <AlertTriangle class="h-5 w-5 shrink-0 text-[#D97706]" />
      <span>{{ t('speedo.sourceBanner') }}</span>
    </div>

    <div class="grid gap-5 lg:grid-cols-2">
      <!-- Status Card -->
      <div class="card p-5 space-y-4">
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <ShieldCheck class="h-5 w-5 text-[#F4F4F5]" />
            <h3 class="text-sm font-semibold text-slate-200">{{ t('speedo.adaptersTitle') }}</h3>
          </div>
          <span
            class="rounded-full border px-2.5 py-0.5 text-xs font-medium"
            :class="store.speedo?.connected ? 'border-[#22C55E]/35 bg-[#22C55E]/10 text-[#22C55E]' : 'border-slate-700 bg-slate-800/70 text-slate-400'"
          >
            {{ store.speedo?.connected ? t('speedo.connected') : t('speedo.disconnected') }}
          </span>
        </div>

        <div class="grid grid-cols-2 gap-3 text-xs">
          <div class="rounded-[6px] bg-[#0D0D0F] p-3">
            <span class="text-slate-400">{{ t('speedo.activeAdapter') }}</span>
            <div class="mt-1 font-medium text-slate-100">{{ store.speedo?.active_adapter || '—' }}</div>
          </div>
          <div class="rounded-[6px] bg-[#0D0D0F] p-3">
            <span class="text-slate-400">{{ t('speedo.adapterIp') }}</span>
            <div class="mt-1 font-mono text-[#F4F4F5]" dir="ltr">{{ store.speedo?.adapter_ip || '—' }}</div>
          </div>
        </div>

        <div class="text-xs text-slate-400">
          <b>{{ t('speedo.tunnelType') }}:</b> {{ store.speedo?.tunnel_type || '—' }}
        </div>

        <div v-if="store.speedo?.adapters?.length" class="space-y-1.5">
          <div
            v-for="a in store.speedo.adapters"
            :key="a.name"
            class="flex items-center justify-between rounded-lg border border-[#232327] bg-[#0D0D0F] px-3 py-2 text-xs"
          >
            <span class="text-slate-200">{{ a.name }}</span>
            <div class="flex items-center gap-2 font-mono" dir="ltr">
              <span class="text-slate-400">{{ a.ip || '—' }}</span>
              <span class="h-2 w-2 rounded-full" :class="a.connected ? 'bg-[#22C55E]' : 'bg-slate-600'"></span>
            </div>
          </div>
        </div>

        <div v-if="store.speedo?.processes_running?.length" class="text-[11px] text-slate-400">
          <b>{{ t('speedo.processes') }}:</b>
          <span class="font-mono text-slate-300 ms-1" dir="ltr">{{ store.speedo.processes_running.join(', ') }}</span>
        </div>
      </div>

      <!-- Coexistence Mode -->
      <div class="card p-5 space-y-3">
        <h3 class="text-sm font-semibold text-slate-200">{{ t('speedo.coexistenceTitle') }}</h3>
        <button
          v-for="opt in [
            { id: 'yield', title: t('speedo.yield'), desc: t('speedo.yieldDesc') },
            { id: 'auto_takeover', title: t('speedo.autoTakeover'), desc: t('speedo.autoTakeoverDesc') },
            { id: 'manual', title: t('speedo.manual'), desc: t('speedo.manualDesc') },
          ]"
          :key="opt.id"
          @click="setMode(opt.id as any)"
          class="w-full rounded-[6px] border p-3.5 text-start transition"
          :class="
            store.speedo?.coexistence_mode === opt.id
              ? 'border-[#3F3F46] bg-[#18181B]'
              : 'border-[#232327] bg-[#0D0D0F] hover:border-slate-600'
          "
        >
          <div class="text-sm font-medium text-slate-100">{{ opt.title }}</div>
          <div class="mt-0.5 text-xs text-slate-400">{{ opt.desc }}</div>
        </button>
      </div>
    </div>

    <!-- Latest Health Report -->
    <div class="card p-5 space-y-3">
      <h3 class="text-sm font-semibold text-slate-200">{{ t('speedo.probeTitle') }}</h3>
      <div v-if="!store.speedoLastProbe" class="py-6 text-center text-sm text-slate-400">
        {{ t('speedo.noProbe') }}
      </div>
      <div v-else class="space-y-3">
        <div class="flex flex-wrap items-center justify-between gap-3 text-xs">
          <div class="flex items-center gap-3 font-mono" dir="ltr">
            <span class="text-slate-200">{{ store.speedoLastProbe.egress_ip || '—' }} {{ store.speedoLastProbe.country ? `(${store.speedoLastProbe.country})` : '' }}</span>
            <span class="text-[#F4F4F5]">{{ store.speedoLastProbe.rtt_ms ?? '—' }} ms</span>
            <span class="text-slate-400">±{{ store.speedoLastProbe.jitter_ms ?? '—' }} ms</span>
            <span class="text-[#22C55E]">{{ store.speedoLastProbe.speed_kbps ? `${store.speedoLastProbe.speed_kbps} KB/s` : '—' }}</span>
          </div>
          <div class="text-lg font-bold text-slate-100 font-mono" dir="ltr">
            {{ Number(store.speedoLastProbe.score).toFixed(1) }} / 100
          </div>
        </div>
        <div class="h-2.5 w-full rounded-full bg-[#0D0D0F] overflow-hidden">
          <div
            class="h-full rounded-full transition-all"
            :class="store.speedoLastProbe.score >= 75 ? 'bg-[#22C55E]' : store.speedoLastProbe.score >= 40 ? 'bg-amber-500' : 'bg-[#EF4444]'"
            :style="{ width: `${Math.min(Math.max(store.speedoLastProbe.score, 2), 100)}%` }"
          ></div>
        </div>
        <ServiceBadges
          :gemini="store.speedoLastProbe.gemini_ok"
          :google="store.speedoLastProbe.google_clean"
          :youtube="store.speedoLastProbe.youtube_ok"
          :telegram="store.speedoLastProbe.telegram_ok"
          :github="store.speedoLastProbe.github_ok"
        />
        <div v-if="store.speedoLastProbe.status_reason" class="text-[11px] text-[#D97706] font-mono" dir="ltr">
          {{ store.speedoLastProbe.status_reason }}
        </div>
      </div>
    </div>
  </div>
</template>
