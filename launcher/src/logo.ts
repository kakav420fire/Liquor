// The Liquor artwork as the pixel grids it was drawn on, so it can take any theme's colours.

/** Width of each row of the bottle, in cells. It is symmetric, so this is also its outline when spun. */
export const BOTTLE = [3, 5, 7, 7, 5, 5, 7, 9, 11, 11, 11, 11, 9, 7, 5]
/** How far the bottle leans in the logo, clockwise. */
export const TILT = 24.6

/** Each letter: where it starts, then its rows from the top of the "l". */
const LETTERS: [number, string[]][] = [
  [0, ['#', '#', '#', '#', '#', '#', '#']],
  [2.47, ['#', '.', '#', '#', '#', '#', '#']],
  [4.65, ['', '', '.###.', '#...#', '#...#', '#...#', '.####', '....#', '....#']],
  [10.86, ['', '', '#...#', '#...#', '#...#', '#...#', '.###.']],
  [17.08, ['', '', '.###.', '#...#', '#...#', '#...#', '.###.']],
  [23.5, ['', '', '.###.', '#...#', '#....', '#....', '#....']],
]
export const WORD_WIDTH = 28.5

/** The cells of the word, as [x, y] from its top left. */
export const WORD: [number, number][] = LETTERS.flatMap(([left, rows]) =>
  rows.flatMap((row, y) => [...row].flatMap((c, x): [number, number][] => (c === '#' ? [[left + x, y]] : []))))

const rect = (x: number, y: number, w: number) => `M${x} ${y}h${w}v1.03h-${w}z`
const paint = (id: string) =>
  `<defs><linearGradient id="${id}"><stop stop-color="var(--g1)"/><stop offset=".5" stop-color="var(--g2)"/><stop offset="1" stop-color="var(--g3)"/></linearGradient></defs>`

export const wordmark = () => `<svg class="wordmark" viewBox="0 0 ${WORD_WIDTH} 9.03" role="img" aria-label="Liquor">${paint('word')}
  <path fill="url(#word)" d="${WORD.map(([x, y]) => rect(x, y, 1.03)).join('')}"/></svg>`

export const bottleMark = () => `<svg class="mark" viewBox="-1 -1 13 17" aria-hidden="true">${paint('mark')}
  <path fill="url(#mark)" transform="rotate(${TILT} 5.5 7.5)" d="${BOTTLE.map((w, y) => rect((11 - w) / 2, y, w)).join('')}"/></svg>`

const ICONS: Record<string, string[]> = {
  Play: ['.##.......', '.####.....', '.######...', '.########.', '.#########', '.#########', '.########.', '.######...', '.####.....', '.##.......'],
  Settings: ['..##......', '##..######', '##..######', '..##......', '......##..', '######..##', '######..##', '......##..', '..........', '##########'],
  Launcher: ['....##....', '....##....', '...####...', '..######..', '.########.', '.##.#####.', '.##.#####.', '.###..###.', '..######..', '...####...'],
  Runtimes: ['##########', '#........#', '##########', '..........', '##########', '#........#', '##########', '..........', '##########', '##########'],
  PC: ['##########', '#........#', '#........#', '#........#', '#........#', '##########', '....##....', '....##....', '..######..', '..........'],
  Console: ['..........', '.########.', '##########', '##.####.##', '#...##.#.#', '##.####.##', '##########', '###....###', '##......##', '..........'],
  Logs: ['##########', '..........', '#######...', '..........', '#########.', '..........', '#####.....', '..........', '########..', '##########'],
}
export const icon = (name: string) => `<svg class="icon" viewBox="0 0 10 10" aria-hidden="true"><path fill="currentColor" d="${
  ICONS[name].flatMap((row, y) => [...row].map((c, x) => (c === '#' ? rect(x, y, 1.03) : ''))).join('')}"/></svg>`
