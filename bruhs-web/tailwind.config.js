const plugin = require("tailwindcss/plugin");

// Self-contained flatten ({longan:{500:"#…"}} → {"longan-500":"#…"}) —
// Trunk's standalone tailwindcss binary can't require() tailwind's internal
// flattenColorPalette helper.
function flattenColors(obj, prefix = "") {
  const out = {};
  for (const [key, value] of Object.entries(obj)) {
    if (typeof value === "string") {
      out[key === "DEFAULT" ? prefix.replace(/-$/, "") : prefix + key] = value;
    } else if (value && typeof value === "object") {
      Object.assign(out, flattenColors(value, `${prefix}${key}-`));
    }
  }
  return out;
}

module.exports = {
  content: ["./index.html", "./src/**/*.rs"],
  theme: {
    extend: {
      // Trunk bundles Tailwind 3.3, before spacing-based min-size utilities.
      // 10 is 40px. 11 matches the 44px touch target.
      // `control*` and `icon` are the shared size scale (tailwind.css :root):
      // h-control, size-control-sm, min-h-control, size-icon, and so on.
      minHeight: {
        10: "40px",
        11: "44px",
        control: "var(--size-control)",
        "control-sm": "var(--size-control-sm)",
        "control-xs": "var(--size-control-xs)",
      },
      minWidth: {
        10: "40px",
        11: "44px",
        control: "var(--size-control)",
        "control-sm": "var(--size-control-sm)",
        "control-xs": "var(--size-control-xs)",
      },
      spacing: {
        control: "var(--size-control)",
        "control-sm": "var(--size-control-sm)",
        "control-xs": "var(--size-control-xs)",
        icon: "var(--size-icon)",
      },
      colors: {
        longan: {
          50: "#f6f3ee",
          100: "#e8e1d4",
          200: "#cfc0a9",
          300: "#b39c7d",
          400: "#917a5b",
          500: "#6f5d44",
          600: "rgb(var(--bruhs-longan-600) / <alpha-value>)",
          700: "rgb(var(--bruhs-longan-700) / <alpha-value>)",
          800: "rgb(var(--bruhs-longan-800) / <alpha-value>)",
          900: "rgb(var(--bruhs-longan-900) / <alpha-value>)",
          950: "rgb(var(--bruhs-longan-950) / <alpha-value>)",
        },
        // sRGB of the oklch stops in vendor/bruhs.css, backed by CSS channel
        // variables so Appearance → Color scheme (Dark / Light / System) re-themes
        // the entire surface & typography hierarchy cleanly.
        rambutan: {
          50: "rgb(var(--bruhs-rambutan-50) / <alpha-value>)",
          100: "rgb(var(--bruhs-rambutan-100) / <alpha-value>)",
          200: "rgb(var(--bruhs-rambutan-200) / <alpha-value>)",
          300: "rgb(var(--bruhs-rambutan-300) / <alpha-value>)",
          400: "rgb(var(--bruhs-rambutan-400) / <alpha-value>)",
          500: "rgb(var(--bruhs-rambutan-500) / <alpha-value>)",
          600: "rgb(var(--bruhs-rambutan-600) / <alpha-value>)",
          700: "#716560",
          800: "#5d524f",
          900: "#4d4542",
          950: "#1f1b1a",
        },
        persimmon: {
          50: "#fef3ec",
          100: "#fbe1cc",
          200: "#f7c194",
          300: "#f29e58",
          400: "#ec7f2c",
          500: "#df6815",
          600: "#bd5310",
          700: "#993f0e",
          800: "#7a330e",
          900: "#5e290c",
          950: "#391704",
        },
        pandan: {
          50: "#eef9ec",
          100: "#d4f0cd",
          200: "#abe19f",
          300: "#7fcc6e",
          400: "#5ab44a",
          500: "#3f9931",
          600: "#317926",
          700: "#285e21",
          800: "#234c1e",
          900: "#1d3f1a",
          950: "#0c2009",
        },
        lychee: {
          50: "#fef2f2",
          100: "#fde2e1",
          200: "#fcc6c4",
          300: "#f8a09c",
          400: "#f06b65",
          500: "#df3f37",
          600: "#bf2a23",
          700: "#9a221c",
          800: "#7c1f1a",
          900: "#681f1b",
          950: "#380a08",
        },
        durian: {
          50: "#fef9ec",
          100: "#fbf0c8",
          200: "#f6dd8c",
          300: "#f0c450",
          400: "#e9aa1e",
          500: "#cd8e0d",
          600: "#a26b09",
          700: "#824f0c",
          800: "#6a3f10",
          900: "#5a3411",
          950: "#321b06",
        },
        // 400 and 500 are the original stops. The rest are sRGB of
        // vendor/bruhs.css's oklch stops: without them, classes such as
        // `text-blueberry-300` exist only in the layered bruhs.css, where
        // this build's unlayered button reset beats them, so buttons lost
        // their color.
        blueberry: {
          50: "#ecf6ff",
          100: "#d8ebff",
          200: "#bfddff",
          300: "#a1cbff",
          400: "#5b9adf",
          500: "#3a7fcb",
          600: "#327de2",
          700: "#1f60b4",
          800: "#1d4e8e",
          900: "#1d406e",
          950: "#0e223e",
        },
        mangosteen: {
          50: "#f8f5fe",
          100: "#efe9fb",
          200: "#e2d7fb",
          300: "#cdc0f8",
          400: "#a87fcc",
          500: "#8a5fb5",
          600: "#7f79c8",
          700: "#5c5998",
          800: "#49497c",
          900: "#393962",
          950: "#1c1d37",
        },
        dragonfruit: {
          50: "#fff0f8",
          100: "#fce1f0",
          200: "#f6c1e0",
          300: "#e992c8",
          400: "#e864a3",
          500: "#d04388",
          600: "#a7007c",
          700: "#860062",
          800: "#6b004d",
          900: "#56003d",
          950: "#250018",
        },
      },
      fontFamily: {
        neon: ['"Monaspace Neon"', "ui-monospace", "monospace"],
        argon: ['"Monaspace Argon"', "ui-monospace", "monospace"],
        krypton: ['"Monaspace Krypton"', "ui-monospace", "monospace"],
        radon: ['"Monaspace Radon"', "ui-monospace", "monospace"],
        xenon: ['"Monaspace Xenon"', "ui-monospace", "monospace"],
      },
      // Tailwind 3.4's steps of 5 (3.3 stops at tens) and the 8 the app
      // uses, so `bg-persimmon-500/15` and friends are generated here
      // instead of only in the layered bruhs.css, where this build's
      // unlayered button reset beat them.
      opacity: {
        8: "0.08",
        15: "0.15",
        35: "0.35",
        45: "0.45",
        55: "0.55",
        65: "0.65",
        85: "0.85",
      },
      borderRadius: {
        seed: "4px",
        grape: "8px",
        lychee: "14px",
        mango: "22px",
        pomelo: "36px",
        orb: "9999px",
      },
    },
  },
  plugins: [
    // bruhs elevation system: 1px inset ring instead of drop shadows.
    // Generates `inset-ring` (base) and `inset-ring-{color}[/{alpha}]` for
    // the local palette. The @bruhs/theme CDN stylesheet already ships these
    // utilities; this mirrors them in the local build (same pattern as the
    // color/radius tokens above) so the app keeps its elevation when the CDN
    // is unreachable, e.g. offline dev.
    plugin(function ({ addUtilities, matchUtilities, theme }) {
      addUtilities({
        ".inset-ring": {
          "box-shadow":
            "inset 0 0 0 1px var(--tw-inset-ring-color, transparent)",
        },
      });
      matchUtilities(
        {
          "inset-ring": (value) => ({
            "--tw-inset-ring-color": value,
            "box-shadow": "inset 0 0 0 1px var(--tw-inset-ring-color)",
          }),
        },
        { values: flattenColors(theme("colors")), type: "color" }
      );
      // `size-*` (width + height together) shipped in Tailwind 3.4; Trunk's
      // bundled binary is 3.3, so mirror it here.
      matchUtilities(
        { size: (value) => ({ width: value, height: value }) },
        { values: { ...theme("spacing"), full: "100%" } }
      );
    }),
  ],
};
