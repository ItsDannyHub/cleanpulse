<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import { Lock, Save, Unlock } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()

const mixedPort = ref(10818)
const minSpeed = ref(40)
const watchdogSec = ref(30)
const spikeMs = ref(1500)
const warpTimeout = ref(35)
const blockedText = ref('')
const customUrlsText = ref('')

function syncFromStore() {
  if (!store.settings) return
  mixedPort.value = Number(store.settings.mixed_port || 10818)
  minSpeed.value = Number(store.settings.min_throughput_kbps ?? 40)
  watchdogSec.value = Number(store.settings.watchdog_interval_sec || 30)
  spikeMs.value = Number(store.settings.spike_threshold_ms || 1500)
  warpTimeout.value = Number(store.settings.warp_timeout_sec || 35)
  blockedText.value = (store.settings.blocked_countries || []).join(', ')
  customUrlsText.value = (store.settings.custom_probe_urls || []).join('\n')
}

onMounted(async () => {
  await store.refreshSettings()
  syncFromStore()
})

async function save() {
  try {
    await api.updateSettings({
      mixed_port: Number(mixedPort.value),
      min_throughput_kbps: Number(minSpeed.value),
      watchdog_interval_sec: Number(watchdogSec.value),
      spike_threshold_ms: Number(spikeMs.value),
      warp_timeout_sec: Number(warpTimeout.value),
      blocked_countries: blockedText.value.split(',').map((s) => s.trim().toUpperCase()).filter(Boolean),
      custom_probe_urls: customUrlsText.value.split('\n').map((s) => s.trim()).filter(Boolean),
    })
    await store.refreshSettings()
    await store.refreshLan()
    await store.refreshStatus()
    store.notify(t('settings.saved'))
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function installBin(name: string) {
  try {
    await api.installBinary(name)
    await store.refreshStatus()
    store.notify(`${name} installed`)
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}
</script>

<template>
  <div class="space-y-5">
    <div class="card p-5 space-y-4">
      <h2 class="text-base font-semibold text-slate-100">{{ t('settings.title') }}</h2>

      <div class="grid gap-4 md:grid-cols-2">
        <div>
          <label class="block text-xs text-slate-300 mb-1">{{ t('settings.mixedPort') }}</label>
          <input v-model.number="mixedPort" type="number" min="1024" max="65535" class="input font-mono" dir="ltr" />
          <div class="mt-2 flex flex-wrap gap-2">
            <button @click="mixedPort = 10818" class="btn-secondary px-2.5 py-1 text-[11px]">{{ t('settings.safePreset') }}</button>
            <button @click="mixedPort = 10808" class="btn-secondary px-2.5 py-1 text-[11px]">{{ t('settings.stdPreset') }}</button>
          </div>
        </div>
        <div>
          <label class="block text-xs text-slate-300 mb-1">{{ t('settings.internalPorts') }}</label>
          <div class="rounded-[6px] border border-[#232327] bg-[#0D0D0F] px-3 py-2.5 font-mono text-xs text-slate-400" dir="ltr">
            warp-plus: 10828 · clash-api: 19090 · probes: 19000–19100
          </div>
        </div>
      </div>

      <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <div>
          <label class="block text-xs text-slate-300 mb-1">{{ t('settings.minSpeed') }}</label>
          <input v-model.number="minSpeed" type="number" min="1" class="input" />
        </div>
        <div>
          <label class="block text-xs text-slate-300 mb-1">{{ t('settings.watchdogInterval') }}</label>
          <input v-model.number="watchdogSec" type="number" min="10" class="input" />
        </div>
        <div>
          <label class="block text-xs text-slate-300 mb-1">{{ t('settings.spikeMs') }}</label>
          <input v-model.number="spikeMs" type="number" min="100" class="input" />
        </div>
        <div>
          <label class="block text-xs text-slate-300 mb-1">{{ t('sources.warpTimeout') }}</label>
          <input v-model.number="warpTimeout" type="number" min="10" max="120" class="input" />
        </div>
      </div>

      <div>
        <label class="block text-xs text-slate-300 mb-1">{{ t('settings.blockedCountries') }}</label>
        <input v-model="blockedText" class="input font-mono" dir="ltr" />
      </div>

      <div>
        <label class="block text-xs text-slate-300 mb-1">{{ t('settings.customUrls') }}</label>
        <textarea v-model="customUrlsText" rows="3" class="input font-mono text-xs" dir="ltr" placeholder="https://api.openai.com/"></textarea>
      </div>

      <button @click="save" class="btn-primary text-xs">
        <Save class="h-3.5 w-3.5" /> {{ t('settings.save') }}
      </button>
    </div>

    <!-- Safety Gates -->
    <div class="card p-5 space-y-3">
      <h3 class="text-sm font-semibold text-slate-200">{{ t('settings.safetyTitle') }}</h3>
      <div class="grid gap-3 sm:grid-cols-3 text-xs">
        <div
          v-for="gate in [
            { label: t('settings.sysproxy'), ok: store.status?.safety_flags?.allow_system_proxy },
            { label: t('settings.tun'), ok: store.status?.safety_flags?.allow_tun },
            { label: t('settings.wsLive'), ok: store.status?.safety_flags?.allow_live_windscribe },
          ]"
          :key="gate.label"
          class="flex items-center justify-between rounded-[6px] border border-[#232327] bg-[#0D0D0F] px-3 py-2.5"
        >
          <span class="text-slate-300">{{ gate.label }}</span>
          <span class="inline-flex items-center gap-1" :class="gate.ok ? 'text-[#D97706]' : 'text-[#22C55E]'">
            <component :is="gate.ok ? Unlock : Lock" class="h-3.5 w-3.5" />
            {{ gate.ok ? t('settings.allowed') : t('settings.locked') }}
          </span>
        </div>
      </div>
      <p class="text-[11px] text-slate-400">{{ t('settings.recoveryHint') }}</p>
    </div>

    <!-- Binaries -->
    <div class="card p-5 space-y-3">
      <h3 class="text-sm font-semibold text-slate-200">{{ t('settings.binaries') }}</h3>
      <div class="space-y-2 text-xs">
        <div v-for="(info, key) in store.status?.binaries || {}" :key="key" class="flex flex-wrap items-center justify-between gap-2 rounded-[6px] border border-[#232327] bg-[#0D0D0F] px-3 py-2.5">
          <div>
            <span class="font-mono font-semibold text-slate-200">{{ key }}</span>
            <span class="mx-2 text-slate-400">{{ info?.version || 'missing' }}</span>
          </div>
          <div class="flex items-center gap-2">
            <span class="font-mono text-[11px] text-slate-500" dir="ltr">{{ info?.source }}</span>
            <button v-if="!info?.path && String(key) !== 'windscribe_cli'" @click="installBin(String(key))" class="btn-secondary px-2.5 py-1 text-[11px]">
              {{ t('settings.install') }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
