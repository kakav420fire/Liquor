import type { Theme, Values } from './types'

export interface LauncherTheme {
  id: string
  name: string
  /** One colour, or a gradient of two or three. */
  stops: string[]
}

// `LAUNCHER_THEMES` in src-tauri/src/config.rs holds the same ids in the same order; a test there compares them.
export const THEMES: LauncherTheme[] = [
  // Every config from before this page says "sunset", which already meant Liquor's own look.
  { id: 'sunset', name: 'Liquor', stops: ['#d7cb00', '#bdd304', '#a5da07'] },
  { id: 'vice', name: 'Vice', stops: ['#ff4fa3', '#c77dff', '#4cc9f0'] },
  { id: 'miami', name: 'Miami', stops: ['#ff6b9d', '#ff9f6b', '#ffd166'] },
  { id: 'tequila-sunrise', name: 'Tequila sunrise', stops: ['#ff4e50', '#fc913a', '#f9d423'] },
  { id: 'aperol', name: 'Aperol', stops: ['#ff5f3c', '#ff8a3d', '#ffb347'] },
  { id: 'whiskey', name: 'Whiskey', stops: ['#c9713a', '#e09a4a', '#f3c677'] },
  { id: 'cherry', name: 'Cherry', stops: ['#ff4d6d', '#ff758f', '#ffb3c1'] },
  { id: 'grenadine', name: 'Grenadine', stops: ['#ff3d5a', '#ff5c8a', '#ff8fd0'] },
  { id: 'cosmo', name: 'Cosmo', stops: ['#ff7ac6', '#ffa3d1', '#ffd0b8'] },
  { id: 'grape', name: 'Grape', stops: ['#a66bff', '#c77dff', '#f0a6ff'] },
  { id: 'absinthe', name: 'Absinthe', stops: ['#5cff8f', '#a8ff5c', '#e6ff5c'] },
  { id: 'mojito', name: 'Mojito', stops: ['#2fd39a', '#6ee7a0', '#c4f59b'] },
  { id: 'margarita', name: 'Margarita', stops: ['#3ddc97', '#a3e635', '#fde047'] },
  { id: 'curacao', name: 'Curaçao', stops: ['#3b9dff', '#38bdf8', '#5eead4'] },
  { id: 'lagoon', name: 'Lagoon', stops: ['#14b8a6', '#2dd4bf', '#7df9e9'] },
  { id: 'arctic', name: 'Arctic', stops: ['#7cc4ff', '#b3e0ff', '#eef9ff'] },
  { id: 'aurora', name: 'Aurora', stops: ['#34e5a5', '#4cc9f0', '#b388ff'] },
  { id: 'galaxy', name: 'Galaxy', stops: ['#7c8cff', '#a78bfa', '#f472b6'] },
  { id: 'ultraviolet', name: 'Ultraviolet', stops: ['#8b7bff', '#b56bff', '#ff5cf4'] },
  { id: 'molten', name: 'Molten', stops: ['#ff3c2e', '#ff7a1a', '#ffe14d'] },
  { id: 'champagne', name: 'Champagne', stops: ['#d9b36c', '#f0d79a', '#fff3d1'] },
  { id: 'red', name: 'Red', stops: ['#ff4d4d'] },
  { id: 'orange', name: 'Orange', stops: ['#ff8c32'] },
  { id: 'yellow', name: 'Yellow', stops: ['#ffd60a'] },
  { id: 'green', name: 'Green', stops: ['#3ddc68'] },
  { id: 'cyan', name: 'Cyan', stops: ['#22d3ee'] },
  { id: 'blue', name: 'Blue', stops: ['#4d9dff'] },
  { id: 'purple', name: 'Purple', stops: ['#b07cff'] },
  { id: 'pink', name: 'Pink', stops: ['#ff6fb5'] },
  { id: 'white', name: 'White', stops: ['#eceef2'] },
]

export type Rgb = [number, number, number]
export const rgb = (hex: string): Rgb => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)) as Rgb
const mix = (a: string, b: string, t: number) => {
  const [x, y] = [rgb(a), rgb(b)]
  return `#${x.map((v, i) => Math.round(v + (y[i] - v) * t).toString(16).padStart(2, '0')).join('')}`
}

/** A theme's colours as three stops, whatever it was given. */
export const threeStops = ({ stops }: LauncherTheme): [string, string, string] =>
  stops.length === 1 ? [mix(stops[0], '#000000', 0.14), stops[0], mix(stops[0], '#ffffff', 0.22)] : [stops[0], stops[1], stops[2] ?? stops[1]]

export const themeOf = (saved: Theme) => THEMES.find(t => t.id === saved.preset) ?? THEMES[0]

const LIQUOR: Values = {
  bg: '#111318', 'bg-elevated': '#15181e', surface: '#1b1e26', 'surface-hover': '#222630', border: '#262a33', 'border-strong': '#3a404d',
  fg: '#e8e9ed', 'fg-muted': '#9da3b0', 'fg-subtle': '#7f8694', accent: '#bdd304',
}

/** Neutral greys leaning towards the theme's colour. */
function palette(theme: LauncherTheme): Values {
  if (theme.id === 'sunset') return LIQUOR
  const accent = threeStops(theme)[1]
  const lean = (key: string, amount: number) => mix(LIQUOR[key], accent, amount)
  return {
    bg: mix('#0f1014', accent, 0.035), 'bg-elevated': mix('#14161b', accent, 0.045), surface: mix('#1a1c23', accent, 0.06),
    'surface-hover': lean('surface-hover', 0.09), border: lean('border', 0.1), 'border-strong': lean('border-strong', 0.2),
    fg: lean('fg', 0.04), 'fg-muted': lean('fg-muted', 0.12), 'fg-subtle': lean('fg-subtle', 0.12), accent,
  }
}

/** What is saved: the overlays in the game are started with these colours. Liquor's are their own default. */
export const savedTheme = (theme: LauncherTheme): Theme => ({ preset: theme.id, colors: theme.id === 'sunset' ? {} : palette(theme) })

export function applyTheme(theme: LauncherTheme) {
  const style = document.documentElement.style
  for (const [key, value] of Object.entries(palette(theme))) style.setProperty(`--${key}`, value)
  threeStops(theme).forEach((stop, i) => style.setProperty(`--g${i + 1}`, stop))
}
