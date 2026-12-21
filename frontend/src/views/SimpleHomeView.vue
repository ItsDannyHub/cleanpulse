<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { api } from '../api/client'
import { Activity, AlertTriangle, Globe, Power, Radar, Shield, Sparkles, X } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()

const showQuickStart = ref(false)
const testingSpeedo = ref(false)
const busyQuick = ref(false)

const isSpeedoUp = computed(() => Boolean(store.speedo?.connected))
const isCoreRunning = computed(() => Boolean(store.status?.core_running))
const isProbing = computed(() => Boolean(store.probeProgress))
const hasRoutes = computed(() => store.pool.length > 0)
const hasSources = computed(() => store.sources.length > 0)
const profile = computed(() => store.settings?.active_profile || 'ai-dev')

const activeData = computed(() => {
  const tag = store.status?.active_route
  const poolHit = tag ? store.pool.find((p) => p.tag === tag) : store.pool[0]
  if (isCoreRunning.value && poolHit) return poolHit
  if (isSpeedoUp.value && store.speedoLastProbe) return store.speedoLastProbe
  return poolHit || store.speedoLastProbe || null
})

const orbState = computed<'speedo' | 'probing' | 'connected' | 'idle'>(() => {
  if (isProbing.value) return 'probing'
  if (isCoreRunning.value) return 'connected'
  if (isSpeedoUp.value) return 'speedo'
  return 'idle'
})

const auraClass = computed(() => {
  switch (orbState.value) {
    case 'connected':
      return 'bg-[radial-gradient(circle,rgba(16,185,129,0.20)_0%,rgba(99,102,241,0.16)_38%,transparent_72%)]'
    case 'probing':
      return 'bg-[radial-gradient(circle,rgba(56,189,248,0.22)_0%,rgba(139,92,246,0.22)_38%,transparent_72%)]'
    case 'speedo':
      return 'bg-[radial-gradient(circle,rgba(245,158,11,0.16)_0%,rgba(99,102,241,0.12)_42%,transparent_72%)]'
    default:
      return 'bg-[radial-gradient(circle,rgba(139,92,246,0.20)_0%,rgba(99,102,241,0.12)_42%,transparent_72%)]'
  }
})

const ringAccent = computed(() => {
  switch (orbState.value) {
    case 'connected':
      return 'border-emerald-400/35 shadow-[0_0_55px_-12px_rgba(16,185,129,0.55),0_0_90px_-24px_rgba(99,102,241,0.45)]'
    case 'probing':
      return 'border-sky-400/40 shadow-[0_0_60px_-10px_rgba(56,189,248,0.5),0_0_100px_-24px_rgba(139,92,246,0.55)]'
    case 'speedo':
      return 'border-amber-400/35 shadow-[0_0_55px_-14px_rgba(245,158,11,0.42)]'
    default:
      return 'border-[#3F3F46] shadow-[0_0_50px_-16px_rgba(139,92,246,0.45)]'
  }
})

const orbLabel = computed(() => {
  if (isProbing.value) {
    return `${store.probeProgress.done}/${store.probeProgress.total}`
  }
  if (isCoreRunning.value) return t('simple.tapToStop')
  if (!hasRoutes.value) return t('simple.tapToQuickStart')
  return t('simple.tapToConnect')
})

const statusText = computed(() => {
  if (isProbing.value) return t('simple.searching')
  if (isCoreRunning.value) return t('simple.connected')
  if (isSpeedoUp.value) return t('simple.speedoYield')
  return t('simple.ready')
})

const services = computed(() => {
  const d = activeData.value
  return [
    { key: 'gemini', label: t('badges.gemini'), ok: d?.gemini_ok },
    { key: 'google', label: t('simple.googleShort'), ok: d?.google_clean },
    { key: 'youtube', label: t('badges.youtube'), ok: d?.youtube_ok },
    { key: 'telegram', label: t('badges.telegram'), ok: d?.telegram_ok },
    { key: 'github', label: t('badges.github'), ok: d?.github_ok },
  ]
})

async function onOrbClick() {
  if (isProbing.value) return
  try {
    if (isCoreRunning.value) {
      await api.coreStop()
      await store.refreshStatus()
      store.notify(t('topbar.stopped'))
    } else if (hasRoutes.value) {
      await api.coreStart('mixed')
      await store.refreshStatus()
      store.notify(t('topbar.running'))
    } else {
      showQuickStart.value = true
    }
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}

async function testSpeedo() {
  testingSpeedo.value = true
  try {
    await api.probeSpeedo()
    await store.refreshSpeedo()
    store.notify(t('speedo.probeTitle'))
  } catch (e: any) {
    store.notify(e.message, 'err')
  } finally {
    testingSpeedo.value = false
  }
}

async function startQuickWarp() {
  busyQuick.value = true
  try {
    await api.configureWarp({ enabled: true, mode: 'standard', country: 'US' })
    await store.refreshWarp()
    await store.refreshStatus()
    showQuickStart.value = false
    store.notify('WARP+ ready')
  } catch (e: any) {
    store.notify(e.message, 'warn')
  } finally {
    busyQuick.value = false
  }
}

async function addStarterFeeds() {
  busyQuick.value = true
  try {
    const starterUrls = [
      { name: 'Community Mix (epodonios)', url: 'https://raw.githubusercontent.com/epodonios/v2ray-configs/main/All_Configs_Sub.txt' },
      { name: 'Community Mix (barry-far)', url: 'https://raw.githubusercontent.com/barry-far/V2ray-Config/main/Sub1.txt' },
    ]
    for (const s of starterUrls) {
      const created = await api.createSource({ name: s.name, url: s.url, refresh_min: 120, fetch_via_proxy: false })
      try {
        await api.refreshSource(created.source.id)
      } catch {}
    }
    await store.refreshSources()
    await store.refreshStatus()
    showQuickStart.value = false
    if ((store.status?.node_count || 0) > 0) {
      await api.probeRun({ profile: store.settings?.active_profile, limit: 24 })
      store.notify(t('simple.searching'))
    } else {
      store.notify('Starter feeds added — refresh in Pro mode if GitHub is slow', 'warn')
    }
  } catch (e: any) {
    store.notify(e.message, 'err')
  } finally {
    busyQuick.value = false
  }
}

async function setProfile(next: 'ai-dev' | 'gaming') {
  try {
    await api.updateSettings({ active_profile: next })
    await store.refreshSettings()
  } catch (e: any) {
    store.notify(e.message, 'err')
  }
}
</script>

<template>
  <div class="relative flex min-h-[calc(100vh-84px)] flex-col items-center justify-center px-4 py-6">
    <!-- Ambient breathing aura centered behind the orb -->
    <div
      class="pointer-events-none absolute h-[480px] w-[480px] rounded-full blur-3xl animate-orb-breathe transition-all duration-700"
      :class="auraClass"
    ></div>

    <!-- Top Status Pill (Yield Amber pill when Speedo is active) -->
    <div class="relative z-10 mb-7 flex flex-wrap items-center justify-center gap-2">
      <div
        class="inline-flex items-center gap-2 rounded-full border px-3.5 py-1.5 text-xs font-medium -xl transition-colors"
        :class="
          orbState === 'speedo'
            ? 'border-amber-400/25 bg-[#D97706]/10 text-[#D97706]/95'
            : orbState === 'connected'
              ? 'border-emerald-400/25 bg-[#22C55E]/10 text-emerald-200'
              : orbState === 'probing'
                ? 'border-sky-400/25 bg-sky-500/10 text-sky-200'
                : 'border-white/[0.07] bg-[#0D0D0F] text-slate-300'
        "
      >
        <span
          class="h-1.5 w-1.5 rounded-full"
          :class="
            orbState === 'speedo'
              ? 'bg-amber-400'
              : orbState === 'connected'
                ? 'bg-[#22C55E] animate-pulse'
                : orbState === 'probing'
                  ? 'bg-sky-400 animate-ping'
                  : 'bg-violet-400/80'
          "
        ></span>
        <span>{{ statusText }}</span>
      </div>

      <button
        v-if="isSpeedoUp"
        @click="testSpeedo"
        :disabled="testingSpeedo"
        class="inline-flex items-center gap-1.5 rounded-full border border-white/[0.09] bg-white/[0.04] px-3 py-1.5 text-[11px] font-medium text-slate-200 -xl transition hover:border-amber-400/35 hover:bg-[#D97706]/10 disabled:opacity-50"
      >
        <Activity class="h-3.5 w-3.5 text-[#D97706]" :class="{ 'animate-pulse': testingSpeedo }" />
        <span>{{ testingSpeedo ? t('simple.testingSpeedo') : t('simple.testSpeedo') }}</span>
      </button>
    </div>

    <!-- Living Power / Status Orb -->
    <div class="relative z-10 flex h-56 w-56 items-center justify-center">
      <!-- Outer hairline rotating orbital ring -->
      <div
        class="pointer-events-none absolute inset-0 rounded-full border border-dashed border-white/[0.08]"
        :class="isProbing ? 'animate-orb-spin-fast border-sky-400/35' : 'animate-orb-spin'"
      >
        <span
          class="absolute -top-1 left-1/2 h-2 w-2 -translate-x-1/2 rounded-full"
          :class="
            orbState === 'connected'
              ? 'bg-[#22C55E] shadow-[0_0_12px_rgba(16,185,129,0.9)]'
              : orbState === 'probing'
                ? 'bg-sky-400 shadow-[0_0_12px_rgba(56,189,248,0.95)]'
                : orbState === 'speedo'
                  ? 'bg-amber-400 shadow-[0_0_10px_rgba(245,158,11,0.8)]'
                  : 'bg-violet-400 shadow-[0_0_10px_rgba(139,92,246,0.8)]'
          "
        ></span>
      </div>

      <!-- Inner reverse hairline ring -->
      <div class="pointer-events-none absolute inset-4 rounded-full border border-white/[0.05] animate-orb-spin-rev">
        <span class="absolute -bottom-0.5 left-1/2 h-1 w-1 -translate-x-1/2 rounded-full bg-indigo-400/70"></span>
      </div>

      <!-- Interactive center orb button -->
      <button
        @click="onOrbClick"
        class="group relative flex h-40 w-40 flex-col items-center justify-center gap-2 rounded-full border -2xl transition-all duration-300 hover:scale-[1.03] active:scale-[0.97]"
        :class="[ringAccent]"
        style="background: radial-gradient(circle at 32% 24%, rgba(255,255,255,0.08), rgba(14,15,22,0.86) 68%)"
      >
        <component
          :is="isProbing ? Radar : isCoreRunning ? Power : !hasRoutes ? Sparkles : Power"
          class="h-8 w-8 transition-transform duration-300 group-hover:scale-110"
          :class="
            orbState === 'connected'
              ? 'text-[#22C55E]'
              : orbState === 'probing'
                ? 'text-sky-300 animate-spin'
                : orbState === 'speedo'
                  ? 'text-[#D97706]'
                  : 'text-[#F4F4F5]'
          "
        />
        <span class="text-xs font-semibold tracking-wide text-slate-100" :class="{ 'num-ltr': isProbing }">
          {{ orbLabel }}
        </span>
      </button>
    </div>

    <!-- Single Clean Status Strip -->
    <div class="relative z-10 mt-7 flex flex-wrap items-center justify-center gap-6 rounded-[6px] glass px-6 py-3 text-xs">
      <div class="flex flex-col items-center gap-0.5">
        <span class="text-[10px] text-slate-500">{{ t('simple.ipLabel') }}</span>
        <span class="font-mono text-slate-200 num-ltr">
          {{ activeData?.egress_ip ? `${activeData.egress_ip}${activeData.country ? ' · ' + activeData.country : ''}` : '—' }}
        </span>
      </div>
      <div class="h-6 w-px bg-white/[0.06]"></div>
      <div class="flex flex-col items-center gap-0.5">
        <span class="text-[10px] text-slate-500">{{ t('simple.pingLabel') }}</span>
        <span class="font-mono text-[#F4F4F5] num-ltr">
          {{ activeData?.rtt_ms != null ? `${Math.round(activeData.rtt_ms)} ms` : '—' }}
        </span>
      </div>
      <div class="h-6 w-px bg-white/[0.06]"></div>
      <div class="flex flex-col items-center gap-0.5">
        <span class="text-[10px] text-slate-500">{{ t('simple.scoreLabel') }}</span>
        <span
          class="font-mono font-semibold num-ltr"
          :class="
            !activeData
              ? 'text-slate-400'
              : activeData.score >= 75
                ? 'text-[#22C55E]'
                : activeData.score >= 40
                  ? 'text-[#D97706]'
                  : 'text-rose-300'
          "
        >
          {{ activeData?.score != null ? `${Math.round(activeData.score)} / 100` : '—' }}
        </span>
      </div>
    </div>

    <!-- 5 Minimal Glowing Service Dots -->
    <div class="relative z-10 mt-4 flex flex-wrap items-center justify-center gap-2">
      <span
        v-for="s in services"
        :key="s.key"
        class="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] -md transition"
        :class="
          !activeData
            ? 'border-white/[0.05] bg-[#0D0D0F] text-slate-500'
            : s.ok
              ? 'border-emerald-400/20 bg-[#22C55E]/[0.06] text-emerald-200/90'
              : 'border-rose-400/15 bg-rose-500/[0.05] text-rose-300/75'
        "
      >
        <span
          class="h-1.5 w-1.5 rounded-full"
          :class="
            !activeData
              ? 'bg-slate-600'
              : s.ok
                ? 'bg-[#22C55E] shadow-[0_0_8px_rgba(16,185,129,0.85)]'
                : 'bg-rose-400/80'
          "
        ></span>
        {{ s.label }}
      </span>
    </div>

    <!-- Zero-config prominent Quick Free Start CTA -->
    <div v-if="!hasRoutes && !hasSources" class="relative z-10 mt-6 flex flex-col items-center gap-1.5">
      <button @click="showQuickStart = true" class="btn-primary rounded-full px-5 py-2.5 text-xs">
        <Sparkles class="h-3.5 w-3.5" />
        {{ t('simple.quickStartBtn') }}
      </button>
      <span class="text-[11px] text-slate-500">{{ t('simple.noConfigHint') }}</span>
    </div>

    <!-- Subtle Bottom Profile Switcher -->
    <div class="relative z-10 mt-6 flex items-center gap-1 rounded-full border border-[#232327] bg-[#0D0D0F] p-1 text-[11px] -lg">
      <button
        @click="setProfile('ai-dev')"
        class="rounded-full px-3 py-1 font-medium transition"
        :class="profile === 'ai-dev' ? 'bg-[#22C55E]/25 text-violet-200 shadow-inner' : 'text-slate-500 hover:text-slate-300'"
      >
        {{ t('topbar.aiDev') }}
      </button>
      <button
        @click="setProfile('gaming')"
        class="rounded-full px-3 py-1 font-medium transition"
        :class="profile === 'gaming' ? 'bg-[#22C55E]/25 text-[#F4F4F5] shadow-inner' : 'text-slate-500 hover:text-slate-300'"
      >
        {{ t('topbar.gaming') }}
      </button>
    </div>

    <!-- Quick Free Start Modal -->
    <transition name="fade-slide">
      <div
        v-if="showQuickStart"
        class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 -md"
        @click.self="showQuickStart = false"
      >
        <div class="glass-strong w-full max-w-md rounded-3xl p-6 space-y-4">
          <div class="flex items-center justify-between">
            <h3 class="text-sm font-semibold text-slate-100">{{ t('simple.quickStartTitle') }}</h3>
            <button @click="showQuickStart = false" class="rounded-lg p-1 text-slate-400 hover:bg-white/5 hover:text-slate-100">
              <X class="h-4 w-4" />
            </button>
          </div>

          <button
            @click="startQuickWarp"
            :disabled="busyQuick || isSpeedoUp"
            class="w-full rounded-[6px] border p-4 text-start transition"
            :class="
              isSpeedoUp
                ? 'border-amber-400/20 bg-amber-500/[0.06] opacity-75 cursor-not-allowed'
                : 'border-white/[0.08] bg-[#0D0D0F] hover:border-violet-400/40 hover:bg-[#22C55E]/[0.08]'
            "
          >
            <div class="flex items-center gap-2 text-sm font-medium text-slate-100">
              <Shield class="h-4 w-4 text-[#F4F4F5]" />
              {{ t('simple.quickWarp') }}
            </div>
            <p class="mt-1 text-xs text-slate-400">
              {{ isSpeedoUp ? t('simple.quickWarpBlocked') : t('simple.quickWarpDesc') }}
            </p>
          </button>

          <button
            @click="addStarterFeeds"
            :disabled="busyQuick"
            class="w-full rounded-[6px] border border-white/[0.08] bg-[#0D0D0F] p-4 text-start transition hover:border-indigo-400/40 hover:bg-[#22C55E]/[0.08] disabled:opacity-50"
          >
            <div class="flex items-center gap-2 text-sm font-medium text-slate-100">
              <Globe class="h-4 w-4 text-[#F4F4F5]" />
              {{ t('simple.quickStarterSubs') }}
            </div>
            <p class="mt-1 text-xs text-slate-400">{{ t('simple.quickStarterSubsDesc') }}</p>
          </button>

          <div class="flex items-start gap-2 rounded-[6px] border border-white/[0.05] bg-black/30 px-3 py-2 text-[11px] text-slate-400">
            <AlertTriangle class="h-3.5 w-3.5 shrink-0 text-[#D97706]/80 mt-0.5" />
            <span>{{ t('simple.quickDisclaimer') }}</span>
          </div>

          <button @click="showQuickStart = false; store.setProMode(true); store.activeTab = 'sources'" class="w-full text-center text-[11px] text-[#F4F4F5]/90 hover:text-violet-200">
            {{ t('simple.proOpenSources') }}
          </button>
        </div>
      </div>
    </transition>
  </div>
</template>
