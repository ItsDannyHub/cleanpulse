<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useAppStore } from '../stores/app'
import { X } from 'lucide-vue-next'

const store = useAppStore()
const { t } = useI18n()
const level = ref('all')

const filtered = computed(() =>
  store.logs.filter((l) => level.value === 'all' || l.level.toLowerCase() === level.value)
)
</script>

<template>
  <div v-if="store.logDrawerOpen" class="fixed inset-x-0 bottom-0 z-40 border-t border-[#232327] bg-[#0D0D0F] ">
    <div class="mx-auto max-w-7xl px-4 py-2.5">
      <div class="mb-2 flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <span class="text-xs font-semibold text-slate-200">{{ t('logs.title') }}</span>
          <div class="flex gap-1 text-[10px]">
            <button
              v-for="lv in ['all', 'info', 'warn', 'error']"
              :key="lv"
              @click="level = lv"
              class="rounded px-2 py-0.5 uppercase"
              :class="level === lv ? 'bg-[#22C55E] text-slate-950 font-bold' : 'bg-[#0D0D0F] text-slate-400'"
            >
              {{ lv }}
            </button>
          </div>
        </div>
        <div class="flex items-center gap-2">
          <button @click="store.logs = []" class="text-[11px] text-slate-400 hover:text-slate-200">{{ t('logs.clear') }}</button>
          <button @click="store.logDrawerOpen = false" class="text-slate-400 hover:text-slate-100">
            <X class="h-4 w-4" />
          </button>
        </div>
      </div>

      <div class="max-h-48 overflow-y-auto rounded-[6px] border border-[#232327] bg-[#0D0D0F] p-2 font-mono text-[11px] space-y-1" dir="ltr">
        <div v-if="!filtered.length" class="text-slate-500 py-4 text-center">{{ t('logs.empty') }}</div>
        <div v-for="(entry, idx) in filtered" :key="idx" class="flex gap-2">
          <span class="shrink-0 text-slate-500">{{ entry.ts.slice(11, 19) }}</span>
          <span
            class="shrink-0 w-12 uppercase"
            :class="entry.level === 'error' ? 'text-[#EF4444]' : entry.level === 'warn' ? 'text-[#D97706]' : 'text-[#F4F4F5]'"
          >
            {{ entry.level }}
          </span>
          <span class="shrink-0 text-slate-400">[{{ entry.source }}]</span>
          <span class="text-slate-200 break-all">{{ entry.message }}</span>
        </div>
      </div>
    </div>
  </div>
</template>
