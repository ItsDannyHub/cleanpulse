<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import { nativeBridge } from '../api/native'
import InlineSparkline from '../components/InlineSparkline.vue'
import { Activity, Maximize2, Pin } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()
const testing = ref(false)

const isSpeedoUp = computed(() => Boolean(store.speedo?.connected))
const isCoreRunning = computed(() => Boolean(store.status?.core_running))
const profile = computed(() => store.settings?.active_profile || 'ai-dev')
const mixedPort = computed(() => store.settings?.mixed_port || 10818)

const activeData = computed(() => {
  const tag = store.status?.active_route
  const poolHit = tag ? store.pool.find((p) => p.tag === tag) : store.pool[0]
  if (isCoreRunning.value && poolHit) return poolHit
  if (isSpeedoUp.value && store.speedoLastProbe) return store.speedoLastProbe
  return poolHit || store.speedoLastProbe || null
})

const latestTel = computed(() => store.telemetry[store.telemetry.length - 1] || null)
const pingText = computed(() => {
  const rtt = latestTel.value?.rttMs ?? activeData.value?.rtt_ms
  return rtt != null ? `${Math.round(rtt)} ms` : '— ms'
})

const badgeText = computed(() => {
  const sc = activeData.value?.score != null ? ` · ${Math.round(activeData.value.score)}` : ''
  if (isCoreRunning.value) return `Core${sc}`
  if (isSpeedoUp.value) return `Speedo${sc}`
  return t('linear.standby')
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

function onDrag(e: MouseEvent) {
  if (e.button !== 0) return
  if ((e.target as HTMLElement).closest('button')) return
  nativeBridge.dragWindow()
}

async function runQuickTest() {
  testing.value = true
  try {
    if (isSpeedoUp.value && !isCoreRunning.value) {
      await api.probeSpeedo()
      await store.refreshSpeedo()
    } else if ((store.status?.node_count || 0) > 0) {
      await api.probeRun({ profile: profile.value, limit: 8 })
    }
  } catch (e: any) {
    store.notify(e.message, 'err')
  } finally {
    testing.value = false
  }
}
</script>

<template>
  <div class="flex h-full min-h-[88px] max-h-[96px] w-full flex-col overflow-hidden border border-[#232327] bg-[#0A0A0B] text-[#F4F4F5]">
    <!-- Top Draggable Row (~54px) -->
    <div
      @mousedown="onDrag"
      class="drag-region flex h-[54px] shrink-0 items-center justify-between gap-2 px-2.5"
    >
      <div class="flex min-w-0 items-center gap-2">
        <Activity class="h-4 w-4 shrink-0 text-[#22C55E]" />
        <span class="text-[12px] font-semibold shrink-0">{{ t('app.name') }}</span>

        <span
          class="inline-flex shrink-0 items-center gap-1.5 rounded-[4px] border px-1.5 py-0.5 text-[11px] font-medium font-mono num-ltr"
          :class="
            isCoreRunning
              ? 'border-[#22C55E]/35 bg-[#22C55E]/10 text-[#22C55E]'
              : isSpeedoUp
                ? 'border-[#D97706]/35 bg-[#D97706]/10 text-[#D97706]'
                : 'border-[#232327] bg-[#111113] text-[#71717A]'
          "
        >
          <span class="h-1.5 w-1.5 rounded-full" :class="isCoreRunning ? 'bg-[#22C55E]' : isSpeedoUp ? 'bg-[#D97706]' : 'bg-[#52525B]'"></span>
          {{ badgeText }}
        </span>

        <span class="truncate font-mono text-[11px] text-[#F4F4F5] num-ltr">
          {{ activeData?.egress_ip || '—' }}
          <span v-if="activeData?.country" class="ms-1 text-[#71717A]">{{ activeData.country }}</span>
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <InlineSparkline />
        <span class="w-[50px] text-end font-mono text-[11px] text-[#A1A1AA] num-ltr">{{ pingText }}</span>

        <button
          @click="runQuickTest"
          :disabled="testing"
          class="rounded-[4px] border border-[#232327] bg-[#111113] px-2 py-1 text-[11px] font-medium text-[#F4F4F5] hover:border-[#3F3F46] disabled:opacity-40"
        >
          {{ testing ? '...' : t('linear.test') }}
        </button>

        <button
          @click="store.toggleAlwaysOnTop()"
          :title="t('linear.pin')"
          class="inline-flex h-[26px] w-[26px] items-center justify-center rounded-[4px] border transition-colors"
          :class="
            store.alwaysOnTop
              ? 'border-[#22C55E]/50 bg-[#22C55E]/15 text-[#22C55E]'
              : 'border-[#232327] bg-[#111113] text-[#71717A] hover:text-[#F4F4F5]'
          "
        >
          <Pin class="h-3.5 w-3.5" />
        </button>

        <button
          @click="store.setWindowMode('expanded')"
          :title="t('linear.expand')"
          class="inline-flex h-[26px] w-[26px] items-center justify-center rounded-[4px] border border-[#232327] bg-[#111113] text-[#71717A] hover:border-[#3F3F46] hover:text-[#F4F4F5]"
        >
          <Maximize2 class="h-3 w-3" />
        </button>

        <button
          @click="store.setWindowMode('pro')"
          class="rounded-[4px] border border-[#232327] bg-[#111113] px-2 py-1 text-[11px] font-medium text-[#A1A1AA] hover:border-[#3F3F46] hover:text-[#F4F4F5]"
        >
          {{ t('simple.proMode') }}
        </button>
      </div>
    </div>

    <!-- Lower Slim Strip (~40px) -->
    <div class="flex flex-1 shrink-0 items-center justify-between gap-2 border-t border-[#232327] bg-[#0D0D0F] px-2.5 text-[11px]">
      <div class="flex items-center gap-3">
        <span v-for="s in services" :key="s.key" class="inline-flex items-center gap-1.5 text-[#A1A1AA]">
          <span class="h-1.5 w-1.5 rounded-full" :class="!activeData ? 'bg-[#52525B]' : s.ok ? 'bg-[#22C55E]' : 'bg-[#EF4444]'"></span>
          {{ s.label }}
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-2.5">
        <span class="rounded-[4px] border border-[#232327] bg-[#111113] px-2 py-0.5 text-[10px] font-medium text-[#A1A1AA]">
          {{ profile === 'gaming' ? t('topbar.gaming') : t('topbar.aiDev') }}
        </span>
        <span class="font-mono text-[11px] text-[#71717A] num-ltr">{{ mixedPort }}</span>
      </div>
    </div>
  </div>
</template>
