import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import { Backdrop, type Colors } from './backdrop'
import { Bottle } from './bottle'
import { AUTO, displayState, pretty, setAspect, setUltrawide, sizeOf, type Size } from './display'
import { groupsOf, type Group } from './groups'
import { playIntro } from './intro'
import { bottleMark, icon, wordmark } from './logo'
import { applyTheme, rgb, savedTheme, themeOf, THEMES, threeStops, type LauncherTheme } from './themes'
import type { Bootstrap, Config, Definition, Hardware, Interface, LogLine, Package, Preset, ProcessStatus, RuntimeProgress, SetupCheck, UpdateInfo, Values } from './types'
import './app.css'

const PAGES = ['Play', 'Settings', 'Launcher', 'Runtimes', 'Logs'] as const
type Page = (typeof PAGES)[number]
let page: Page = 'Play'
let config: Config
let definitions: Definition[] = []
let groups: Group[] = []
let group = 'display'
let sizes: string[] = []
let screen: Size | null = null
let values: Values = {}
let preset: Preset | null = null
let presets: Bootstrap['presets']
/** The preset question is on screen instead of a page. */
let picking = false
let applying = false
let gpu: { name: string; vram: number } | null = null
let packages: Package[] = []
let version = ''
let update = ''
let message = ''
let game: SetupCheck | null = null
let filter = ''
let busy = false
let installing = ''
let saving: Promise<unknown> = Promise.resolve()
let unsaved = 0

let running: ProcessStatus['kind'] | null = null
let playAfter = false
let status = ''
let share: number | null = null

const MAX_LOG_LINES = 8000
let logLines: string[] = []

const root = document.documentElement
const app = document.querySelector<HTMLDivElement>('#app')!
const esc = (s: unknown) => String(s ?? '').replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`)
const $ = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)
const fail = (e: unknown) => say(String(e))
const calm = matchMedia('(prefers-reduced-motion: reduce)')
const moves = () => config.interface.motion && !calm.matches

let backdrop: Backdrop | null = null
let bottle: Bottle | null = null

// ---- Pages

function play(): string {
  return `<section class="hero">
      <div class="hero-text">
        <h1 id="headline"></h1>
        <p id="status" role="status"></p>
        <div id="progress-bar" class="bar" hidden><i></i></div>
        <div class="actions" id="play-actions"></div>
      </div>
      <canvas id="bottle" aria-hidden="true"></canvas>
    </section>
    <section class="card">
      <div class="row"><div><b>Game folder</b><p class="path">${esc(config.paths.gameDir || 'Not selected')}</p><p id="game-note"></p></div>
        <button data-act="game">Select folder</button></div>
      <div class="row"><div><b>Picture</b><p>${esc(pictureSummary())}</p></div>
        <button data-act="display">Change</button></div>
    </section>`
}

function pictureSummary() {
  const s = displayState(config.launch, sizes, screen)
  if (s.resolution !== AUTO) return `${pretty(s.resolution)}, ${s.aspect}`
  if (s.wide) return s.automatic ? `${pretty(s.automatic)}, ultrawide, from your screen` : 'Ultrawide, from your screen'
  return `${pretty(s.automatic!)}, the game’s own`
}

/** What Play asks for first. The engine does not start without the first; the others give controllers and DLSS. */
const REQUIRED: Record<string, string> = { agility: 'Direct3D 12', sdl: 'SDL3', dlss: 'NVIDIA DLSS' }
/** The required runtimes whose files are not in the engine's folder. None until the folder was looked at. */
const lacks = () => (config.paths.larpExe ? packages.filter(p => REQUIRED[p.id] && p.missing.some(name => name.endsWith('.dll'))) : [])
const names = (list: Package[]) => new Intl.ListFormat('en').format(list.map(p => REQUIRED[p.id]))

/** Brings the Play page up to date without drawing it again: preparing shaders reports many times a second. */
function updatePlay() {
  $('.rail')?.classList.toggle('working', !!running)
  if (page !== 'Play' || !$('#headline')) return
  const missing = lacks()
  const lacking = !running && missing.length > 0
  const ready = !!config.paths.gameDir && game?.status !== 'bad'
  $('#headline')!.textContent = running === 'play' ? 'Playing' : running ? 'Preparing shaders' : lacking ? 'Install the runtimes first' : ready ? 'Ready to play' : 'Choose your game folder'
  $('#status')!.textContent = !lacking ? status : busy ? installing : `Play needs ${names(missing)}. You only do this once for each new Liquor folder.`
  $('#game-note')!.textContent = game?.detail ?? ''
  const bar = $('#progress-bar')!
  bar.hidden = !running || running === 'play'
  bar.classList.toggle('unknown', share === null)
  bar.querySelector('i')!.style.width = `${(share ?? 0) * 100}%`
  if (bottle) bottle.goal = running && running !== 'play' ? 0.06 + 0.9 * (share ?? 0) : running ? 0.94 : ready ? 0.62 : 0.2
  const state = running ?? (lacking ? `lacking ${busy}` : 'idle')
  const actions = $('#play-actions')!
  if (actions.dataset.state === state) return
  actions.dataset.state = state
  actions.innerHTML = running
    ? '<button class="big" data-act="stop">Stop</button>'
    : lacking ? `<button class="big primary" data-act="essential" ${busy ? 'disabled' : ''}>${busy ? 'Installing…' : 'Install runtimes'}</button>
       <button class="big quiet" data-page="Runtimes">See all</button>`
    : `<button class="big primary" data-act="play">Play</button>
       <button class="big" data-act="both">Prepare shaders and play</button>
       <button class="big quiet" data-act="shaders">Prepare shaders</button>`
}

/** A few short choices stand side by side; more go into a list. */
function choice(attributes: string, options: [string, string][], value: string, label: string): string {
  const shown = options.some(([v]) => v === value) ? options : [...options, [value, value] as [string, string]]
  if (shown.length <= 5 && shown.reduce((n, [, text]) => n + text.length + 3, 0) <= 44) {
    return `<div class="segments" role="group" aria-label="${esc(label)}">${shown.map(([v, text]) =>
      `<button ${attributes} data-value="${esc(v)}" aria-pressed="${v === value}">${esc(text)}</button>`).join('')}</div>`
  }
  return `<select ${attributes} aria-label="${esc(label)}">${shown.map(([v, text]) =>
    `<option value="${esc(v)}" ${v === value ? 'selected' : ''}>${esc(text)}</option>`).join('')}</select>`
}

const toggle = (attributes: string, on: boolean, label: string) =>
  `<button class="switch" role="switch" ${attributes} aria-checked="${on}" aria-label="${esc(label)}"><i></i></button>`

const NAMES: Values = { dlss: 'DLSS', fsr: 'FSR', xess: 'XeSS', rcas: 'RCAS', cas: 'CAS' }
const capital = (s: string) => NAMES[s] ?? s.charAt(0).toUpperCase() + s.slice(1)

const PRESET_NAMES: Record<Preset, string> = {
  'pc-series-x': 'PC, Series X config', 'pc-series-s': 'PC, Series S config', console: '1:1 console',
}
/** What a setting goes back to: the chosen preset's value, or the game's own ("default"). */
const standard = (key: string) => (preset && presets[preset][key]) ?? 'default'
const isChanged = (key: string) => (values[key] ?? 'default') !== standard(key)

function setting(d: Definition): string {
  const value = values[d.key] ?? 'default'
  const own = standard(d.key)
  const name = (c: string) => (c === own ? `${capital(c)} (default)` : capital(c))
  const options: [string, string][] = [['default', own === 'default' ? 'Default' : 'Game’s own'], ...d.choices.map((c): [string, string] => [c, name(c)])]
  const hint = own === 'default' ? d.defaultDetail : `${capital(own)}, from your preset`
  return `<div class="row ${isChanged(d.key) ? 'changed' : ''}" data-row="${esc(d.key)}">
    <div><b>${esc(d.label)}</b><p>${esc(d.description)}</p>${hint ? `<p class="hint">Default: ${esc(hint)}</p>` : ''}</div>
    ${d.choices.length ? choice(`data-key="${esc(d.key)}"`, options, value, d.label) : `<input data-key="${esc(d.key)}" value="${esc(value)}" aria-label="${esc(d.label)}">`}</div>`
}

function displayRows(): string {
  const s = displayState(config.launch, sizes, screen)
  const own = s.wide ? 'Match my screen' : 'Game default'
  const list = s.aspect === AUTO
    ? `<select disabled aria-label="Resolution"><option>${esc(s.automatic ? pretty(s.automatic) : 'Your screen’s')}</option></select>`
    : choice('data-display="resolution"', s.sizes.map(size => [size, pretty(size)]), s.resolution, 'Resolution')
  const differs = screen && s.resolution !== AUTO && Math.abs(sizeOf(s.resolution)[0] / sizeOf(s.resolution)[1] / (screen[0] / screen[1]) - 1) > 0.03
  return `<div class="row"><div><b>Ultrawide</b><p>Widens the picture, camera and HUD for 21:9 and 32:9.</p></div>
      ${toggle('data-display="ultrawide"', s.wide, 'Ultrawide')}</div>
    <div class="row"><div><b>Aspect ratio</b><p>${s.wide ? 'Turn ultrawide off for the other shapes.' : 'Turn ultrawide on for 21:9 and 32:9.'}</p></div>
      ${choice('data-display="aspect"', [[AUTO, own], ...s.aspects.map((a): [string, string] => [a, a])], s.aspect, 'Aspect ratio')}</div>
    <div class="row"><div><b>Resolution</b><p>${s.aspect === AUTO ? 'Pick an aspect ratio to choose a size.' : `Sizes for ${s.aspect}.`}${
      screen ? ` Your screen is ${screen[0]} × ${screen[1]}.` : ''}${differs ? ' Full screen adds black bars around this shape.' : ''} Starts with the next Play.</p></div>${list}</div>`
}

/** Five recording threads are the most that leave the title room for its async compute queue. */
const recording = () => {
  const { subrenderWorkers: threads, asyncCompute, cpuProfile } = config.launch
  if (cpuProfile !== 'custom') return `${cpuProfile} profile`
  return threads === 5 && asyncCompute ? 'card' : threads === 0 && asyncCompute ? 'auto' : `${threads || 'auto'} threads`
}

function speedRows(): string {
  return `<div class="row"><div><b>DLSS model</b><p>M has the newer look. K takes less of the graphics card’s time, most of all at 4K in Quality. RTX 20 and 30 cards start with K. Starts with the next Play.</p></div>
      ${choice('data-launch="model"', [['default', 'Default'], ['M', 'M'], ['K', 'K']], config.launch.dlssPreset, 'DLSS model')}</div>
    <div class="row"><div><b>Engine threads</b><p>Async compute runs 5 threads and can help when the graphics card is the limit. It costs frames when the processor is. The picture stays the same. Starts with the next Play.</p></div>
      ${choice('data-launch="threads"', [['auto', 'Automatic'], ['card', 'Async compute']], recording(), 'Engine threads')}</div>`
}

const byKey = (key: string) => definitions.find(d => d.key === key)!
const DISPLAY_WORDS = 'ultrawide aspect ratio resolution 21:9 32:9 16:9 16:10 4:3 3:2'
const SPEED_WORDS = 'speed dlss model preset engine threads async compute'

/** The chosen group, or what matches the search in all of them. */
function settingsList(): string {
  const q = filter.trim().toLowerCase()
  const matches = (key: string) => { const d = byKey(key); return `${d.label} ${d.key} ${d.description}`.toLowerCase().includes(q) }
  const card = (title: string, rows: string) => `<h2>${esc(title)}</h2><section class="card">${rows}</section>`
  const shown = (q ? groups : groups.filter(g => g.id === group)).map(g => {
    const picture = g.id === 'display' && (!q || DISPLAY_WORDS.includes(q)) ? card('Picture', displayRows()) : ''
    const speed = g.id === 'upscaling' && (!q || SPEED_WORDS.includes(q)) ? card('Speed', speedRows()) : ''
    return picture + g.sections.map(s => {
      const keys = q ? s.keys.filter(matches) : s.keys
      return keys.length ? card(q ? `${g.title}: ${s.title}` : s.title, keys.map(k => setting(byKey(k))).join('')) : ''
    }).join('') + speed
  }).join('')
  const note = !q && groups.find(g => g.id === group)?.note
  return (note ? `<p class="note">${esc(note)}</p>` : '') + (shown || '<p class="note">No setting matches that search.</p>')
}

function tabs(): string {
  return groups.map(g => {
    const changed = g.sections.flatMap(s => s.keys).filter(isChanged).length
    return `<button data-group="${g.id}" aria-pressed="${!filter.trim() && g.id === group}">${esc(g.title)}${
      changed ? `<span class="count" title="${changed} changed">${changed}</span>` : ''}</button>`
  }).join('')
}

/** How far the graphics are from the chosen preset. */
function presetRow(): string {
  const off = preset ? Object.keys(presets[preset]).filter(isChanged).length : 0
  return `<div><b>Preset: ${preset ? PRESET_NAMES[preset] : 'none'}</b><p>${
    off ? `${off} graphics ${off === 1 ? 'setting differs' : 'settings differ'} from it.` : 'Your graphics settings match it.'}</p></div>
    <div class="actions">${off ? `<button data-preset="${preset}">Reset to preset</button>` : ''}<button data-act="presets">Change preset</button></div>`
}

const MIN_VRAM = 11 * 1024 ** 3 // a 12 GB card reports a little less

/** Asked on the first start, and again from Settings. */
function presetPage(): string {
  const small = gpu && gpu.vram > 0 && gpu.vram < MIN_VRAM
  const card = gpu && gpu.vram > 0 ? `${gpu.name}, ${Math.round(gpu.vram / 1024 ** 3)} GB` : ''
  const pick = (id: Preset, text: string) => `<button class="primary" data-preset="${id}" ${applying ? 'disabled' : ''}>${text}</button>`
  const mark = (id: Preset) => (preset === id ? '<span class="badge">Current</span>' : '')
  return `<div class="title"><h1>${preset ? 'Change preset' : 'Choose your preset'}</h1>${preset ? '<button data-act="keep">Cancel</button>' : ''}</div>
    <p class="lead">It sets your graphics, and its values become your defaults. You can change any setting afterwards.</p>
    <div class="presets">
      <section class="card preset">${icon('PC')}
        <h2>PC</h2><p>Pick the console config to start from, then change it as you please.</p>
        <div class="config"><div><b>Series X config</b>${mark('pc-series-x')}<p>Quality upscaling and the finest textures.</p></div>${pick('pc-series-x', 'Use Series X')}</div>
        <div class="config"><div><b>Series S config</b>${mark('pc-series-s')}<p>Balanced upscaling. Lighter on the card.</p></div>${pick('pc-series-s', 'Use Series S')}</div>
      </section>
      <section class="card preset">${icon('Console')}
        <h2>1:1 console${mark('console')}</h2><p>Series X config with object detail distance at 1.5. In heavy scenes it eases down to 1.25 to help your frame rate.</p>
        <div class="config"><div><b class="needs">Requires a 12 GB VRAM card and good specs</b>${
          card ? `<p class="${small ? 'short' : ''}">Your card: ${esc(card)}</p>` : ''}</div>${pick('console', 'Use 1:1 console')}</div>
      </section>
    </div>
    <p class="note">This replaces your current graphics settings and keeps a backup of them. Your saves, key binds, theme, game folder and resolution stay as they are.</p>`
}

const settings = () => `<div class="title"><h1>Settings</h1>
    <input id="filter" type="search" placeholder="Search settings" aria-label="Search settings" value="${esc(filter)}"></div>
  <section class="card"><div class="row" id="preset">${presetRow()}</div></section>
  <div class="tabs" id="tabs">${tabs()}</div><div id="settings">${settingsList()}</div>`

function updateSettings(entering = false) {
  const [bar, list] = [$('#tabs'), $('#settings')]
  if (!bar || !list) return
  $('main')!.classList.remove('enter')
  list.classList.toggle('enter', entering)
  $('#preset')!.innerHTML = presetRow()
  bar.innerHTML = tabs()
  list.innerHTML = settingsList()
}

/** Lets a switch that was drawn again slide over from where it was. */
function slide(selector: string) {
  const el = $(selector)
  if (!el || el.getAttribute('role') !== 'switch') return
  const now = el.getAttribute('aria-checked')
  el.setAttribute('aria-checked', String(now !== 'true'))
  void el.offsetWidth
  el.setAttribute('aria-checked', now!)
}

function launcher(): string {
  const chosen = themeOf(config.theme).id
  const swatch = (t: LauncherTheme) => {
    const [a, b, c] = threeStops(t)
    return `<button class="swatch" data-theme="${t.id}" aria-pressed="${t.id === chosen}" style="--s1:${a};--s2:${b};--s3:${c}"><i></i><span>${esc(t.name)}</span></button>`
  }
  const { intro, backdrop: liquid, motion } = config.interface
  return `<h1>Launcher</h1>
    <p class="lead">The F9 and F10 menus in the game take the same colours, from the next time you press Play.</p>
    <h2>Gradients</h2><div class="swatches">${THEMES.filter(t => t.stops.length > 1).map(swatch).join('')}</div>
    <h2>Colours</h2><div class="swatches">${THEMES.filter(t => t.stops.length === 1).map(swatch).join('')}</div>
    <h2>Motion</h2><section class="card">
      <div class="row"><div><b>Opening animation</b><p>Any key or click skips it.</p></div>
        <div class="actions"><button data-act="replay">Watch it</button>${
          choice('data-interface="intro"', [['full', 'Full'], ['short', 'Short'], ['off', 'Off']], intro, 'Opening animation')}</div></div>
      <div class="row"><div><b>Liquid background</b><p>Rests while the game runs or the launcher is behind another window.</p></div>
        ${toggle('data-interface="backdrop"', liquid, 'Liquid background')}</div>
      <div class="row"><div><b>Animations</b><p>Pages, buttons and theme changes.</p></div>
        ${toggle('data-interface="motion"', motion, 'Animations')}</div>
    </section>`
}

function runtimes(): string {
  return `<h1>Runtimes</h1>
    <section class="card"><div class="row"><div><b>Engine (liquor.exe)</b><p class="path">${esc(config.paths.larpExe || 'Not selected')}</p></div>
      <button data-act="exe">Select file</button></div></section>
    <div class="title"><h2>Runtime files</h2><button class="primary" data-act="install" ${busy ? 'disabled' : ''}>Install all</button></div>
    <p id="progress" role="status"></p>
    <section class="card">${packages.map(p => `<div class="row">
      <div><b>${esc(p.title)}</b> <span class="badge ${p.status === 'Missing' ? 'bad' : 'good'}">${esc(p.status)}</span>${REQUIRED[p.id] ? '<span class="badge">Required</span>' : ''}<p>${esc(p.detail)}</p></div>
      <div class="actions">
        <button data-act="install" data-id="${esc(p.id)}" ${busy ? 'disabled' : ''}>Install</button>
        <button data-act="import" data-id="${esc(p.id)}" ${busy ? 'disabled' : ''}>Import files</button>
      </div></div>`).join('') || '<div class="row"><p>Looking…</p></div>'}</section>`
}

function logs(): string {
  return `<div class="title"><h1>Logs</h1><button data-act="logs">Open logs folder</button></div>
    <pre id="log" tabindex="0" aria-label="Log output">${esc(logLines.join(''))}</pre>`
}

const atEnd = (el: HTMLElement) => el.scrollHeight - el.scrollTop - el.clientHeight < 40

// Follows new lines unless the reader has scrolled up
function addLog(lines: LogLine[]) {
  const added = lines.map(line => `[${line.source}] ${line.text}\n`)
  logLines = logLines.concat(added)
  const over = logLines.length > MAX_LOG_LINES
  if (over) logLines = logLines.slice(-MAX_LOG_LINES)
  const el = $('#log')
  if (!el) return
  const follow = atEnd(el)
  if (over) el.textContent = logLines.join('')
  else el.append(added.join(''))
  if (follow) el.scrollTop = el.scrollHeight
}

// ---- Drawing

const DRAW: Record<Page, () => string> = { Play: play, Settings: settings, Launcher: launcher, Runtimes: runtimes, Logs: logs }

function shell() {
  app.innerHTML = `<header data-tauri-drag-region>
      <span class="brand" data-tauri-drag-region>${bottleMark()}${wordmark()}</span>
      <span class="version" id="version"></span>
      <button data-win="minimize" aria-label="Minimize"><svg viewBox="0 0 10 10"><path d="M1 5h8"/></svg></button>
      <button data-win="toggleMaximize" aria-label="Maximize"><svg viewBox="0 0 10 10"><path d="M1.5 1.5h7v7h-7z"/></svg></button>
      <button data-win="close" class="close" aria-label="Close"><svg viewBox="0 0 10 10"><path d="M1.5 1.5l7 7m0-7l-7 7"/></svg></button>
    </header>
    <nav class="rail"><i class="pour" aria-hidden="true"></i>${PAGES.map(p => `<button data-page="${p}">${icon(p)}<span>${p}</span></button>`).join('')}</nav>
    <main></main>
    <div id="toast" role="status" hidden><span></span><button data-act="dismiss" aria-label="Dismiss">×</button></div>`
}

/** Draws the page. It only animates in when it is another one than before. */
function render(entering = false) {
  const main = $('main')!
  const oldLog = $('#log')
  const logScroll = oldLog && !atEnd(oldLog) ? oldLog.scrollTop : null
  const scroll = entering ? 0 : main.scrollTop
  main.className = picking ? 'page-presets' : `page-${page.toLowerCase()}`
  main.innerHTML = picking ? presetPage() : DRAW[page]()
  // The first time, the pages wait for the answer
  $('.rail')!.inert = picking && !preset
  if (entering) {
    void main.offsetWidth
    main.classList.add('enter')
  }
  main.scrollTop = scroll
  document.querySelectorAll<HTMLElement>('[data-page]').forEach((button, i) => {
    const current = button.dataset.page === page
    if (current) {
      button.setAttribute('aria-current', 'page')
      $('.rail')!.style.setProperty('--at', String(i))
    } else button.removeAttribute('aria-current')
  })
  const log = $('#log')
  if (log) log.scrollTop = logScroll ?? log.scrollHeight
  const canvas = $<HTMLCanvasElement>('#bottle')
  bottle?.run(false)
  bottle = canvas ? new Bottle(canvas, entering ? 0 : bottle?.level) : null
  if (bottle) bottle.colors = colors()
  $('#version')!.textContent = version ? `v${version}${update ? ` (v${update} available)` : ''}` : ''
  updatePlay()
  animate()
}

function say(text: string) {
  message = text
  const toast = $('#toast')
  if (!toast) return
  toast.hidden = !text
  toast.querySelector('span')!.textContent = text
}

const colors = () => threeStops(themeOf(config.theme)).map(rgb) as number[][] as Colors
const unit = (list: number[][]) => list.map(c => c.map(v => v / 255)) as Colors

/** Starts or rests what moves by itself. Nothing does while the game has the graphics card. */
function animate() {
  const awake = running !== 'play' && !document.hidden && document.hasFocus()
  root.classList.toggle('still', !moves())
  $('#backdrop')!.hidden = !config.interface.backdrop
  if (backdrop) backdrop.busy = !!running
  backdrop?.run(awake && config.interface.backdrop && moves())
  bottle?.run(awake && moves())
}

function paint() {
  applyTheme(themeOf(config.theme))
  backdrop?.setColors(unit(colors()))
  if (bottle) bottle.colors = colors()
}

/** The new colours spread from the swatch that was pressed. */
function changeTheme(theme: LauncherTheme, x: number, y: number) {
  config.theme = savedTheme(theme)
  const change = () => {
    paint()
    document.querySelectorAll<HTMLElement>('.swatch').forEach(el => el.setAttribute('aria-pressed', String(el.dataset.theme === theme.id)))
  }
  if (moves() && document.startViewTransition) {
    const reach = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y))
    document.startViewTransition(change).ready.then(() => {
      root.animate({ clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${reach}px at ${x}px ${y}px)`] },
        { duration: 650, easing: 'cubic-bezier(.6,0,.2,1)', pseudoElement: '::view-transition-new(root)' })
    }).catch(() => {})
  } else change()
  saveConfig()
}

async function opening(ready: Promise<unknown>, kind: Interface['intro'], onCovered: () => void) {
  if (kind === 'off' || calm.matches) {
    await ready
    return onCovered()
  }
  const canvas = document.createElement('canvas')
  canvas.id = 'intro'
  document.body.append(canvas)
  let covered = false
  const cover = () => { covered = true; onCovered() }
  const ground = rgb(root.style.getPropertyValue('--bg')).map(v => v / 255)
  try {
    await playIntro({ canvas, colors: unit(colors()), ground, short: kind === 'short', ready, onCovered: cover })
  } catch (e) {
    console.warn('No opening animation:', e)
    await ready
    if (!covered) onCovered()
  } finally {
    canvas.remove()
  }
}

// ---- Saving

/** One write at a time, in order. */
function save(write: () => Promise<unknown>) {
  unsaved++
  saving = saving.then(write).catch(fail).finally(() => { unsaved-- })
}

function saveConfig() {
  const now = structuredClone(config)
  save(() => invoke('save_config', { config: now }))
}

// Each change is written to settings.ini straight away
function change(key: string, value: string) {
  const text = value.trim() || 'default'
  if (text === 'default') delete values[key]
  else values[key] = text
  const row = document.querySelector(`[data-row="${CSS.escape(key)}"]`)
  row?.classList.toggle('changed', isChanged(key))
  row?.querySelectorAll<HTMLElement>('[data-value]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.value === text)))
  $('#preset')!.innerHTML = presetRow()
  $('#tabs')!.innerHTML = tabs()
  save(async () => {
    const changes = { [key]: text }
    try {
      const saved = await invoke<Values>('save_settings', { dataDir: config.paths.dataDir, changes })
      if (unsaved === 1) values = saved
    } catch (e) {
      values = await invoke<Values>('load_settings', { dataDir: config.paths.dataDir })
      updateSettings()
      throw e
    }
  })
}

function changeDisplay(what: string, value: string) {
  const { launch } = config
  if (what === 'ultrawide') setUltrawide(launch, !displayState(launch, sizes, screen).wide, sizes, screen)
  if (what === 'aspect') setAspect(launch, value, sizes, screen)
  if (what === 'resolution') launch.resolution = value
  saveConfig()
  updateSettings()
  if (what === 'ultrawide') slide('[data-display=ultrawide]')
}

function changeLaunch(what: string, value: string) {
  const { launch } = config
  if (what === 'model') launch.dlssPreset = value
  if (what === 'threads' && (value === 'auto' || value === 'card')) {
    launch.cpuProfile = 'custom'
    launch.subrenderWorkers = value === 'card' ? 5 : 0
    launch.asyncCompute = true
  }
  saveConfig()
  updateSettings()
}

function changeInterface(what: string, value: string | undefined) {
  if (what === 'intro') config.interface.intro = value as Interface['intro']
  if (what === 'backdrop' || what === 'motion') config.interface[what] = !config.interface[what]
  saveConfig()
  render()
  slide(`[data-interface=${what}]`)
}

// ---- Doing

async function loadRuntimes() {
  packages = await invoke<Package[]>('runtime_status', { larpExe: config.paths.larpExe })
  if (page === 'Runtimes') render()
  updatePlay()
}

async function checkGame() {
  if (!config.paths.gameDir) return
  game = await invoke<SetupCheck>('check_game_folder', { gameDir: config.paths.gameDir })
  updatePlay()
}

async function run(kind: 'shaders' | 'play') {
  await saving
  say('')
  await loadRuntimes().catch(() => {})
  if (lacks().length) {
    playAfter = false
    page = 'Play'
    return render()
  }
  running = kind
  share = null
  status = 'Starting…'
  updatePlay()
  animate()
  try {
    await invoke('start_process', { config, kind, changes: {}, benchmark: false })
  } catch (e) {
    running = null
    playAfter = false
    status = ''
    updatePlay()
    animate()
    throw e
  }
}

async function choose(key: 'gameDir' | 'larpExe') {
  const chosen = await open(key === 'gameDir'
    ? { directory: true, title: 'Select game folder' }
    : { title: 'Select liquor.exe', filters: [{ name: 'Program', extensions: ['exe'] }] })
  if (typeof chosen !== 'string') return
  config.paths[key] = chosen
  saveConfig()
  await saving
  render()
  await (key === 'gameDir' ? checkGame() : loadRuntimes())
}

/** From the Play page: what the engine's folder lacks of the essential runtimes. */
async function installEssential() {
  if (busy) return
  busy = true
  installing = 'Starting the download…'
  say('')
  updatePlay()
  try {
    for (const { id } of lacks()) packages = await invoke<Package[]>('install_runtimes', { larpExe: config.paths.larpExe, id })
    say('The required runtimes are installed. The Runtimes page has the optional ones.')
  } finally {
    busy = false
    if (page === 'Runtimes') render()
    updatePlay()
  }
}

async function runtime(act: 'install' | 'import', id: string | null) {
  const larpExe = config.paths.larpExe
  let files: string[] = []
  if (act === 'import') {
    const picked = await open({ multiple: true, filters: [{ name: 'Runtime files', extensions: ['dll', 'zip', 'nupkg', 'txt'] }] })
    if (!picked) return
    files = picked
  }
  busy = true
  say('')
  render()
  try {
    packages = act === 'import'
      ? await invoke<Package[]>('import_runtime', { larpExe, id, files })
      : await invoke<Package[]>('install_runtimes', { larpExe, id })
    say('Runtime files installed.')
  } finally {
    busy = false
    if (page === 'Runtimes') render()
  }
}

/** Sets the graphics to those of a preset, which is remembered from then on. */
async function usePreset(id: Preset) {
  if (applying) return
  const first = !preset
  const asked = picking
  applying = true
  if (asked) render()
  try {
    await saving
    values = await invoke<Values>('apply_preset', { config, preset: id })
    config.launch.console = id === 'pc-series-s' ? 'series-s' : 'series-x'
    preset = id
    picking = false
  } finally {
    applying = false
    render(asked && !picking)
  }
  say(first ? `${PRESET_NAMES[id]} is set. You can change it any time in Settings.` : `Your graphics settings now match ${PRESET_NAMES[id]}.`)
}

function go(next: Page) {
  if (next === page && !picking) return
  picking = false
  page = next
  say('')
  render(true)
  if (page === 'Runtimes') loadRuntimes().catch(fail)
}

app.addEventListener('click', event => {
  const el = (event.target as HTMLElement).closest('button')
  if (!el) return
  const { page: next, win, act, id, key, value, group: tab, display, launch, interface: part, theme, preset: chosen } = el.dataset
  if (win) void getCurrentWindow()[win as 'minimize' | 'toggleMaximize' | 'close']()
  if (next) go(next as Page)
  if (tab) {
    group = tab
    filter = ''
    $<HTMLInputElement>('#filter')!.value = ''
    updateSettings(true)
    $('main')!.scrollTop = 0
  }
  if (key && value !== undefined) change(key, value)
  if (display) changeDisplay(display, value ?? '')
  if (launch && value !== undefined) changeLaunch(launch, value)
  if (part) changeInterface(part, value)
  if (theme) changeTheme(THEMES.find(t => t.id === theme)!, event.clientX || innerWidth / 2, event.clientY || innerHeight / 2)
  if (act === 'display') { group = 'display'; filter = ''; go('Settings') }
  if (act === 'dismiss') say('')
  if (chosen) usePreset(chosen as Preset).catch(fail)
  if (act === 'presets' || act === 'keep') {
    picking = act === 'presets'
    say('')
    render(true)
  }
  if (act === 'replay') void opening(Promise.resolve(), config.interface.intro === 'short' ? 'short' : 'full', () => render(true))
  if (act === 'shaders' || act === 'play' || act === 'both') {
    playAfter = act === 'both'
    run(act === 'play' ? 'play' : 'shaders').catch(fail)
  }
  if (act === 'stop') {
    playAfter = false
    invoke('stop_process').catch(fail)
  }
  if (act === 'logs') invoke('open_logs').catch(fail)
  if (act === 'game') choose('gameDir').catch(fail)
  if (act === 'exe') choose('larpExe').catch(fail)
  if (act === 'essential') installEssential().catch(fail)
  if (act === 'install' || act === 'import') runtime(act, id ?? null).catch(fail)
})

app.addEventListener('input', event => {
  const el = event.target as HTMLInputElement
  if (el.id === 'filter') { filter = el.value; updateSettings() }
})

app.addEventListener('change', event => {
  const el = event.target as HTMLInputElement | HTMLSelectElement
  if (el.dataset.key) change(el.dataset.key, el.value)
  if (el.dataset.display) changeDisplay(el.dataset.display, el.value)
  if (el.dataset.launch) changeLaunch(el.dataset.launch, el.value)
})

// ---- Starting

async function start() {
  void listen<RuntimeProgress>('runtime-progress', ({ payload }) => {
    const line = $('#progress')
    if (line) line.textContent = payload.message
    installing = payload.message
    updatePlay()
  })
  void listen<LogLine[]>('process-log', ({ payload }) => addLog(payload))
  void listen<ProcessStatus>('process-status', ({ payload }) => {
    const before = running
    running = payload.active ? payload.kind : null
    share = payload.total ? (payload.done ?? 0) / payload.total : null
    status = payload.total ? `${payload.message} (${payload.done ?? 0} of ${payload.total})` : payload.message
    const next = !payload.active && !payload.failed && payload.kind === 'shaders' && playAfter
    if (!payload.active) playAfter = false
    updatePlay()
    if (running !== before) animate()
    if (next) run('play').catch(fail)
  })
  const boot = await invoke<Bootstrap>('bootstrap')
  ;({ config, definitions, preset, presets } = boot)
  picking = !preset
  version = boot.appVersion
  groups = groupsOf(definitions)
  sizes = definitions.find(d => d.key === 'resolution')?.choices ?? []
  applyTheme(themeOf(config.theme))

  const ready = Promise.all([
    invoke<Values>('load_settings', { dataDir: config.paths.dataDir }).then(saved => { values = saved }),
    checkGame(),
    loadRuntimes().catch(() => {}),
    // Takes a moment on a laptop that has to wake its second graphics card
    Promise.race([
      invoke<Hardware>('hardware_info').then(hw => {
        screen = hw.displayWidth && hw.displayHeight ? [hw.displayWidth, hw.displayHeight] : null
        gpu = { name: hw.gpu ?? 'Unknown', vram: hw.vramBytes ?? 0 }
        if ($('main') && (picking || page === 'Play' || page === 'Settings') && !filter) render()
      }),
      new Promise(done => setTimeout(done, 4000)),
    ]),
  ]).catch(e => { message = String(e) })

  await opening(ready, config.interface.intro, () => {
    shell()
    try {
      backdrop = new Backdrop($<HTMLCanvasElement>('#backdrop')!)
    } catch (e) {
      console.warn('No liquid background:', e)
    }
    paint()
    render(true)
    say(message || boot.notice || '')
  })
  for (const name of ['focus', 'blur']) addEventListener(name, animate)
  document.addEventListener('visibilitychange', animate)
  // Compares with the latest GitHub release; stays quiet if offline or none exists
  invoke<UpdateInfo>('check_update').then(info => {
    if (info.updateAvailable) { update = info.latestVersion.replace(/^v/, ''); render() }
  }).catch(() => {})
}

start().catch(e => { app.textContent = String(e) })
