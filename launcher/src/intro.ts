import { compile, type Colors } from './backdrop'
import { BOTTLE, TILT, WORD, WORD_WIDTH } from './logo'

// The opening animation, in seconds: a tunnel of pixels pours into a spinning bottle, the bottle fills, shakes and
// bursts into the name, and liquid floods the window and drains off the launcher. It covers the launcher's own loading:
// the flood stays up until that is done.
const BURST = 2.75
const FLOOD = 4.3
const COVERED = 5.1
const END = 6.2

const PARTICLES = `#version 300 es
precision highp float;
layout(location=0) in vec4 bottle;layout(location=1) in vec3 word;layout(location=2) in vec4 seed;
uniform float T,aspect,px;uniform vec3 c0,c1,c2;
out vec4 tint;out float big;
const float B=${BURST};
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,s,-s,c);}
vec3 ramp(float x){x=clamp(x,0.,1.)*2.;return x<1.?mix(c0,c1,x):mix(c1,c2,x-1.);}
float ease(float k){k=clamp(k,0.,1.);return k*k*k*(k*(k*6.-15.)+10.);}
void main(){
 float charge=smoothstep(1.9,B,T),tb=max(0.,T-B);
 // The tunnel
 float z=fract(seed.z+(.2*T+.42*T*T)*(.6+.6*seed.y)),d=mix(3.4,.1,z),turn=seed.x*6.2832+T*1.1+z*1.4;
 vec2 tunnel=mix(.2,1.6,sqrt(seed.y))*vec2(cos(turn),sin(turn))/d;
 float tunnelLight=smoothstep(0.,.4,z)*smoothstep(1.,.9,z)*smoothstep(0.,.6,T);
 // The bottle
 vec3 b=bottle.xyz;b.xz=rot(T*1.7+charge*charge*11.)*b.xz;
 float cell=.076*(1.-.3*charge*charge*charge);
 vec2 stand=rot(${((-TILT * Math.PI) / 180).toFixed(4)})*(b.xy*cell/(1.+b.z*.032));
 stand+=(fract(sin(vec2(seed.x,seed.y)*917.+floor(T*60.))*4375.)-.5)*.05*charge*charge;
 float formed=ease((T-.8-.55*(bottle.y+7.5)/15.-.2*seed.w)/.75);
 vec2 p=rot((1.-formed)*2.8)*mix(tunnel,stand,formed);
 vec2 level=stand/cell;
 float wet=smoothstep(.3,-.3,level.y-mix(-9.,7.,smoothstep(1.35,2.45,T))-.6*sin(level.x*.8+T*9.)-.3*sin(level.x*1.9-T*13.));
 // Only the near side is bright, and each pixel a little differently, or it would melt into one flat shape.
 float near=smoothstep(1.5,-3.5,b.z)*bottle.w,grain=.35+.65*seed.x,side=.75+.45*dot(normalize(b.xz+1e-3),vec2(-.7,-.7));
 float bottleLight=mix(.004+.1*near,.007+.5*near*side,wet)*grain*(1.+1.6*charge*charge);
 float light=mix(tunnelLight*.85,bottleLight,formed);
 float size=mix(.0075/d,cell*.3,formed);
 vec3 color=mix(ramp(seed.x),ramp(level.x/12.+.5),formed);
 if(T>B){
  vec2 out_=normalize(p+(seed.xy-.5)*.16);
  float far=(1.-exp(-3.6*tb))*(.2+2.3*seed.y*seed.y+.35*seed.z);
  vec2 e=p+rot(1.5*tb*(seed.x-.5))*out_*far;e.y-=.16*tb*tb;
  float emberLight=.55*exp(-1.5*tb)*(.4+.6*fract(seed.w*7.+T*(1.+seed.x*3.)));
  vec2 q=word.xy*.062;
  float k=word.z*ease((T-2.9-.26*(word.x/${WORD_WIDTH.toFixed(1)}+.5)-.12*seed.x)/.68);
  p=q+rot((1.-k)*1.7)*(e-q)*(1.-k);
  float glint=exp(-pow((word.x*.7+word.y*.5+16.-(T-3.78)*56.)/2.2,2.));
  light=mix(emberLight,.62+1.5*glint,k);
  size=mix(cell*.3*(1.-.5*min(1.,tb)),.062/12.*1.06,k);
  color=mix(color,ramp(word.x/${WORD_WIDTH.toFixed(1)}+.5),k);
 }
 gl_Position=vec4(p.x/aspect,p.y,0.,1.);
 big=max(size*px*.5,1.);gl_PointSize=big;tint=vec4(color,light);
}`

const PIXELS = `#version 300 es
precision highp float;in vec4 tint;in float big;out vec4 o;
void main(){vec2 g=abs(gl_PointCoord-.5);float rim=big>5.?1.-.55*step(.4,max(g.x,g.y)):1.;o=vec4(tint.rgb*tint.a*rim,1.);}`

const SCREEN = `#version 300 es
void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(p*2.-1.,0.,1.);}`

const BLUR = `#version 300 es
precision highp float;uniform sampler2D image;uniform vec2 size,way;out vec4 o;
void main(){vec2 u=gl_FragCoord.xy/size,s=way/size;vec3 c=texture(image,u).rgb*.2;
 c+=(texture(image,u+s*1.4).rgb+texture(image,u-s*1.4).rgb)*.22;
 c+=(texture(image,u+s*3.3).rgb+texture(image,u-s*3.3).rgb)*.13;
 c+=(texture(image,u+s*5.2).rgb+texture(image,u-s*5.2).rgb)*.05;o=vec4(c,1.);}`

const FINISH = `#version 300 es
precision highp float;
uniform sampler2D scene,glow,haze;uniform vec2 size;uniform float T,clock;uniform vec3 c0,c1,c2,ground;out vec4 o;
const float B=${BURST};
float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
vec3 ramp(float x){x=clamp(x,0.,1.)*2.;return x<1.?mix(c0,c1,x):mix(c1,c2,x-1.);}
vec3 light(vec2 u){return texture(scene,u).rgb+texture(glow,u).rgb*.85+texture(haze,u).rgb*.75;}
float wave(float x,float k){return k*(.035*sin(x*5.+clock*3.4)+.022*sin(x*11.-clock*4.7)+.012*sin(x*23.+clock*7.));}
void main(){
 vec2 u=gl_FragCoord.xy/size;float a=size.x/size.y;vec2 q=(u*2.-1.)*vec2(a,1.);float d=length(q);vec2 n=q/max(d,1e-4);
 float tb=T-B,after=step(0.,tb),charge=smoothstep(1.7,B,T)*(1.-after);
 // The burst bends the picture as it passes, and splits its colours.
 float ring=after*exp(-pow((d-tb*2.6)/.075,2.))*exp(-2.6*max(tb,0.));
 float kick=after*exp(-5.*max(tb,0.));
 vec2 shake=vec2(sin(clock*91.),cos(clock*77.))*(.012*kick+.004*charge*charge);
 vec2 to=u+shake-n*ring*.075/vec2(a,1.);
 vec2 split=n*(.0012+.02*ring+.014*kick+.004*charge)/vec2(a,1.);
 vec3 c=vec3(light(to+split).r,light(to).g,light(to-split).b);
 // Light rushing past in the tunnel
 float lane=floor((atan(q.y,q.x)/6.2832+.5)*150.),rush=smoothstep(.1,1.,T)*(1.-smoothstep(1.2,2.,T));
 float streak=pow(fract(hash(vec2(lane,3.))+.35*log(d+.03)-T*(.7+hash(vec2(lane,9.)))),14.);
 c+=ramp(hash(vec2(lane,5.)))*streak*rush*.4*smoothstep(.08,.7,d);
 // Rays from the bottle while it is about to go
 float ray=pow(.5+.5*sin(atan(q.y,q.x)*9.+sin(clock*2.)*2.),3.)*.6+.4*pow(.5+.5*sin(atan(q.y,q.x)*17.-clock*5.),4.);
 c+=c1*charge*charge*(.1/(d+.12)+.5*ray*exp(-1.6*d));
 c+=mix(c1,vec3(1.),.35)*(ring*.55+kick*.8*exp(-.6*d));
 c=1.-exp(-1.35*c);
 c+=ground*(1.-.45*d*d/(1.+a*a))+(hash(gl_FragCoord.xy+clock)-.5)*.012;
 float alpha=1.;
 // The flood, in the logo's pixels
 float block=max(2.,floor(size.y/170.)),fill=smoothstep(${FLOOD.toFixed(2)},${COVERED.toFixed(2)},T),drain=smoothstep(${(COVERED + 0.05).toFixed(2)},${(END - 0.05).toFixed(2)},T);
 if(fill>0.){
  vec2 g=(floor(gl_FragCoord.xy/block)+.5)*block/size;
  float x=g.x*a,surge=1.-abs(2.*fill-1.)+step(.0001,drain)*1.4*sin(drain*3.1416);
  float top=drain>0.?mix(1.2,-.2,drain*drain*(3.-2.*drain)):mix(-.2,1.2,fill);
  top+=wave(x,1.+2.2*surge);
  float depth=top-g.y;
  if(depth>0.){
   float bands=floor((g.y*1.3+.12*sin(x*3.+clock*1.3)+.08*sin(x*7.-clock*2.+g.y*5.))*9.)/9.;
   vec3 l=ramp(g.x*.75+.12+.18*sin(bands*4.+clock*.7))*(.8+.2*sin(bands*7.+clock));
   for(int i=0;i<3;i++){
    float s=float(i),cells=9.+6.*s;vec2 r=vec2(x*cells/2.,g.y*cells/2.-clock*(1.4+s*.5)),id=floor(r);
    vec2 f=fract(r)-.5-(vec2(hash(id+s),hash(id+s+31.))-.5)*.5;
    float size_=.08+.16*hash(id+s+57.);l+=step(length(f),size_)*step(.55,hash(id+s+77.))*.16;
   }
   l=mix(l,mix(c2,vec3(1.),.6),step(depth,block*2.2/size.y));
   c=l;
  }else if(drain>0.||T>=${COVERED.toFixed(2)}){alpha=0.;c=vec3(0.);}
 }
 o=vec4(clamp(c,0.,1.)*alpha,alpha);
}`

/** Shuffled the same way each time, so the pixels of the bottle land all over the word. */
function shuffled<T>(list: T[]): T[] {
  let state = 9
  for (let i = list.length - 1; i > 0; i--) {
    state = (state * 48271) % 2147483647
    const j = state % (i + 1)
    ;[list[i], list[j]] = [list[j], list[i]]
  }
  return list
}

function points() {
  const voxels: number[][] = []
  BOTTLE.forEach((width, row) => {
    const r = width / 2
    for (let s = 0; s < 3; s++) for (let x = -r + 1 / 6; x < r; x += 1 / 3) for (let z = -r + 1 / 6; z < r; z += 1 / 3) {
      const from = Math.hypot(x, z)
      if (from <= r) voxels.push([x, 7.5 - row - (s + 0.5) / 3, z, from > r - 0.5 ? 1 : 0])
    }
  })
  const letters = WORD.flatMap(([x, y]) => Array.from({ length: 144 }, (_, i) =>
    [x + ((i % 12) + 0.5) / 12 - WORD_WIDTH / 2, 4.5 - y - (Math.floor(i / 12) + 0.5) / 12, 1]))
  shuffled(voxels)
  const data = new Float32Array(voxels.length * 11)
  voxels.forEach((voxel, i) => data.set([...voxel, ...(letters[i] ?? [0, 0, 0]), Math.random(), Math.random(), Math.random(), Math.random()], i * 11))
  return { data, count: voxels.length }
}

export interface IntroOptions {
  canvas: HTMLCanvasElement
  colors: Colors
  ground: number[]
  /** Leaves out what comes before the burst. */
  short: boolean
  /** The launcher's own loading, which the flood waits for. */
  ready: Promise<unknown>
  /** The window is covered: what is under it may change. */
  onCovered: () => void
}

/** Plays it once. Rejects when this PC cannot draw it; any key or click hurries it on. */
export async function playIntro({ canvas, colors, ground, short, ready, onCovered }: IntroOptions): Promise<void> {
  const gl = canvas.getContext('webgl2', { alpha: true, antialias: false, powerPreference: 'high-performance' })
  if (!gl || !gl.getExtension('EXT_color_buffer_float')) throw new Error('WebGL 2 is not available')
  const scale = Math.min(devicePixelRatio, 1.5, 1440 / innerHeight)
  const w = (canvas.width = Math.max(1, Math.round(innerWidth * scale)))
  const h = (canvas.height = Math.max(1, Math.round(innerHeight * scale)))

  const programs = { points: compile(gl, PARTICLES, PIXELS), blur: compile(gl, SCREEN, BLUR), finish: compile(gl, SCREEN, FINISH) }
  const use = (program: WebGLProgram, target: Target | null, values: Record<string, number | number[]>) => {
    gl.useProgram(program)
    gl.bindFramebuffer(gl.FRAMEBUFFER, target?.buffer ?? null)
    gl.viewport(0, 0, target?.w ?? w, target?.h ?? h)
    for (const [name, value] of Object.entries(values)) {
      const at = gl.getUniformLocation(program, name)
      if (typeof value === 'number') gl.uniform1f(at, value)
      else if (value.length === 2) gl.uniform2fv(at, value)
      else gl.uniform3fv(at, value)
    }
  }
  type Target = { buffer: WebGLFramebuffer; texture: WebGLTexture; w: number; h: number }
  const target = (part: number): Target => {
    const [tw, th] = [Math.max(1, Math.round(w / part)), Math.max(1, Math.round(h / part))]
    const texture = gl.createTexture()!
    gl.bindTexture(gl.TEXTURE_2D, texture)
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA16F, tw, th)
    for (const [key, value] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) {
      gl.texParameteri(gl.TEXTURE_2D, key, value)
    }
    const buffer = gl.createFramebuffer()!
    gl.bindFramebuffer(gl.FRAMEBUFFER, buffer)
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0)
    return { buffer, texture, w: tw, h: th }
  }
  const scene = target(1), glow = [target(4), target(4)], haze = [target(16), target(16)]
  const { data, count } = points()
  const dots = gl.createVertexArray(), empty = gl.createVertexArray()
  gl.bindVertexArray(dots)
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW)
  ;[[4, 0], [3, 4], [4, 7]].forEach(([length, from], i) => {
    gl.enableVertexAttribArray(i)
    gl.vertexAttribPointer(i, length, gl.FLOAT, false, 44, from * 4)
  })
  gl.blendFunc(gl.ONE, gl.ONE)

  const blur = (from: Target, [first, second]: Target[]) => {
    for (const [source, to, way] of [[from, first, [1, 0]], [first, second, [0, 1]]] as [Target, Target, number[]][]) {
      gl.bindTexture(gl.TEXTURE_2D, source.texture)
      use(programs.blur, to, { size: [to.w, to.h], way })
      gl.drawArrays(gl.TRIANGLES, 0, 3)
    }
  }
  const [c0, c1, c2] = colors
  const draw = (T: number, clock: number) => {
    const flooded = T >= COVERED
    gl.activeTexture(gl.TEXTURE0)
    if (!flooded) {
      gl.bindVertexArray(dots)
      use(programs.points, scene, { T, aspect: w / h, px: h, c0, c1, c2 })
      gl.clearColor(0, 0, 0, 1)
      gl.clear(gl.COLOR_BUFFER_BIT)
      gl.enable(gl.BLEND)
      gl.drawArrays(gl.POINTS, 0, count)
      gl.disable(gl.BLEND)
      gl.bindVertexArray(empty)
      blur(scene, glow)
      blur(glow[1], haze)
    }
    use(programs.finish, null, { T, clock, size: [w, h], c0, c1, c2, ground })
    ;[scene, glow[1], haze[1]].forEach((t, i) => {
      gl.activeTexture(gl.TEXTURE0 + i)
      gl.bindTexture(gl.TEXTURE_2D, t.texture)
      gl.uniform1i(gl.getUniformLocation(programs.finish, ['scene', 'glow', 'haze'][i]), i)
    })
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }

  let loaded = false
  void ready.finally(() => { loaded = true })
  let hurry = false
  const skip = () => { hurry = true }
  const events = ['pointerdown', 'keydown'] as const
  events.forEach(name => addEventListener(name, skip))
  try {
    await new Promise<void>((resolve, reject) => {
      let T = short ? BURST : 0, last = 0, slow = 0, covered = false
      const step = (now: number) => {
        if (gl.isContextLost()) return reject(new Error('The graphics context was lost'))
        // A stall, such as the window appearing, must not skip a part of it.
        const passed = last ? (now - last) / 1000 : 0
        last = now
        slow = passed > 0.05 ? slow + 1 : Math.max(0, slow - 0.25)
        if (slow > 12) hurry = true
        T += Math.min(passed, 0.034) * (T < COVERED && hurry ? 5 : 1)
        if (T >= COVERED && !covered) {
          covered = true
          onCovered()
        }
        if (!loaded) T = Math.min(T, COVERED)
        if (T >= END) return resolve()
        draw(T, now / 1000 % 1000)
        requestAnimationFrame(step)
      }
      requestAnimationFrame(step)
    })
  } finally {
    events.forEach(name => removeEventListener(name, skip))
    gl.getExtension('WEBGL_lose_context')?.loseContext()
  }
}
