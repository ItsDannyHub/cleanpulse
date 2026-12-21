<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import { AlertTriangle, Globe, Shield, X } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()
const busy = ref(false)
const isSpeedoUp = computed(() => Boolean(store.speedo?.connected))

async function startWarp() {
  busy.value = true
  try {
    await api.configureWarp({ enabled: true, mode: 'standard', country: 'US' })
    await store.refreshWarp()
    await store.refreshStatus()
    store.showQuickStart = false
    store.notify('WARP+ running')
  } catch (e: any) {
    store.notify(e.message, 'warn')
  } finally {
    busy.value = false
  }
}

async function addStarterFeeds() {
  busy.value = true
  try {
    const feeds = [
      { name: 'Community Mix (epodonios)', url: 'https://raw.githubusercontent.com/epodonios/v2ray-configs/main/All_Configs_Sub.txt' },
      { name: 'Community Mix (barry-far)', url: 'https://raw.githubusercontent.com/barry-far/V2ray-Config/main/Sub1.txt' },
    ]
    for (const s of feeds) {
      const created = await api.createSource({ name: s.name, url: s.url, refresh_min: 120, fetch_via_proxy: false })
      try { await api.refreshSource(created.source.id) } catch {}
    }
    await store.refreshSources()
    await store.refreshStatus()
    store.showQuickStart = false
    if ((store.status?.node_count || 0) > 0) {
      await api.probeRun({ profile: store.settings?.active_profile, limit: 24 })
      store.notify(t('simple.searching'))
    } else {
      store.notify('Starter feeds added — refresh in Pro if unreachable', 'warn')
    }
  } catch (e: any) {
    store.notify(e.message, 'err')
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div
    v-if="store.showQuickStart"
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
    @click.self="store.showQuickStart = false"
  >
    <div class="w-full max-w-md rounded-[6px] border border-[#232327] bg-[#111113] p-5 space-y-3">
      <div class="flex items-center justify-between border-b border-[#232327] pb-2.5">
        <h3 class="text-xs font-semibold text-[#F4F4F5]">{{ t('simple.quickStartTitle') }}</h3>
        <button @click="store.showQuickStart = false" class="rounded-[4px] p-1 text-[#71717A] hover:bg-[#18181B] hover:text-[#F4F4F5]">
          <X class="h-3.5 w-3.5" />
        </button>
      </div>

      <button
        @click="startWarp"
        :disabled="busy || isSpeedoUp"
        class="w-full rounded-[4px] border p-3 text-start transition-colors"
        :class="
          isSpeedoUp
            ? 'border-[#D97706]/30 bg-[#D97706]/[0.06] opacity-80 cursor-not-allowed'
            : 'border-[#232327] bg-[#0D0D0F] hover:border-[#52525B]'
        "
      >
        <div class="flex items-center gap-2 text-xs font-medium text-[#F4F4F5]">
          <Shield class="h-3.5 w-3.5 text-[#A1A1AA]" />
          {{ t('simple.quickWarp') }}
        </div>
        <p class="mt-1 text-[11px] text-[#71717A]">
          {{ isSpeedoUp ? t('simple.quickWarpBlocked') : t('simple.quickWarpDesc') }}
        </p>
      </button>

      <button
        @click="addStarterFeeds"
        :disabled="busy"
        class="w-full rounded-[4px] border border-[#232327] bg-[#0D0D0F] p-3 text-start transition-colors hover:border-[#52525B] disabled:opacity-40"
      >
        <div class="flex items-center gap-2 text-xs font-medium text-[#F4F4F5]">
          <Globe class="h-3.5 w-3.5 text-[#A1A1AA]" />
          {{ t('simple.quickStarterSubs') }}
        </div>
        <p class="mt-1 text-[11px] text-[#71717A]">{{ t('simple.quickStarterSubsDesc') }}</p>
      </button>

      <div class="flex items-start gap-2 rounded-[4px] border border-[#232327] bg-[#0A0A0B] px-2.5 py-2 text-[11px] text-[#71717A]">
        <AlertTriangle class="h-3.5 w-3.5 shrink-0 text-[#D97706] mt-0.5" />
        <span>{{ t('simple.quickDisclaimer') }}</span>
      </div>

      <button
        @click="store.showQuickStart = false; store.setWindowMode('pro'); store.activeTab = 'sources'"
        class="w-full pt-1 text-center text-[11px] text-[#A1A1AA] hover:text-[#F4F4F5]"
      >
        {{ t('simple.proOpenSources') }}
      </button>
    </div>
  </div>
</template>
