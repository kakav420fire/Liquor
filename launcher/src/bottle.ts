import { BOTTLE, TILT } from './logo'

const FINE = 4
const W = 11 * FINE
const H = BOTTLE.length * FINE
const ANGLE = (TILT * Math.PI) / 180

/**
 * The bottle on the Play page. What is in it stays level while the bottle leans, sloshes when the pointer passes, and
 * shows how far shader preparation is.
 */
export class Bottle {
  private g: CanvasRenderingContext2D
  private inside: { x: number; y: number; across: number; down: number; edge: boolean }[] = []
  private depths: number[]
  private frame = 0
  private last = 0
  private time = 0
  private slope = 0
  private speed = 0
  private wave = 1
  private bubbles: { across: number; down: number; speed: number }[] = []
  goal = 0.62
  colors: number[][] = [[255, 255, 255], [255, 255, 255], [255, 255, 255]]

  constructor(readonly canvas: HTMLCanvasElement, public level = 0) {
    canvas.width = W
    canvas.height = H
    this.g = canvas.getContext('2d')!
    const holds = (x: number, y: number) => {
      const row = BOTTLE[Math.floor(y / FINE)]
      return y >= 0 && row !== undefined && Math.abs(x + 0.5 - W / 2) < (row * FINE) / 2
    }
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      if (!holds(x, y)) continue
      const [dx, dy] = [x + 0.5 - W / 2, y + 0.5 - H / 2]
      this.inside.push({
        x, y,
        across: dx * Math.cos(ANGLE) - dy * Math.sin(ANGLE),
        down: dx * Math.sin(ANGLE) + dy * Math.cos(ANGLE),
        edge: ![[1, 0], [-1, 0], [0, 1], [0, -1]].every(([i, j]) => holds(x + i, y + j)),
      })
    }
    this.depths = this.inside.map(p => p.down).sort((a, b) => b - a)
    canvas.addEventListener('pointermove', e => this.push(e.movementX * 0.012))
    canvas.addEventListener('pointerdown', () => { this.push(this.slope > 0 ? -0.9 : 0.9); this.wave = 3 })
  }

  push(force: number) {
    this.speed = Math.max(-4, Math.min(4, this.speed + force))
  }

  run(on: boolean) {
    cancelAnimationFrame(this.frame)
    if (!on) {
      this.level = this.goal
      this.slope = 0
      this.draw()
      return
    }
    const tick = (now: number) => {
      if (!this.canvas.isConnected) return
      this.frame = requestAnimationFrame(tick)
      const dt = Math.min((now - this.last) / 1000, 0.04)
      if (dt < 0.012) return
      this.last = now
      this.time += dt
      this.speed += (-38 * this.slope - 1.7 * this.speed) * dt
      this.slope += this.speed * dt
      this.level += (this.goal - this.level) * Math.min(1, dt * 1.8)
      this.wave += (0.8 + Math.abs(this.speed) * 0.6 - this.wave) * dt * 2
      this.draw(dt)
    }
    this.frame = requestAnimationFrame(tick)
  }

  private draw(dt = 0) {
    const image = this.g.createImageData(W, H)
    const surface = this.depths[Math.min(this.depths.length - 1, Math.floor(this.level * this.depths.length))]
    const top = (across: number) => surface + across * this.slope
      + this.wave * (0.6 * Math.sin(across * 0.28 + this.time * 3.1) + 0.4 * Math.sin(across * 0.55 - this.time * 4.3))
    if (this.bubbles.length < 9 && Math.random() < dt * 5) {
      this.bubbles.push({ across: (Math.random() - 0.5) * 26, down: H / 2, speed: 7 + Math.random() * 12 })
    }
    this.bubbles = this.bubbles.filter(b => (b.down -= b.speed * dt) > top(b.across) + 1)
    for (const p of this.inside) {
      const at = (p.y * W + p.x) * 4
      const mix = Math.max(0, Math.min(1, p.across / 44 + 0.5)) * 2
      const [a, b] = mix < 1 ? [this.colors[0], this.colors[1]] : [this.colors[1], this.colors[2]]
      const depth = p.down - top(p.across)
      const bubble = this.bubbles.some(b => Math.abs(b.across - p.across) < 1 && Math.abs(b.down - p.down) < 1)
      const light = depth < 0 ? 1 : depth < 1.4 || bubble ? 1.35 : p.x < W / 2 - 9 && !p.edge ? 1.1 : 1 - Math.min(0.3, depth / 150)
      for (let i = 0; i < 3; i++) image.data[at + i] = (a[i] + (b[i] - a[i]) * (mix % 1)) * light
      image.data[at + 3] = depth >= 0 ? 255 : p.edge ? 130 : 26
    }
    this.g.putImageData(image, 0, 0)
  }
}
