<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import QRCode from 'qrcode'
import { Check, Copy, Wifi } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()

const enabled = ref(false)
const selectedIp = ref('')
const authEnabled = ref(false)
const username = ref('')
const password = ref('')
const dashLan = ref(false)
const qrDataUrl = ref('')
const copied = ref(false)

async function renderQr() {
  const uri = store.lan?.socks_uri
  if (!uri) {
    qrDataUrl.value = ''
    return
  }
  try {
    qrDataUrl.value = await QRCode.toDataURL(uri, {
      width: 220,
      margin: 2,
      color: { dark: '#060a14', light: '#f8fafc' },
    })
  } catch {
    qrDataUrl.value = ''
  }
}

function syncFromStore() {
  if (!store.lan) return
  enabled.value = Boolean(store.lan.enabled)
  selectedIp.value = store.lan.selected_ip || store.lan.lan_ip || ''
  authEnabled.value = Boolean(store.lan.auth_enabled)
  username.value = store.lan.username || ''
  dashLan.value = Boolean(store.lan.dashboard_lan_enabled)
  renderQr()
}

onMounted(async () => {
  await store.refreshLan()
  syncFromStore()
})

watch(() => store.lan?.socks_uri, renderQr)

async function save() {
  try {
    await api.updateLan({
      enabled: enabled.value,
      selected_ip: selectedIp.value,
      auth_enabled: authEnabled.value,
      username: username.value,
      password: password.value || undefined,
      dashboard_lan_enabled: dashLan.value,
    })
    await store.refreshLan()
    await store.refreshStatus()
    renderQr()
    store.notify('LAN settings saved')
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function copyUri(val: string) {
  await navigator.clipboard.writeText(val)
  copied.value = true
  setTimeout(() => (copied.value = false), 2000)
}
</script>

<template>
  <div class="grid gap-5 lg:grid-cols-2">
    <div class="card p-5 space-y-4">
      <div class="flex items-center gap-2">
        <Wifi class="h-5 w-5 text-[#F4F4F5]" />
        <div>
          <h2 class="text-base font-semibold text-slate-100">{{ t('lan.title') }}</h2>
          <p class="text-xs text-slate-400">{{ t('lan.subtitle') }}</p>
        </div>
      </div>

      <label class="flex items-center gap-2 text-sm text-slate-100">
        <input v-model="enabled" type="checkbox" class="accent-[#22C55E]" />
        {{ t('lan.enable') }}
      </label>

      <div>
        <label class="block text-xs text-slate-300 mb-1.5">{{ t('lan.ifaceLabel') }}</label>
        <select v-model="selectedIp" class="input font-mono text-xs" dir="ltr">
          <option v-for="iface in store.lan?.interfaces || []" :key="`${iface.name}-${iface.ip}`" :value="iface.ip">
            {{ iface.ip }} — {{ iface.name }} [{{ iface.is_virtual ? t('lan.virtual') : t('lan.physical') }}]
          </option>
        </select>
      </div>

      <label class="flex items-center gap-2 text-xs text-slate-300">
        <input v-model="authEnabled" type="checkbox" class="accent-[#22C55E]" />
        {{ t('lan.authEnable') }}
      </label>

      <div v-if="authEnabled" class="grid grid-cols-2 gap-3">
        <input v-model="username" class="input" :placeholder="t('lan.username')" dir="ltr" />
        <input v-model="password" type="password" class="input" :placeholder="t('lan.password')" dir="ltr" />
      </div>

      <label class="flex items-center gap-2 text-xs text-slate-300">
        <input v-model="dashLan" type="checkbox" class="accent-[#22C55E]" />
        {{ t('lan.dashLan') }}
      </label>

      <p class="rounded-[6px] border border-[#D97706]/35 bg-[#D97706]/10 px-3 py-2 text-[11px] text-[#D97706]">
        {{ t('lan.restartHint') }}
      </p>

      <button @click="save" class="btn-primary text-xs">{{ t('lan.save') }}</button>
    </div>

    <div class="card p-5 flex flex-col items-center justify-center gap-4 text-center">
      <h3 class="text-sm font-semibold text-slate-200">{{ t('lan.qrTitle') }}</h3>
      <img v-if="qrDataUrl" :src="qrDataUrl" alt="CleanPulse LAN QR Code" class="h-52 w-52 rounded-[6px] border border-[#232327] bg-white p-2" />
      <div v-else class="flex h-52 w-52 items-center justify-center rounded-[6px] border border-dashed border-[#232327] text-xs text-slate-500">
        No LAN IP detected
      </div>

      <div v-if="store.lan?.socks_uri" class="w-full space-y-2 text-start">
        <div class="flex items-center gap-2 rounded-[6px] border border-[#232327] bg-[#0D0D0F] px-3 py-2">
          <code class="flex-1 truncate font-mono text-[11px] text-[#F4F4F5]" dir="ltr">{{ store.lan.socks_uri }}</code>
          <button @click="copyUri(store.lan.socks_uri)" class="btn-secondary px-2 py-1 text-[11px]">
            <component :is="copied ? Check : Copy" class="h-3.5 w-3.5" />
            {{ copied ? t('lan.copied') : t('lan.copy') }}
          </button>
        </div>
        <div class="text-xs text-slate-400">
          {{ t('lan.httpProxy') }}: <span class="font-mono text-slate-200" dir="ltr">{{ store.lan.http_proxy }}</span>
        </div>
        <div class="rounded-[6px] border border-[#232327] bg-[#0D0D0F] p-3 text-[11px] text-slate-400">
          <b>{{ t('lan.firewall') }}:</b> {{ store.lan.firewall_hint }}
        </div>
      </div>
    </div>
  </div>
</template>
