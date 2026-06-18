/** @type {import('tailwindcss').Config} */
export default {
  darkMode: "class",
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      fontFamily: {
        sans: ["DM Sans", "system-ui", "Segoe UI", "sans-serif"],
        display: ["Cinzel", "Georgia", "serif"],
      },
      colors: {
        app: "#050204",
        cream: {
          50: "#fdfaf5",
          100: "#f8f2e8",
          200: "#ede4d4",
          panel: "#fffdf9",
        },
        gold: {
          DEFAULT: "#d4af37",
          dim: "#a68a2e",
          light: "#8a6418",
        },
        pirate: {
          bg: "#050204",
          panel: "#0c0c0c",
          gold: "#d4af37",
        },
      },
      boxShadow: {
        glow: "0 0 32px rgba(34, 197, 94, 0.18), 0 0 56px rgba(212, 175, 55, 0.08)",
        "glow-light":
          "0 0 28px rgba(212, 175, 55, 0.14), 0 8px 32px rgba(120, 90, 40, 0.08)",
        panel:
          "0 1px 2px rgba(28, 25, 23, 0.04), 0 4px 20px rgba(212, 175, 55, 0.06)",
      },
    },
  },
  plugins: [],
};
