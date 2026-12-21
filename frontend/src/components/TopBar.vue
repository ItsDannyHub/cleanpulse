<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { applyLocale } from '../i18n'
import { Activity, Languages, ShieldCheck, SlidersHorizontal, Sparkles } from 'lucide-vue-next'

const store = useAppStore()
const { t, locale } = useI18n()

function toggleLang() {
  applyLocale(locale.value === 'en' ? 'fa' : 'en')
}
</script>

<template>
  <header class="sticky top-0 z-30 border-b border-white/[0.05] bg-[#050508]/75 -xl">
    <div class="mx-auto flex max-w-6xl items-center justify-between gap-3 px-4 py-3">
      <!-- Brand -->
      <div class="flex items-center gap-2.5">
        <div
          class="flex h-8 w-8 items-center justify-center rounded-[6px] border border-violet-400/30 text-[#F4F4F5]"
          style="background: linear-gradient(135deg, rgba(99,102,241,0.22), rgba(139,92,246,0.14))"
        >
          <Activity class="h-4 w-4" />
        </div>
        <span class="text-sm font-semibold tracking-tight text-slate-100">{{ t('app.name') }}</span>
        <span
          class="inline-flex h-6 w-6 items-center justify-center rounded-full border border-emerald-400/20 bg-[#22C55E]/[0.08] text-[#22C55E]/90"
          :title="t('simple.safeTooltip')"
        >
          <ShieldCheck class="h-3.5 w-3.5" />
        </span>
      </div>

      <!-- Right Controls -->
      <div class="flex items-center gap-2">
        <button
          @click="toggleLang"
          class="inline-flex items-center gap-1.5 rounded-full border border-white/[0.07] bg-[#0D0D0F] px-3 py-1.5 text-[11px] font-medium text-slate-300 transition hover:border-white/[0.14] hover:text-white"
        >
          <Languages class="h-3.5 w-3.5 text-slate-400" />
          {{ t('topbar.langToggle') }}
        </button>

        <button
          @click="store.setProMode(!store.proMode)"
          class="inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-[11px] font-medium transition-all"
          :class="
            store.proMode
              ? 'border-violet-400/45 bg-[#22C55E]/20 text-violet-200 shadow-[0_0_20px_-8px_rgba(139,92,246,0.8)]'
              : 'border-white/[0.08] bg-[#0D0D0F] text-slate-300 hover:border-[#3F3F46] hover:text-violet-200'
          "
        >
          <component :is="store.proMode ? Sparkles : SlidersHorizontal" class="h-3.5 w-3.5" />
          {{ store.proMode ? t('simple.simpleMode') : t('simple.proMode') }}
        </button>
      </div>
    </div>
  </header>
</template>
