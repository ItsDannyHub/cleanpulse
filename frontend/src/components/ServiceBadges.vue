<script setup lang="ts">
import { useI18n } from 'vue-i18n'

defineProps<{
  gemini?: boolean
  google?: boolean
  youtube?: boolean
  telegram?: boolean
  github?: boolean
}>()

const { t } = useI18n()
</script>

<template>
  <div class="flex flex-wrap gap-1.5">
    <span
      v-for="item in [
        { key: 'gemini', ok: gemini },
        { key: 'google', ok: google },
        { key: 'youtube', ok: youtube },
        { key: 'telegram', ok: telegram },
        { key: 'github', ok: github },
      ]"
      :key="item.key"
      class="inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-medium"
      :class="
        item.ok
          ? 'border-[#22C55E]/35 bg-[#22C55E]/10 text-[#22C55E]'
          : 'border-[#EF4444]/35 bg-[#EF4444]/10 text-[#EF4444]'
      "
    >
      <span class="h-1.5 w-1.5 rounded-full" :class="item.ok ? 'bg-[#22C55E]' : 'bg-[#EF4444]'"></span>
      {{ t(`badges.${item.key}`) }}
    </span>
  </div>
</template>
