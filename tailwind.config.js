/** @type {import('tailwindcss').Config} */
export default {
  content: [
    "./index.html",
    "./src/**/*.{vue,js,ts,jsx,tsx}",
  ],
  // Keep the 1.0 stylesheet when replacing the old tauri://blur listener.
  safelist: ['blur'],
  theme: {
    extend: {},
  },
  plugins: [],
}

