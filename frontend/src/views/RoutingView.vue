<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import { RefreshCw, Save } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()

const bypassIr = ref(true)
const directText = ref('')
const proxyText = ref('')
const dnsLocal = ref('178.22.122.100')
const dnsRemote = ref('1.1.1.1')
const updating = ref(false)

function syncFromStore() {
  if (!store.routing) return
  bypassIr.value = Boolean(store.routing.bypass_ir)
  directText.value = (store.routing.direct_rules || []).join('\n')
  proxyText.value = (store.routing.proxy_rules || []).join('\n')
  dnsLocal.value = store.routing.dns_local || '178.22.122.100'
  dnsRemote.value = store.routing.dns_remote_host || '1.1.1.1'
}

onMounted(async () => {
  await store.refreshRouting()
  syncFromStore()
})

async function save() {
  try {
    await api.updateRouting({
      bypass_ir: bypassIr.value,
      direct_rules: directText.value.split('\n').map((s) => s.trim()).filter(Boolean),
      proxy_rules: proxyText.value.split('\n').map((s) => s.trim()).filter(Boolean),
      dns_local: dnsLocal.value.trim(),
      dns_remote_host: dnsRemote.value.trim(),
    })
    await store.refreshRouting()
    store.notify('Routing rules saved')
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function updateSets() {
  updating.value = true
  try {
    await api.updateRulesets()
    await store.refreshRouting()
    store.notify('Iran rule-sets updated')
  } catch (e: any) {
    store.notify(e.message, 'err')
  } finally {
    updating.value = false
  }
}
</script>

<template>
  <div class="space-y-5">
    <div class="card p-5 space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h2 class="text-base font-semibold text-slate-100">{{ t('routing.title') }}</h2>
        <button @click="updateSets" :disabled="updating" class="btn-secondary text-xs">
          <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': updating }" />
          {{ t('routing.updateRulesets') }}
        </button>
      </div>

      <label class="flex items-center gap-2 text-sm text-slate-200">
        <input v-model="bypassIr" type="checkbox" class="accent-[#22C55E]" />
        {{ t('routing.bypassIr') }}
      </label>

      <div class="grid gap-3 sm:grid-cols-2">
        <div v-for="rs in store.routing?.rulesets || []" :key="rs.name" class="rounded-[6px] border border-[#232327] bg-[#0D0D0F] p-3.5 text-xs">
          <div class="flex items-center justify-between mb-1">
            <span class="font-mono font-semibold text-slate-100">{{ rs.name }}.srs</span>
            <span
              class="rounded-full px-2 py-0.5 text-[10px]"
              :class="rs.exists ? 'bg-[#22C55E]/10 text-[#22C55E]' : 'bg-[#D97706]/10 text-[#D97706]'"
            >
              {{ rs.exists ? t('routing.cached') : t('routing.missing') }}
            </span>
          </div>
          <div class="text-slate-400 font-mono text-[11px]">{{ (rs.size_bytes / 1024).toFixed(1) }} KB</div>
        </div>
      </div>

      <div class="grid gap-4 md:grid-cols-2">
        <div>
          <label class="block text-xs text-slate-300 mb-1.5">{{ t('routing.directRules') }}</label>
          <textarea v-model="directText" rows="6" class="input font-mono text-xs" placeholder="shaparak.ir&#10;digikala.com" dir="ltr"></textarea>
        </div>
        <div>
          <label class="block text-xs text-slate-300 mb-1.5">{{ t('routing.proxyRules') }}</label>
          <textarea v-model="proxyText" rows="6" class="input font-mono text-xs" placeholder="gemini.google.com&#10;openai.com" dir="ltr"></textarea>
        </div>
      </div>

      <div class="grid gap-4 md:grid-cols-2">
        <div>
          <label class="block text-xs text-slate-300 mb-1">{{ t('routing.dnsLocal') }}</label>
          <input v-model="dnsLocal" class="input font-mono" dir="ltr" />
        </div>
        <div>
          <label class="block text-xs text-slate-300 mb-1">{{ t('routing.dnsRemote') }}</label>
          <input v-model="dnsRemote" class="input font-mono" dir="ltr" />
        </div>
      </div>

      <p class="rounded-[6px] border border-[#232327] bg-[#0D0D0F] px-3 py-2 text-[11px] text-slate-400">{{ t('routing.tunNote') }}</p>

      <button @click="save" class="btn-primary text-xs">
        <Save class="h-3.5 w-3.5" /> {{ t('routing.save') }}
      </button>
    </div>
  </div>
</template>
