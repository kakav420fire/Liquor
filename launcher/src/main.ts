import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import type { Bootstrap, Config, Definition, LogLine, Package, ProcessStatus, RuntimeProgress, SetupCheck, UpdateInfo, Values } from './types'
import './app.css'

type Page = 'Play' | 'Settings' | 'Runtimes' | 'Logs'
let page: Page = 'Play'
let config: Config
let definitions: Definition[] = []
let values: Values = {}
let packages: Package[] = []
let version = ''
let update = ''
let message = ''
let gameNote = ''
let filter = ''
let busy = false
let saving: Promise<unknown> = Promise.resolve()

let running = false
let playAfter = false
let status = ''

const MAX_LOG_LINES = 8000
let logLines: string[] = []

const app = document.querySelector<HTMLDivElement>('#app')!
const esc = (s: unknown) => String(s ?? '').replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`)
const fail = (e: unknown) => { message = String(e); render() }

function play(): string {
  const button = (act: string, label: string) => `<button data-act="${act}" ${running ? 'disabled' : ''}>${label}</button>`
  return `<h1>Play</h1>
    <div class="row">
      <div><b>Game folder</b><p>${esc(config.paths.gameDir || 'Not selected')}</p><p>${esc(gameNote)}</p></div>
      <button data-act="game">Select folder</button>
    </div>
    <div class="actions">${button('shaders', 'Prepare shaders')}${button('play', 'Play')}${button('both', 'Prepare shaders and play')}${
      running ? '<button data-act="stop">Stop</button>' : ''}</div>
    <p role="status">${esc(status)}</p>`
}

function setting(d: Definition): string {
  const value = values[d.key] ?? 'default'
  const choices = [...new Set(['default', ...d.choices, value])]
  const control = d.choices.length
    ? `<select data-key="${esc(d.key)}">${choices.map(c =>
        `<option value="${esc(c)}" ${c === value ? 'selected' : ''}>${esc(c === 'default' && d.defaultDetail ? `default (${d.defaultDetail})` : c)}</option>`).join('')}</select>`
    : `<input data-key="${esc(d.key)}" value="${esc(value)}">`
  return `<label class="row" data-search="${esc(`${d.label} ${d.key}`.toLowerCase())}">
    <div><b>${esc(d.label)}</b><p>${esc(d.description)}</p></div>${control}</label>`
}

function settings(): string {
  const group = (advanced: boolean) => definitions.filter(d => d.advanced === advanced).map(setting).join('')
  return `<h1>Settings</h1>
    <input id="filter" type="search" placeholder="Search settings" value="${esc(filter)}">
    ${group(false)}<h2>Untested</h2>${group(true)}`
}

function runtimes(): string {
  return `<h1>Runtimes</h1>
    <div class="row">
      <div><b>Engine (liquor.exe)</b><p>${esc(config.paths.larpExe || 'Not selected')}</p></div>
      <button data-act="exe">Select file</button>
    </div>
    <div class="actions"><button data-act="install" ${busy ? 'disabled' : ''}>Install all</button></div>
    <p id="progress"></p>
    ${packages.map(p => `<div class="row">
      <div><b>${esc(p.title)}</b><p>${esc(p.detail)}</p><p>${esc(p.status)}</p></div>
      <div class="actions">
        <button data-act="install" data-id="${esc(p.id)}" ${busy ? 'disabled' : ''}>Install</button>
        <button data-act="import" data-id="${esc(p.id)}" ${busy ? 'disabled' : ''}>Import files</button>
      </div></div>`).join('')}`
}

function logs(): string {
  return `<h1>Logs</h1>
    <div class="actions"><button data-act="logs">Open logs folder</button></div>
    <pre id="log" tabindex="0" aria-label="Log output">${esc(logLines.join(''))}</pre>`
}

const atEnd = (el: HTMLElement) => el.scrollHeight - el.scrollTop - el.clientHeight < 40

// Follows new lines unless the reader has scrolled up
function addLog(lines: LogLine[]) {
  const added = lines.map(line => `[${line.source}] ${line.text}\n`)
  logLines = logLines.concat(added)
  const over = logLines.length > MAX_LOG_LINES
  if (over) logLines = logLines.slice(-MAX_LOG_LINES)
  const el = document.querySelector<HTMLElement>('#log')
  if (!el) return
  const follow = atEnd(el)
  if (over) el.textContent = logLines.join('')
  else el.append(added.join(''))
  if (follow) el.scrollTop = el.scrollHeight
}

function applyFilter() {
  const q = filter.trim().toLowerCase()
  document.querySelectorAll<HTMLElement>('[data-search]').forEach(row => (row.hidden = !row.dataset.search!.includes(q)))
}

function render() {
  const scroll = document.querySelector('main')?.scrollTop ?? 0
  const oldLog = document.querySelector<HTMLElement>('#log')
  const logScroll = oldLog && !atEnd(oldLog) ? oldLog.scrollTop : null
  app.innerHTML = `<header data-tauri-drag-region>
      <strong data-tauri-drag-region>Liquor</strong>
      <nav>${(['Play', 'Settings', 'Runtimes', 'Logs'] as Page[]).map(p =>
        `<button data-page="${p}" ${p === page ? 'aria-current="page"' : ''}>${p}</button>`).join('')}</nav>
      <span class="version">v${esc(version)}${update ? ` (v${esc(update)} available)` : ''}</span>
      <button data-win="minimize" aria-label="Minimize">–</button>
      <button data-win="toggleMaximize" aria-label="Maximize">□</button>
      <button data-win="close" aria-label="Close">×</button>
    </header>
    <main>${message ? `<p class="message" role="status">${esc(message)}</p>` : ''}${
      page === 'Play' ? play() : page === 'Settings' ? settings() : page === 'Logs' ? logs() : runtimes()}</main>`
  document.querySelector('main')!.scrollTop = scroll
  const log = document.querySelector<HTMLElement>('#log')
  if (log) log.scrollTop = logScroll ?? log.scrollHeight
  applyFilter()
}

async function loadRuntimes() {
  packages = await invoke<Package[]>('runtime_status', { larpExe: config.paths.larpExe })
  render()
}

async function checkGame() {
  if (!config.paths.gameDir) return
  const check = await invoke<SetupCheck>('check_game_folder', { gameDir: config.paths.gameDir })
  gameNote = check.detail
  render()
}

async function run(kind: 'shaders' | 'play') {
  await saving
  message = ''
  running = true
  status = 'Starting…'
  render()
  try {
    await invoke('start_process', { config, kind, changes: {}, benchmark: false })
  } catch (e) {
    running = playAfter = false
    status = ''
    throw e
  }
}

async function choose(key: 'gameDir' | 'larpExe') {
  const chosen = await open(key === 'gameDir'
    ? { directory: true, title: 'Select game folder' }
    : { title: 'Select liquor.exe', filters: [{ name: 'Program', extensions: ['exe'] }] })
  if (typeof chosen !== 'string') return
  config.paths[key] = chosen
  await invoke('save_config', { config })
  message = ''
  render()
  await (key === 'gameDir' ? checkGame() : loadRuntimes())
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
  message = ''
  render()
  try {
    packages = act === 'import'
      ? await invoke<Package[]>('import_runtime', { larpExe, id, files })
      : await invoke<Package[]>('install_runtimes', { larpExe, id })
    message = 'Runtime files installed.'
  } finally {
    busy = false
    render()
  }
}

app.addEventListener('click', event => {
  const el = (event.target as HTMLElement).closest('button')
  if (!el) return
  const { page: next, win, act, id } = el.dataset
  if (win) void getCurrentWindow()[win as 'minimize' | 'toggleMaximize' | 'close']()
  if (next) {
    page = next as Page
    message = ''
    render()
    document.querySelector('main')!.scrollTop = 0
    if (page === 'Runtimes') loadRuntimes().catch(fail)
  }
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
  if (act === 'install' || act === 'import') runtime(act, id ?? null).catch(fail)
})

app.addEventListener('input', event => {
  const el = event.target as HTMLInputElement
  if (el.id === 'filter') { filter = el.value; applyFilter() }
})

// Each change is written to settings.ini straight away, one write at a time
app.addEventListener('change', event => {
  const el = event.target as HTMLInputElement | HTMLSelectElement
  const key = el.dataset.key
  if (!key) return
  const changes = { [key]: el.value.trim() || 'default' }
  saving = saving.then(async () => {
    values = await invoke<Values>('save_settings', { dataDir: config.paths.dataDir, changes })
  }).catch(e => { fail(e) })
})

async function start() {
  void listen<RuntimeProgress>('runtime-progress', ({ payload }) => {
    const line = document.querySelector('#progress')
    if (line) line.textContent = payload.message
  })
  void listen<LogLine[]>('process-log', ({ payload }) => addLog(payload))
  await listen<ProcessStatus>('process-status', ({ payload }) => {
    running = payload.active
    status = payload.total ? `${payload.message} (${payload.done ?? 0} of ${payload.total})` : payload.message
    const next = !payload.active && !payload.failed && payload.kind === 'shaders' && playAfter
    if (!payload.active) playAfter = false
    if (page === 'Play') render()
    if (next) run('play').catch(fail)
  })
  const boot = await invoke<Bootstrap>('bootstrap')
  ;({ config, definitions } = boot)
  version = boot.appVersion
  message = boot.notice ?? ''
  render()
  values = await invoke<Values>('load_settings', { dataDir: config.paths.dataDir })
  render()
  checkGame().catch(fail)
  // Compares with the latest GitHub release; stays quiet if offline or none exists
  invoke<UpdateInfo>('check_update').then(info => {
    if (info.updateAvailable) { update = info.latestVersion.replace(/^v/, ''); render() }
  }).catch(() => {})
}

start().catch(e => { app.textContent = String(e) })
