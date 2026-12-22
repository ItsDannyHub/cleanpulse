<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from './stores/app'
import { applyLocale } from './i18n'
import { api } from './api/client'
import { nativeBridge } from './api/native'
import ExpandedView from './views/ExpandedView.vue'
import SlimWidgetView from './views/SlimWidgetView.vue'
import QuickStartModal from './components/QuickStartModal.vue'
import LogDrawer from './components/LogDrawer.vue'
import DashboardView from './views/DashboardView.vue'
import SourcesView from './views/SourcesView.vue'
import SpeedoView from './views/SpeedoView.vue'
import WindscribeView from './views/WindscribeView.vue'
import RoutingView from './views/RoutingView.vue'
import LanView from './views/LanView.vue'
import SettingsView from './views/SettingsView.vue'
import {
  Activity,
  Compass,
  LayoutDashboard,
  Minimize2,
  Minus,
  Play,
  Radar,
  RefreshCw,
  Settings,
  Shield,
  ShieldCheck,
  Square,
  Terminal,
  Wifi,
  X,
} from 'lucide-vue-next'

const store = useAppStore()
const { t, locale } = useI18n()

const running = computed(() => Boolean(store.status?.core_running))

const tabs = [
  { id: 'dashboard', icon: LayoutDashboard },
  { id: 'sources', icon: Radar },
  { id: 'speedo', icon: ShieldCheck },
  { id: 'windscribe', icon: Shield },
  { id: 'routing', icon: Compass },
  { id: 'lan', icon: Wifi },
  { id: 'settings', icon: Settings },
] as const

function onProDrag(e: MouseEvent) {
  if (e.button !== 0) return
  if ((e.target as HTMLElement).closest('button')) return
  nativeBridge.dragWindow()
}

function toggleLang() {
  applyLocale(locale.value === 'en' ? 'fa' : 'en')
}

async function toggleCore() {
  try {
    if (running.value) {
      await api.coreStop()
      store.notify(t('topbar.stopped'))
    } else {
      await api.coreStart('mixed')
      store.notify(t('topbar.running'))
    }
    await store.refreshStatus()
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function doFailover() {
  try {
    const r = await api.coreFailover('manual')
    store.notify(`${r.previous_tag} → ${r.new_tag}`)
    await store.refreshStatus()
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

onMounted(() => {
  store.bootstrap()
})
</script>

<template>
  <div :class="store.windowMode === 'slim' ? 'h-screen overflow-hidden bg-[#0A0A0B] text-[#F4F4F5]' : 'min-h-screen bg-[#0A0A0B] text-[#F4F4F5]'">
    <!-- Slim Widget Mode (~780x96) -->
    <SlimWidgetView v-if="store.windowMode === 'slim'" />

    <!-- Expanded Window Mode (~920x560) -->
    <ExpandedView v-else-if="store.windowMode === 'expanded'" />

    <!-- Pro Mode (~1040x680) -->
    <div v-else class="flex min-h-screen flex-col bg-[#0A0A0B]">
      <header
        @mousedown="onProDrag"
        class="drag-region sticky top-0 z-30 flex h-[40px] shrink-0 items-center justify-between border-b border-[#232327] bg-[#0A0A0B] px-3"
      >
        <div class="flex items-center gap-2">
          <Activity class="h-4 w-4 text-[#22C55E]" />
          <span class="text-[12px] font-semibold">{{ t('app.name') }}</span>
          <span class="rounded-[4px] border border-[#232327] bg-[#111113] px-1.5 py-0.5 text-[10px] text-[#A1A1AA]">
            {{ t('simple.proMode') }}
          </span>
        </div>

        <div class="flex items-center gap-1">
          <button
            @click="store.setWindowMode('expanded')"
            class="rounded-[4px] border border-[#232327] bg-[#111113] px-2 py-0.5 text-[11px] text-[#A1A1AA] hover:border-[#3F3F46] hover:text-[#F4F4F5]"
          >
            {{ t('simple.simpleMode') }}
          </button>
          <button
            @click="toggleLang"
            class="rounded-[4px] border border-[#232327] bg-[#111113] px-2 py-0.5 text-[11px] text-[#A1A1AA] hover:border-[#3F3F46] hover:text-[#F4F4F5]"
          >
            {{ locale === 'en' ? 'FA' : 'EN' }}
          </button>
          <button
            @click="store.setWindowMode('slim')"
            :title="t('linear.collapse')"
            class="inline-flex h-6 w-6 items-center justify-center rounded-[4px] border border-[#232327] bg-[#111113] text-[#71717A] hover:text-[#F4F4F5]"
          >
            <Minimize2 class="h-3 w-3" />
          </button>
          <div class="mx-0.5 h-3.5 w-px bg-[#232327]"></div>
          <button @click="nativeBridge.minimize()" class="inline-flex h-6 w-6 items-center justify-center rounded-[4px] text-[#71717A] hover:bg-[#18181B] hover:text-[#F4F4F5]">
            <Minus class="h-3 w-3" />
          </button>
          <button @click="nativeBridge.toggleMaximize()" class="inline-flex h-6 w-6 items-center justify-center rounded-[4px] text-[#71717A] hover:bg-[#18181B] hover:text-[#F4F4F5]">
            <Square class="h-2.5 w-2.5" />
          </button>
          <button @click="nativeBridge.hideToTray()" class="inline-flex h-6 w-6 items-center justify-center rounded-[4px] text-[#71717A] hover:bg-[#EF4444]/15 hover:text-[#EF4444]">
            <X class="h-3 w-3" />
          </button>
        </div>
      </header>

      <div class="flex flex-1 flex-col md:flex-row">
        <!-- Hairline Pro Sidebar -->
        <aside class="flex shrink-0 flex-row gap-1 overflow-x-auto border-b border-[#232327] bg-[#0D0D0F] p-2 md:w-[196px] md:flex-col md:border-b-0 md:border-e">
          <button
            v-for="tab in tabs"
            :key="tab.id"
            @click="store.activeTab = tab.id"
            class="inline-flex shrink-0 items-center gap-2 rounded-[4px] border px-2.5 py-1.5 text-[12px] transition-colors"
            :class="
              store.activeTab === tab.id
                ? 'border-[#232327] bg-[#18181B] text-[#F4F4F5] font-medium'
                : 'border-transparent text-[#71717A] hover:bg-[#111113] hover:text-[#F4F4F5]'
            "
          >
            <component :is="tab.icon" class="h-3.5 w-3.5" />
            <span>{{ t(`nav.${tab.id}`) }}</span>
          </button>

          <div class="my-1.5 hidden h-px bg-[#232327] md:block"></div>

          <button @click="toggleCore" class="btn-secondary justify-start text-[11px] shrink-0">
            <component :is="running ? Square : Play" class="h-3 w-3" :class="running ? 'text-[#EF4444]' : 'text-[#22C55E]'" />
            {{ running ? t('topbar.stop') : t('topbar.start') }}
          </button>

          <button v-if="running" @click="doFailover" class="btn-secondary justify-start text-[11px] shrink-0">
            <RefreshCw class="h-3 w-3" />
            {{ t('topbar.failover') }}
          </button>

          <button @click="store.logDrawerOpen = !store.logDrawerOpen" class="btn-secondary justify-start text-[11px] shrink-0">
            <Terminal class="h-3 w-3" />
            {{ t('topbar.logs') }}
          </button>
        </aside>

        <main class="min-w-0 flex-1 p-4" :class="store.logDrawerOpen ? 'pb-60' : 'pb-8'">
          <DashboardView v-if="store.activeTab === 'dashboard'" />
          <SourcesView v-else-if="store.activeTab === 'sources'" />
          <SpeedoView v-else-if="store.activeTab === 'speedo'" />
          <WindscribeView v-else-if="store.activeTab === 'windscribe'" />
          <RoutingView v-else-if="store.activeTab === 'routing'" />
          <LanView v-else-if="store.activeTab === 'lan'" />
          <SettingsView v-else-if="store.activeTab === 'settings'" />
        </main>
      </div>
    </div>

    <!-- Shared Flat Quick Start Modal -->
    <QuickStartModal />

    <!-- Flat Toast (hidden in tiny Slim mode) -->
    <div
      v-if="store.toast && store.windowMode !== 'slim'"
      class="fixed bottom-4 end-4 z-50 rounded-[4px] border px-3 py-2 text-[11px] font-medium"
      :class="
        store.toast.type === 'err'
          ? 'border-[#EF4444]/40 bg-[#111113] text-[#EF4444]'
          : store.toast.type === 'warn'
            ? 'border-[#D97706]/40 bg-[#111113] text-[#D97706]'
            : 'border-[#22C55E]/40 bg-[#111113] text-[#22C55E]'
      "
    >
      {{ store.toast.message }}
    </div>

    <LogDrawer v-if="store.windowMode === 'pro'" />
  </div>
</template>
