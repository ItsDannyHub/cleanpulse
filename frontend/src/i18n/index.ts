import { createI18n } from 'vue-i18n'
import en from './en.json'
import fa from './fa.json'

export type AppLocale = 'en' | 'fa'

const saved = (localStorage.getItem('cleanpulse_locale') as AppLocale) || 'en'

export const i18n = createI18n({
  legacy: false,
  locale: saved,
  fallbackLocale: 'en',
  messages: { en, fa },
})

export function applyLocale(locale: AppLocale) {
  i18n.global.locale.value = locale
  localStorage.setItem('cleanpulse_locale', locale)
  document.documentElement.lang = locale
  document.documentElement.dir = locale === 'fa' ? 'rtl' : 'ltr'
}

applyLocale(saved)
