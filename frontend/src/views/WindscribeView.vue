<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import ServiceBadges from '../components/ServiceBadges.vue'
import { AlertTriangle, Lock, Play, RefreshCw, Square } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()

const selectedLocs = ref<string[]>([])
const selectedProtos = ref<string[]>(['wireguard', 'stealth', 'wstunnel'])
const selectedAwg = ref('')

const canLive = () => Boolean(store.status?.safety_flags?.allow_live_windscribe)

onMounted(() => {
  store.refreshWindscribe()
})

async function startScan() {
  try {
    await api.windscribeScan({
      locations: selectedLocs.value,
      protocols: selectedProtos.value,
      max_ports_per_proto: 2,
      amneziawg_preset: selectedAwg.value || undefined,
    })
    store.notify('Windscribe sequential scan started')
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function stopScan() {
  await api.windscribeStop()
  store.notify('Stopping Windscribe scan...', 'warn')
}

async function connect(loc: string, proto: string, port?: number) {
  try {
    await api.windscribeConnect({ location: loc, protocol: proto, port })
    store.notify(`Connected: ${loc} (${proto})`)
    store.refreshWindscribe()
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function disconnect() {
  try {
    await api.windscribeDisconnect()
    store.notify('Windscribe disconnected')
    store.refreshWindscribe()
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}
</script>

<template>
  <div class="space-y-5">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h2 class="text-base font-semibold text-slate-100">{{ t('windscribe.title') }}</h2>
      <button @click="store.refreshWindscribe()" class="btn-secondary text-xs">
        <RefreshCw class="h-3.5 w-3.5" /> {{ t('speedo.refresh') }}
      </button>
    </div>

    <!-- Sequential Scan Notice -->
    <div class="flex items-start gap-3 rounded-[6px] border border-[#D97706]/35 bg-[#D97706]/10 p-4 text-xs text-[#D97706]">
      <AlertTriangle class="h-5 w-5 shrink-0 text-[#D97706]" />
      <span>{{ t('windscribe.seqWarning') }}</span>
    </div>

    <!-- Safety Gate Banner -->
    <div v-if="!canLive()" class="flex items-start gap-3 rounded-[6px] border border-[#3F3F46] bg-[#18181B] p-4 text-xs text-[#F4F4F5]">
      <Lock class="h-5 w-5 shrink-0 text-[#F4F4F5]" />
      <span>{{ t('windscribe.gateWarning') }}</span>
    </div>

    <div v-if="store.windscribe && !store.windscribe.available" class="card p-6 text-center text-sm text-slate-400">
      {{ t('windscribe.unavailable') }}
    </div>

    <div v-else-if="store.windscribe" class="grid gap-5 lg:grid-cols-2">
      <div class="card p-5 space-y-3">
        <h3 class="text-sm font-semibold text-slate-200">{{ t('windscribe.locations') }} ({{ store.windscribe.free_locations?.length || 0 }})</h3>
        <div class="max-h-56 overflow-y-auto space-y-1.5 pr-1">
          <label
            v-for="loc in store.windscribe.free_locations"
            :key="loc.raw"
            class="flex items-center justify-between rounded-lg border border-[#232327] bg-[#0D0D0F] px-3 py-2 text-xs cursor-pointer hover:border-slate-600"
          >
            <div class="flex items-center gap-2">
              <input v-model="selectedLocs" :value="loc.connect_target" type="checkbox" class="accent-[#22C55E]" />
              <span class="text-slate-200">{{ loc.region }} — {{ loc.city }} ({{ loc.nickname }})</span>
            </div>
            <span v-if="loc.is_10gbps" class="rounded bg-[#18181B] px-1.5 py-0.5 text-[10px] text-[#F4F4F5]">10G</span>
          </label>
        </div>
      </div>

      <div class="card p-5 space-y-4">
        <div>
          <h3 class="text-sm font-semibold text-slate-200 mb-2">{{ t('windscribe.protocols') }}</h3>
          <div class="flex flex-wrap gap-2">
            <label
              v-for="(ports, proto) in store.windscribe.ports"
              :key="proto"
              class="flex items-center gap-2 rounded-[6px] border border-[#232327] bg-[#0D0D0F] px-3 py-1.5 text-xs cursor-pointer"
            >
              <input v-model="selectedProtos" :value="proto" type="checkbox" class="accent-[#22C55E]" />
              <span class="uppercase font-medium text-slate-200">{{ proto }}</span>
              <span class="font-mono text-[10px] text-slate-400">({{ ports.slice(0, 3).join(', ') }})</span>
            </label>
          </div>
        </div>

        <div>
          <h3 class="text-sm font-semibold text-slate-200 mb-1.5">{{ t('windscribe.amneziawg') }}</h3>
          <select v-if="store.windscribe.amneziawg_presets?.length" v-model="selectedAwg" class="input">
            <option value="">Default</option>
            <option v-for="p in store.windscribe.amneziawg_presets" :key="p" :value="p">{{ p }}</option>
          </select>
          <p v-else class="text-xs text-slate-500">{{ t('windscribe.noPresets') }}</p>
        </div>

        <div class="flex flex-wrap gap-2 pt-2">
          <button @click="startScan" :disabled="!canLive() || !selectedLocs.length" class="btn-primary text-xs">
            <Play class="h-3.5 w-3.5" /> {{ t('windscribe.startScan') }}
          </button>
          <button @click="stopScan" :disabled="!canLive()" class="btn-secondary text-xs">
            <Square class="h-3.5 w-3.5" /> {{ t('windscribe.stopScan') }}
          </button>
          <button @click="disconnect" :disabled="!canLive()" class="btn-danger text-xs">
            {{ t('windscribe.disconnect') }}
          </button>
        </div>
      </div>
    </div>

    <!-- Ranked Results -->
    <div class="card p-5">
      <h3 class="text-sm font-semibold text-slate-200 mb-3">{{ t('windscribe.results') }}</h3>
      <div v-if="!store.wsResults.length" class="text-sm text-slate-400 py-4 text-center">{{ t('windscribe.noResults') }}</div>
      <div v-else class="space-y-2.5">
        <div v-for="r in store.wsResults" :key="r.id" class="rounded-[6px] border border-[#232327] bg-[#0D0D0F] p-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2 text-xs">
              <span class="font-semibold text-slate-100">{{ r.location }}</span>
              <span class="uppercase text-[#F4F4F5]">{{ r.protocol }}:{{ r.port }}</span>
              <span v-if="r.amneziawg" class="rounded bg-purple-500/20 px-1.5 py-0.5 text-[10px] text-purple-300">{{ r.amneziawg }}</span>
            </div>
            <div class="flex items-center gap-3 text-xs">
              <span class="font-mono text-slate-300">{{ r.rtt_ms ?? '—' }} ms</span>
              <span class="font-bold text-slate-100">{{ Number(r.score).toFixed(1) }}</span>
              <button @click="connect(r.location, r.protocol, r.port)" :disabled="!canLive()" class="btn-secondary px-2.5 py-1 text-[11px]">
                {{ t('windscribe.connect') }}
              </button>
            </div>
          </div>
          <div class="my-2 h-2 w-full rounded-full bg-[#0D0D0F] overflow-hidden">
            <div class="h-full rounded-full" :class="r.score >= 75 ? 'bg-[#22C55E]' : r.score >= 40 ? 'bg-amber-500' : 'bg-[#EF4444]'" :style="{ width: `${Math.min(Math.max(r.score, 2), 100)}%` }"></div>
          </div>
          <ServiceBadges :gemini="r.gemini_ok" :google="r.google_clean" :youtube="r.youtube_ok" :telegram="r.telegram_ok" :github="r.github_ok" />
        </div>
      </div>
    </div>
  </div>
</template>
