// The slow liquid behind the pages: drawn small and scaled up, so it has the logo's pixels and costs next to nothing.
const PIXEL = 5
const FRAME_MS = 1000 / 30

const VERTEX = `#version 300 es
void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(p*2.-1.,0.,1.);}`

const FRAGMENT = `#version 300 es
precision highp float;
uniform vec2 size,mouse;uniform float t,energy;uniform vec3 c0,c1,c2;out vec4 o;
float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
 return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
float fbm(vec2 p){return .55*noise(p)+.3*noise(p*2.1+7.)+.15*noise(p*4.3+19.);}
float bayer(vec2 p){ivec2 i=ivec2(p)&3;int m[16]=int[16](0,8,2,10,12,4,14,6,3,11,1,9,15,7,13,5);return (float(m[i.x+i.y*4])+.5)/16.;}
void main(){
 vec2 p=gl_FragCoord.xy,u=p/size;float a=size.x/size.y;vec2 q=vec2(u.x*a,u.y);
 vec2 w=vec2(fbm(q*1.6+t*.05),fbm(q*1.6+5.-t*.04));
 float f=fbm(q*1.3+w*1.9+vec2(t*.03,-t*.05));
 float near=exp(-9.*dot(q-vec2(mouse.x*a,mouse.y),q-vec2(mouse.x*a,mouse.y)));
 // Deepest at the bottom and right, away from the text.
 float v=smoothstep(.42,.95,f+.34*(1.-u.y)*(.35+u.x)+near*.16+energy*.1);
 float steps=5.;v=floor(v*steps+bayer(p))/steps;
 float g=clamp(u.x*.8+w.x*.5-.1,0.,1.);
 vec3 c=g<.5?mix(c0,c1,g*2.):mix(c1,c2,g*2.-1.);
 float alpha=v*(.2+.1*energy);o=vec4(c*alpha,alpha);
}`

export type Colors = [number[], number[], number[]]

export class Backdrop {
  private gl: WebGL2RenderingContext | null
  private at: (name: string) => WebGLUniformLocation | null = () => null
  private frame = 0
  private last = 0
  private time = 40
  private mouse = [0.7, 0.3]
  private target = [0.7, 0.3]
  private colors: Colors = [[1, 1, 1], [1, 1, 1], [1, 1, 1]]
  private energy = 0
  /** Faster and brighter while the engine is preparing shaders. */
  busy = false

  constructor(private canvas: HTMLCanvasElement) {
    const gl = (this.gl = canvas.getContext('webgl2', { alpha: true, antialias: false, powerPreference: 'low-power' }))
    if (!gl) return
    const program = compile(gl, VERTEX, FRAGMENT)
    gl.useProgram(program)
    this.at = name => gl.getUniformLocation(program, name)
    addEventListener('resize', () => this.resize())
    addEventListener('pointermove', e => { this.target = [e.clientX / innerWidth, 1 - e.clientY / innerHeight] })
    this.resize()
  }

  setColors(colors: Colors) {
    this.colors = colors
    this.draw()
  }

  run(on: boolean) {
    cancelAnimationFrame(this.frame)
    if (!on || !this.gl) return
    const tick = (now: number) => {
      this.frame = requestAnimationFrame(tick)
      const passed = now - this.last
      if (passed < FRAME_MS - 2) return
      this.last = now
      const dt = Math.min(passed, 100) / 1000
      this.energy += ((this.busy ? 1 : 0) - this.energy) * dt * 2
      this.time += dt * (1 + this.energy * 4)
      this.mouse = this.mouse.map((v, i) => v + (this.target[i] - v) * dt * 3)
      this.draw()
    }
    this.frame = requestAnimationFrame(tick)
  }

  private resize() {
    this.canvas.width = Math.ceil(innerWidth / PIXEL)
    this.canvas.height = Math.ceil(innerHeight / PIXEL)
    this.draw()
  }

  private draw() {
    const { gl, canvas, at } = this
    if (!gl) return
    gl.viewport(0, 0, canvas.width, canvas.height)
    gl.uniform2f(at('size'), canvas.width, canvas.height)
    gl.uniform2f(at('mouse'), this.mouse[0], this.mouse[1])
    gl.uniform1f(at('t'), this.time)
    gl.uniform1f(at('energy'), this.energy)
    this.colors.forEach((c, i) => gl.uniform3fv(at(`c${i}`), c))
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }
}

export function compile(gl: WebGL2RenderingContext, vertex: string, fragment: string): WebGLProgram {
  const program = gl.createProgram()!
  for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
    const shader = gl.createShader(type)!
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? 'shader')
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? 'program')
  return program
}
