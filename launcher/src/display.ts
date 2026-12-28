import type { LaunchOptions } from './types'

// The shapes of the sizes the engine lists (`resolution` in crates/larp-game/src/settings.rs).
const SHAPES: [string, number, number][] = [
  ['16:9', 16, 9], ['16:10', 16, 10], ['21:9', 21, 9], ['32:9', 32, 9], ['3:2', 3, 2], ['4:3', 4, 3],
]
const WIDE = ['21:9', '32:9']
export const AUTO = 'default'

export type Size = [number, number]
export const sizeOf = (text: string) => text.split('x').map(Number) as Size
export const pretty = (text: string) => text.replace('x', ' × ')

/** The shape of a size, within the same 3 % as the engine's own test. */
export function aspectOf([w, h]: Size): string | null {
  return SHAPES.find(([, x, y]) => Math.max(w * y, h * x) * 100 <= Math.min(w * y, h * x) * 103)?.[0] ?? null
}
export const isWide = ([w, h]: Size) => w * 9 > h * 16 * 1.1

/**
 * What the three rows show. With ultrawide on and no size chosen, the engine takes the screen's own size. A size of its
 * own choosing wins over that, but only one the game does not list itself: 16:9 sizes are therefore not offered then.
 */
export function displayState(launch: LaunchOptions, sizes: string[], screen: Size | null) {
  const chosen = launch.resolution === AUTO ? null : launch.resolution
  const aspect = chosen ? aspectOf(sizeOf(chosen)) ?? AUTO : AUTO
  const wide = launch.ultrawide || WIDE.includes(aspect)
  const aspects = SHAPES.map(([name]) => name).filter(name => WIDE.includes(name) === wide || name === aspect)
  const automatic = wide ? (screen ? `${screen[0]}x${screen[1]}` : null) : launch.console === 'series-x' ? '3840x2160' : '2560x1440'
  return { wide, aspect, aspects, automatic, resolution: launch.resolution, sizes: sizesOf(aspect, sizes) }
}

export const sizesOf = (aspect: string, sizes: string[]) => sizes.filter(size => aspectOf(sizeOf(size)) === aspect)

/** The largest size of a shape that the screen can show without shrinking it, or the smallest there is. */
export function bestSize(aspect: string, sizes: string[], screen: Size | null): string {
  const list = sizesOf(aspect, sizes)
  return (screen && list.find(size => sizeOf(size)[0] <= screen[0] && sizeOf(size)[1] <= screen[1])) || (screen ? list[list.length - 1] : list[0]) || AUTO
}

export function setUltrawide(launch: LaunchOptions, on: boolean, sizes: string[], screen: Size | null) {
  launch.ultrawide = on
  // An ultrawide screen needs no size: the engine takes the screen's.
  launch.resolution = on && !(screen && isWide(screen)) ? bestSize('21:9', sizes, screen) : AUTO
}

export function setAspect(launch: LaunchOptions, aspect: string, sizes: string[], screen: Size | null) {
  launch.resolution = aspect === AUTO ? AUTO : bestSize(aspect, sizes, screen)
}
