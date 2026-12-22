<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { applyLocale } from '../i18n'
import { api } from '../api/client'
import { nativeBridge } from '../api/native'
import LiveTelemetryGraph from '../components/LiveTelemetryGraph.vue'
import { Activity, Minimize2, Minus, Square, X } from 'lucide-vue-next'

const store = useAppStore()
const { t, locale } = useI18n()
const testing = ref(false)

const isSpeedoUp = computed(() => Boolean(store.speedo?.connected))
const isCoreRunning = computed(() => Boolean(store.status?.core_running))
const profile = computed(() => store.settings?.active_profile || 'ai-dev')
const mixedPort = computed(() => store.settings?.mixed_port || 10818)
const warpPort = computed(() => store.settings?.warp_plus_port || 10828)

const activeData = computed(() => {
  const tag = store.status?.active_route
  const poolHit = tag ? store.pool.find((p) => p.tag === tag) : store.pool[0]
  if (isCoreRunning.value && poolHit) return poolHit
  if (isSpeedoUp.value && store.speedoLastProbe) return store.speedoLastProbe
  return poolHit || store.speedoLastProbe || null
})

const latestTel = computed(() => store.telemetry[store.telemetry.length - 1] || null)
const displayPing = computed(() => {
  const rtt = latestTel.value?.rttMs ?? activeData.value?.rtt_ms
  return rtt != null ? `${Math.round(rtt)} ms` : '—'
})

const services = computed(() => {
  const d = activeData.value
  return [
    { key: 'gemini', label: t('badges.gemini'), ok: d?.gemini_ok },
    { key: 'google', label: t('linear.googleShort'), ok: d?.google_clean },
    { key: 'youtube', label: t('badges.youtube'), ok: d?.youtube_ok },
    { key: 'telegram', label: t('badges.telegram'), ok: d?.telegram_ok },
    { key: 'github', label: t('badges.github'), ok: d?.github_ok },
  ]
})

function onHeaderMouseDown(e: MouseEvent) {
  if (e.button !== 0) return
  if ((e.target as HTMLElement).closest('button')) return
  nativeBridge.dragWindow()
}

async function setProfile(next: 'ai-dev' | 'gaming') {
  try {
    await api.updateSettings({ active_profile: next })
    await store.refreshSettings()
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function testIp() {
  testing.value = true
  try {
    if (isSpeedoUp.value && !isCoreRunning.value) {
      await api.probeSpeedo()
      await store.refreshSpeedo()
      store.notify(t('speedo.probeTitle'))
    } else if ((store.status?.node_count || 0) > 0) {
      await api.probeRun({ profile: profile.value, limit: 12 })
      store.notify(t('simple.searching'))
    } else {
      store.showQuickStart = true
    }
  } catch (e: any) {
    store.notify(e.message, 'err')
  } finally {
    testing.value = false
  }
}

function toggleLang() {
  applyLocale(locale.value === 'en' ? 'fa' : 'en')
}
</script>

<template>
  <div class="flex min-h-screen flex-col bg-[#0A0A0B] text-[#F4F4F5]">
    <!-- Slim Draggable Title Header (40px) -->
    <header
      @mousedown="onHeaderMouseDown"
      class="drag-region sticky top-0 z-30 flex h-[40px] shrink-0 items-center justify-between gap-2 border-b border-[#232327] bg-[#0A0A0B] px-3"
    >
      <!-- Left: Brand + Status Badge -->
      <div class="flex items-center gap-2">
        <Activity class="h-4 w-4 text-[#22C55E]" />
        <span class="text-[12px] font-semibold tracking-tight">{{ t('app.name') }}</span>
        <span
          class="inline-flex items-center gap-1.5 rounded-[4px] border px-2 py-0.5 text-[10px] font-medium"
          :class="
            isCoreRunning
              ? 'border-[#22C55E]/35 bg-[#22C55E]/10 text-[#22C55E]'
              : isSpeedoUp
                ? 'border-[#D97706]/35 bg-[#D97706]/10 text-[#D97706]'
                : 'border-[#232327] bg-[#111113] text-[#71717A]'
          "
        >
          <span
            class="h-1.5 w-1.5 rounded-full"
            :class="isCoreRunning ? 'bg-[#22C55E]' : isSpeedoUp ? 'bg-[#D97706]' : 'bg-[#52525B]'"
          ></span>
          {{ isCoreRunning ? t('linear.coreActive') : isSpeedoUp ? t('linear.speedoActive') : t('linear.standby') }}
        </span>
      </div>

      <!-- Center: Segmented Profile Toggle -->
      <div class="hidden sm:inline-flex rounded-[4px] border border-[#232327] bg-[#111113] p-0.5 text-[11px]">
        <button
          @click="setProfile('ai-dev')"
          class="rounded-[3px] px-2.5 py-0.5 font-medium transition-colors"
          :class="profile === 'ai-dev' ? 'bg-[#232327] text-[#F4F4F5]' : 'text-[#71717A] hover:text-[#F4F4F5]'"
        >
          {{ t('topbar.aiDev') }}
        </button>
        <button
          @click="setProfile('gaming')"
          class="rounded-[3px] px-2.5 py-0.5 font-medium transition-colors"
          :class="profile === 'gaming' ? 'bg-[#232327] text-[#F4F4F5]' : 'text-[#71717A] hover:text-[#F4F4F5]'"
        >
          {{ t('topbar.gaming') }}
        </button>
      </div>

      <!-- Right: Pro, Lang, Collapse, Window Controls -->
      <div class="flex items-center gap-1">
        <button
          @click="store.setWindowMode('pro')"
          class="rounded-[4px] border border-[#232327] bg-[#111113] px-2 py-0.5 text-[11px] font-medium text-[#A1A1AA] hover:border-[#3F3F46] hover:text-[#F4F4F5]"
        >
          {{ t('simple.proMode') }}
        </button>
        <button
          @click="toggleLang"
          class="rounded-[4px] border border-[#232327] bg-[#111113] px-2 py-0.5 text-[11px] font-medium text-[#A1A1AA] hover:border-[#3F3F46] hover:text-[#F4F4F5]"
        >
          {{ locale === 'en' ? 'FA' : 'EN' }}
        </button>
        <button
          @click="store.setWindowMode('slim')"
          :title="t('linear.collapse')"
          class="inline-flex h-6 w-6 items-center justify-center rounded-[4px] border border-[#232327] bg-[#111113] text-[#71717A] hover:border-[#3F3F46] hover:text-[#F4F4F5]"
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

    <!-- Main Body (compact, zero clutter, fits ~920x560 cleanly) -->
    <main class="mx-auto flex w-full max-w-[920px] flex-1 flex-col gap-3 p-3.5">
      <!-- 1. Wide Flat Summary Panel -->
      <section class="flex flex-wrap items-center justify-between gap-4 rounded-[6px] border border-[#232327] bg-[#111113] px-4 py-3">
        <div class="flex flex-wrap items-center gap-6">
          <div>
            <div class="text-[10px] text-[#71717A]">{{ t('linear.ipAddress') }}</div>
            <div class="mt-0.5 font-mono text-[13px] font-medium text-[#F4F4F5] num-ltr">
              {{ activeData?.egress_ip || '—' }}
            </div>
          </div>
          <div>
            <div class="text-[10px] text-[#71717A]">{{ t('linear.country') }}</div>
            <div class="mt-0.5 font-mono text-[13px] font-medium text-[#F4F4F5] num-ltr">
              {{ activeData?.country || '—' }}
            </div>
          </div>
          <div>
            <div class="text-[10px] text-[#71717A]">{{ t('linear.score') }}</div>
            <div
              class="mt-0.5 font-mono text-[13px] font-semibold num-ltr"
              :class="
                !activeData
                  ? 'text-[#71717A]'
                  : activeData.score >= 75
                    ? 'text-[#22C55E]'
                    : activeData.score >= 40
                      ? 'text-[#D97706]'
                      : 'text-[#EF4444]'
              "
            >
              {{ activeData?.score != null ? `${Math.round(activeData.score)} / 100` : '—' }}
            </div>
          </div>
          <div>
            <div class="text-[10px] text-[#71717A]">{{ t('linear.ping') }}</div>
            <div class="mt-0.5 font-mono text-[13px] font-medium text-[#F4F4F5] num-ltr">
              {{ displayPing }}
            </div>
          </div>
          <div>
            <div class="text-[10px] text-[#71717A]">{{ t('linear.mixedPort') }}</div>
            <div class="mt-0.5 font-mono text-[13px] font-medium text-[#A1A1AA] num-ltr">
              {{ mixedPort }}
            </div>
          </div>
        </div>

        <div class="flex items-center gap-2">
          <button @click="testIp" :disabled="testing" class="btn-secondary">
            {{ testing ? t('linear.testing') : t('linear.testIp') }}
          </button>
          <button @click="store.showQuickStart = true" class="btn-primary">
            {{ t('linear.quickStart') }}
          </button>
        </div>
      </section>

      <!-- 2. Live Telemetry Graph Panel -->
      <LiveTelemetryGraph />

      <!-- 3. 5-Column Horizontal Flat Service Strip -->
      <section class="grid grid-cols-5 overflow-hidden rounded-[6px] border border-[#232327] bg-[#111113] divide-x divide-[#232327] rtl:divide-x-reverse">
        <div
          v-for="s in services"
          :key="s.key"
          class="flex items-center justify-between px-3 py-2 text-[11px]"
        >
          <div class="flex items-center gap-2">
            <span
              class="h-1.5 w-1.5 rounded-full"
              :class="!activeData ? 'bg-[#52525B]' : s.ok ? 'bg-[#22C55E]' : 'bg-[#EF4444]'"
            ></span>
            <span class="text-[#F4F4F5] font-medium">{{ s.label }}</span>
          </div>
          <span
            class="font-mono text-[10px] font-medium num-ltr"
            :class="!activeData ? 'text-[#52525B]' : s.ok ? 'text-[#22C55E]' : 'text-[#EF4444]'"
          >
            {{ !activeData ? '—' : s.ok ? t('linear.ok') : t('linear.fail') }}
          </span>
        </div>
      </section>

      <!-- 4. Compact 3-Row Engine Status Table -->
      <section class="overflow-hidden rounded-[6px] border border-[#232327] bg-[#111113]">
        <table class="w-full text-start text-[12px]">
          <thead class="border-b border-[#232327] bg-[#0D0D0F] text-[10px] text-[#71717A]">
            <tr>
              <th class="px-3.5 py-2 text-start font-medium">{{ t('linear.service') }}</th>
              <th class="px-3.5 py-2 text-start font-medium">{{ t('linear.status') }}</th>
              <th class="px-3.5 py-2 text-end font-medium">{{ t('linear.addressPort') }}</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-[#232327]">
            <tr>
              <td class="px-3.5 py-2 font-medium text-[#F4F4F5]">{{ store.speedo?.active_adapter || 'Speedo Scorpion' }}</td>
              <td class="px-3.5 py-2">
                <span class="inline-flex items-center gap-1.5 text-[11px]" :class="isSpeedoUp ? 'text-[#D97706]' : 'text-[#52525B]'">
                  <span class="h-1.5 w-1.5 rounded-full" :class="isSpeedoUp ? 'bg-[#D97706]' : 'bg-[#52525B]'"></span>
                  {{ isSpeedoUp ? t('linear.active') : t('linear.disconnected') }}
                </span>
              </td>
              <td class="px-3.5 py-2 text-end font-mono text-[11px] text-[#A1A1AA] num-ltr">
                {{ store.speedo?.adapter_ip || 'sing-tun' }}
              </td>
            </tr>
            <tr>
              <td class="px-3.5 py-2 font-medium text-[#F4F4F5]">WARP+</td>
              <td class="px-3.5 py-2">
                <span class="inline-flex items-center gap-1.5 text-[11px]" :class="store.warp?.running ? 'text-[#22C55E]' : 'text-[#52525B]'">
                  <span class="h-1.5 w-1.5 rounded-full" :class="store.warp?.running ? 'bg-[#22C55E]' : 'bg-[#52525B]'"></span>
                  {{ store.warp?.running ? t('linear.running') : t('linear.standby') }}
                </span>
              </td>
              <td class="px-3.5 py-2 text-end font-mono text-[11px] text-[#A1A1AA] num-ltr">
                127.0.0.1:{{ warpPort }}
              </td>
            </tr>
            <tr>
              <td class="px-3.5 py-2 font-medium text-[#F4F4F5]">sing-box</td>
              <td class="px-3.5 py-2">
                <span class="inline-flex items-center gap-1.5 text-[11px]" :class="isCoreRunning ? 'text-[#22C55E]' : 'text-[#52525B]'">
                  <span class="h-1.5 w-1.5 rounded-full" :class="isCoreRunning ? 'bg-[#22C55E]' : 'bg-[#52525B]'"></span>
                  {{ isCoreRunning ? t('linear.running') : t('linear.standby') }}
                </span>
              </td>
              <td class="px-3.5 py-2 text-end font-mono text-[11px] text-[#A1A1AA] num-ltr">
                127.0.0.1:{{ mixedPort }}
              </td>
            </tr>
          </tbody>
        </table>
      </section>
    </main>
  </div>
</template>
