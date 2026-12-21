/** @type {import('tailwindcss').Config} */
module.exports = {
  content: ['./index.html', './src/**/*.{vue,js,ts,jsx,tsx}'],
  darkMode: 'class',
  theme: {
    extend: {
      colors: {
        obsidian: '#0A0A0B',
        canvas: '#0A0A0B',
        surface: '#111113',
        panel: '#111113',
        graph: '#0D0D0F',
        grid: '#1E1E22',
        border: '#232327',
        // Restrained semantic accents only
        ok: '#22C55E',
        warn: '#D97706',
        bad: '#EF4444',
        muted: '#71717A',
        standby: '#52525B',
        // Map legacy accent to neutral light/emerald so nothing neon leaks
        accent: {
          DEFAULT: '#F4F4F5',
          dim: '#232327',
        },
      },
      borderRadius: {
        sm: '4px',
        DEFAULT: '6px',
        md: '6px',
        lg: '6px',
        xl: '6px',
        '2xl': '6px',
        '3xl': '6px',
      },
    },
  },
  plugins: [],
}
