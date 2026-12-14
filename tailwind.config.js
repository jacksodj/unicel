/** @type {import('tailwindcss').Config} */
export default {
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx}",
  ],
  theme: {
    extend: {
      colors: {
        // Custom colors for unit warnings
        'warning': '#ff9500',
        'warning-light': '#fff4e6',
      },
      spacing: {
        'safe-top': 'env(safe-area-inset-top)',
        'safe-bottom': 'env(safe-area-inset-bottom)',
        'safe-left': 'env(safe-area-inset-left)',
        'safe-right': 'env(safe-area-inset-right)',
      },
      // Extra breakpoints for the iOS viewer. Tailwind's own sm/md/lg/xl/2xl
      // stay at their defaults, which the desktop UI uses.
      screens: {
        // iPhone SE: 375px
        'xs': '375px',
        // Custom breakpoints for specific devices
        'iphone-se': { 'raw': '(max-width: 375px)' },
        'iphone-max': { 'raw': '(min-width: 428px) and (max-width: 932px)' },
        'ipad-mini': { 'raw': '(min-width: 744px) and (max-width: 1133px)' },
        'ipad-air': { 'raw': '(min-width: 820px) and (max-width: 1180px)' },
        'ipad-pro': { 'raw': '(min-width: 1024px)' },
        'landscape': { 'raw': '(orientation: landscape)' },
        'portrait': { 'raw': '(orientation: portrait)' },
      },
    },
  },
  plugins: [],
}
