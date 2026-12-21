<script setup lang="ts">
import ActiveRouteCard from '../components/ActiveRouteCard.vue'
import LiveTelemetryGraph from '../components/LiveTelemetryGraph.vue'
import RouteBenchmarkBars from '../components/RouteBenchmarkBars.vue'
import { useAppStore } from '../stores/app'
import { useI18n } from 'vue-i18n'

const store = useAppStore()
const { t } = useI18n()
</script>

<template>
  <div class="space-y-5">
    <ActiveRouteCard />

    <div class="grid gap-5 lg:grid-cols-3">
      <div class="lg:col-span-2">
        <LiveTelemetryGraph />
      </div>
      <div class="card p-5 flex flex-col justify-between gap-3">
        <div>
          <h3 class="text-sm font-semibold text-slate-200 mb-3">{{ t('dashboard.engineMode') }}</h3>
          <div class="space-y-2 text-xs">
            <div class="flex justify-between rounded-lg bg-[#0D0D0F] px-3 py-2">
              <span class="text-slate-400">{{ t('dashboard.nodes') }}</span>
              <span class="font-mono text-slate-100">{{ store.status?.node_count ?? 0 }}</span>
            </div>
            <div class="flex justify-between rounded-lg bg-[#0D0D0F] px-3 py-2">
              <span class="text-slate-400">{{ t('dashboard.speedoLabel') }}</span>
              <span :class="store.speedo?.connected ? 'text-[#22C55E]' : 'text-slate-400'">
                {{ store.speedo?.connected ? t('dashboard.connected') : t('dashboard.disconnected') }}
              </span>
            </div>
            <div class="flex justify-between rounded-lg bg-[#0D0D0F] px-3 py-2">
              <span class="text-slate-400">{{ t('dashboard.warpLabel') }}</span>
              <span :class="store.warp?.running ? 'text-[#22C55E]' : 'text-slate-400'">
                {{ store.warp?.running ? `${store.warp.mode} (${store.warp.country})` : t('dashboard.off') }}
              </span>
            </div>
            <div class="flex justify-between rounded-lg bg-[#0D0D0F] px-3 py-2">
              <span class="text-slate-400">{{ t('dashboard.lanLabel') }}</span>
              <span :class="store.lan?.enabled ? 'text-[#22C55E]' : 'text-slate-400'" dir="ltr">
                {{ store.lan?.enabled ? `${store.lan.bind_addr}:${store.lan.port}` : t('dashboard.off') }}
              </span>
            </div>
            <div class="flex justify-between rounded-lg bg-[#0D0D0F] px-3 py-2">
              <span class="text-slate-400">{{ t('dashboard.profileLabel') }}</span>
              <span class="text-[#F4F4F5]">
                {{ (store.settings?.active_profile || 'ai-dev') === 'gaming' ? t('topbar.gaming') : t('topbar.aiDev') }}
              </span>
            </div>
          </div>
        </div>
        <button @click="store.activeTab = 'sources'" class="btn-secondary w-full text-xs">
          {{ t('sources.probeNow') }}
        </button>
      </div>
    </div>

    <RouteBenchmarkBars />
  </div>
</template>
