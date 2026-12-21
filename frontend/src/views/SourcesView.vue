<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import { Plus, Radar, RefreshCw, Shield, Square, Trash2 } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()

const name = ref('')
const url = ref('')
const rawUris = ref('')
const fetchViaProxy = ref(false)
const busy = ref(false)

const warpEnabled = ref(Boolean(store.warp?.enabled))
const warpMode = ref(store.warp?.mode || 'standard')
const warpCountry = ref(store.warp?.country || 'US')
const warpDetour = ref(Boolean(store.warp?.auto_detour))
const warpTimeout = ref(Number(store.settings?.warp_timeout_sec || 35))

async function addSource() {
  if (!name.value.trim()) return
  busy.value = true
  try {
    await api.createSource({
      name: name.value.trim(),
      url: url.value.trim() || undefined,
      raw_uris: rawUris.value.trim() || undefined,
      fetch_via_proxy: fetchViaProxy.value,
    })
    name.value = ''
    url.value = ''
    rawUris.value = ''
    await store.refreshSources()
    await store.refreshStatus()
    store.notify('Source added')
  } catch (e: any) {
    store.notify(e.message, 'err')
  } finally {
    busy.value = false
  }
}

async function refreshSrc(id: string) {
  try {
    const r = await api.refreshSource(id)
    await store.refreshSources()
    await store.refreshStatus()
    store.notify(`Fetched ${r.fetched} (+${r.added} new)`)
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function deleteSrc(id: string) {
  try {
    await api.deleteSource(id)
    await store.refreshSources()
    await store.refreshStatus()
    store.notify('Source deleted')
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function runProbe() {
  try {
    const r = await api.probeRun({ profile: store.settings?.active_profile })
    store.notify(`Parallel probe started (${r.node_count} nodes)`)
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function stopProbe() {
  await api.probeStop()
  store.notify('Cancelling probe...', 'warn')
}

async function applyWarp() {
  busy.value = true
  try {
    await api.updateSettings({ warp_timeout_sec: Number(warpTimeout.value) })
    await api.configureWarp({
      enabled: warpEnabled.value,
      mode: warpMode.value,
      country: warpCountry.value,
      auto_detour: warpDetour.value,
    })
    await store.refreshWarp()
    await store.refreshStatus()
    store.notify(warpEnabled.value ? 'warp-plus ready' : 'warp-plus stopped')
  } catch (e: any) {
    store.notify(e.message, 'err')
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="space-y-5">
    <!-- Parallel Probe Bar -->
    <div class="card p-5 flex flex-wrap items-center justify-between gap-4">
      <div>
        <h2 class="text-base font-semibold text-slate-100">{{ t('sources.title') }}</h2>
        <p class="text-xs text-slate-400">
          {{ store.status?.node_count ?? 0 }} harvested nodes · Ephemeral ports 19000–19100 (zero downtime)
        </p>
      </div>
      <div class="flex items-center gap-2">
        <button v-if="!store.probeProgress" @click="runProbe" class="btn-primary text-xs">
          <Radar class="h-4 w-4" />
          {{ t('sources.probeNow') }}
        </button>
        <button v-else @click="stopProbe" class="btn-danger text-xs">
          <Square class="h-3.5 w-3.5" />
          {{ t('sources.probeStop') }} ({{ store.probeProgress.done }}/{{ store.probeProgress.total }})
        </button>
      </div>
    </div>

    <div v-if="store.speedo?.connected" class="flex items-start gap-3 rounded-[6px] border border-[#D97706]/35 bg-[#D97706]/10 p-4 text-xs text-[#D97706]">
      <span>{{ t('speedo.sourceBanner') }}</span>
    </div>

    <div v-if="store.probeProgress" class="card p-4">
      <div class="flex justify-between text-xs mb-1.5">
        <span class="text-[#F4F4F5]">{{ t('sources.probing') }}: {{ store.probeProgress.current_node }}</span>
        <span class="font-mono text-slate-300">{{ store.probeProgress.done }} / {{ store.probeProgress.total }}</span>
      </div>
      <div class="h-2 w-full rounded-full bg-[#0D0D0F] overflow-hidden">
        <div
          class="h-full bg-[#22C55E] transition-all"
          :style="{ width: `${Math.round((store.probeProgress.done / Math.max(store.probeProgress.total, 1)) * 100)}%` }"
        ></div>
      </div>
    </div>

    <div class="grid gap-5 lg:grid-cols-2">
      <!-- Add Source -->
      <div class="card p-5 space-y-3">
        <h3 class="text-sm font-semibold text-slate-200">{{ t('sources.addSource') }}</h3>
        <input v-model="name" class="input" :placeholder="t('sources.name')" />
        <input v-model="url" class="input" :placeholder="t('sources.url')" dir="ltr" />
        <textarea v-model="rawUris" rows="4" class="input font-mono text-xs" :placeholder="t('sources.rawUris')" dir="ltr"></textarea>
        <label class="flex items-center gap-2 text-xs text-slate-300">
          <input v-model="fetchViaProxy" type="checkbox" class="rounded border-[#232327] bg-[#0D0D0F] accent-[#22C55E]" />
          {{ t('sources.viaProxy') }}
        </label>
        <button @click="addSource" :disabled="busy" class="btn-primary w-full text-xs">
          <Plus class="h-4 w-4" />
          {{ t('sources.addBtn') }}
        </button>
      </div>

      <!-- warp-plus -->
      <div class="card p-5 space-y-3">
        <div class="flex items-center gap-2">
          <Shield class="h-4 w-4 text-[#F4F4F5]" />
          <h3 class="text-sm font-semibold text-slate-200">{{ t('sources.warpTitle') }}</h3>
        </div>
        <p class="text-xs text-slate-400">{{ t('sources.warpDesc') }}</p>

        <label class="flex items-center gap-2 text-xs text-slate-200">
          <input v-model="warpEnabled" type="checkbox" class="accent-[#22C55E]" />
          {{ t('sources.warpEnable') }}
        </label>

        <div class="grid grid-cols-2 gap-3">
          <div>
            <label class="block text-[11px] text-slate-400 mb-1">{{ t('sources.warpMode') }}</label>
            <select v-model="warpMode" class="input">
              <option value="standard">Normal (WARP)</option>
              <option value="gool">Gool (WARP-in-WARP)</option>
              <option value="psiphon">Psiphon (Exit Country)</option>
            </select>
          </div>
          <div>
            <label class="block text-[11px] text-slate-400 mb-1">{{ t('sources.warpCountry') }}</label>
            <select v-model="warpCountry" class="input" :disabled="warpMode !== 'psiphon'">
              <option value="US">US</option>
              <option value="DE">DE</option>
              <option value="NL">NL</option>
              <option value="UK">UK</option>
            </select>
          </div>
        </div>

        <div class="grid grid-cols-2 gap-3 items-center">
          <label class="flex items-center gap-2 text-xs text-slate-300">
            <input v-model="warpDetour" type="checkbox" class="accent-[#22C55E]" />
            {{ t('sources.warpDetour') }}
          </label>
          <div>
            <label class="block text-[11px] text-slate-400 mb-1">{{ t('sources.warpTimeout') }}</label>
            <input v-model.number="warpTimeout" type="number" min="10" max="120" class="input" />
          </div>
        </div>

        <button @click="applyWarp" :disabled="busy" class="btn-secondary w-full text-xs">
          {{ t('sources.warpApply') }}
        </button>
      </div>
    </div>

    <!-- Sources List -->
    <div class="card p-5">
      <div v-if="!store.sources.length" class="text-center text-sm text-slate-500 py-4">{{ t('simple.noConfigHint') }}</div>
      <div v-else class="space-y-2">
        <div
          v-for="s in store.sources"
          :key="s.id"
          class="flex flex-wrap items-center justify-between gap-2 rounded-[6px] border border-[#232327] bg-[#0D0D0F] px-4 py-3 text-xs"
        >
          <div>
            <div class="font-medium text-slate-100">{{ s.name }} <span class="text-slate-400">({{ s.node_count }} nodes)</span></div>
            <div class="font-mono text-[11px] text-slate-500 break-all" dir="ltr">{{ s.url || 'Raw URI import' }}</div>
          </div>
          <div class="flex items-center gap-2">
            <button v-if="s.url" @click="refreshSrc(s.id)" class="btn-secondary px-2.5 py-1 text-[11px]">
              <RefreshCw class="h-3 w-3" /> {{ t('sources.refresh') }}
            </button>
            <button @click="deleteSrc(s.id)" class="btn-danger px-2.5 py-1 text-[11px]">
              <Trash2 class="h-3 w-3" /> {{ t('sources.delete') }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
