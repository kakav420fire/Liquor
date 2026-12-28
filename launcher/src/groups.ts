import type { Definition } from './types'

export interface Section { title: string; keys: string[] }
export interface Group { id: string; title: string; note?: string; sections: Section[] }

const PLAYER: Group[] = [
  { id: 'display', title: 'Display', sections: [
    { title: 'Window', keys: ['display_mode', 'frame_rate', 'sync_interval', 'gamma'] },
    { title: 'HDR', keys: ['hdr', 'hdr_peak_brightness', 'hdr_paper_white', 'hdr_brightness', 'hdr_black_level'] },
  ] },
  { id: 'upscaling', title: 'Upscaling', sections: [
    { title: 'Upscaler', keys: ['upscaler', 'upscaler_mode', 'upscaler_sharpening', 'upscaler_sharpener', 'scaling_mode', 'taa'] },
    { title: 'Frame generation and latency', keys: ['frame_generation', 'frame_generator', 'reflex', 'frame_warp', 'frame_warp_reach'] },
    { title: 'Ray tracing and neural rendering', keys: ['ray_reconstruction', 'beer_rr', 'neural_rendering', 'neural_rendering_scale'] },
  ] },
  { id: 'world', title: 'World', sections: [
    { title: 'Camera', keys: ['first_person', 'first_person_fov'] },
    { title: 'Streets', keys: ['crowd_density', 'traffic_density'] },
    { title: 'Detail', keys: ['texture_detail', 'draw_scale', 'lod_floor', 'rain_fix'] },
  ] },
  { id: 'effects', title: 'Effects', sections: [
    { title: 'Motion blur', keys: ['motion_blur', 'motion_blur_limit', 'motion_blur_scale'] },
    { title: 'Lens and screen', keys: ['depth_of_field', 'vignette', 'aim_vignette', 'dark_edges', 'heat_haze'] },
  ] },
  { id: 'overlay', title: 'Overlay', sections: [
    { title: 'Performance overlay (F9)', keys: ['panel_scale', 'panel_opacity', 'perf_alerts'] },
  ] },
]

// The engine's untested settings, by what their names have in common. The first that fits takes each.
const UNTESTED: [string, RegExp][] = [
  ['Water', /^water_/],
  ['Ray tracing', /^(rt_|bvh_)/],
  ['Shadows', /shadow/],
  ['Texture distance', /^tex_lod|mip_bias/],
  ['Textures', /texture|tex_upgrades/],
  ['People, vehicles and trees', /^(ped_|vehicle_|hair_|fur_|tree_|grass_|imposter|damage)/],
  ['Lighting and air', /lighting|illumination|reflection|mirror|volumetrics|lens_flares|timecycle|subsurface|transmission|ssro/],
  ['Detail and surfaces', /tessellation|decal|decoration|deepsurface|pom_|particle|lod_scale|cull|sharpen|msaa/],
  ['Engine', /./],
]

/** Every setting the engine lists, in its place. One this launcher does not know goes under Overlay or Untested. */
export function groupsOf(definitions: Definition[]): Group[] {
  const listed = definitions.filter(d => !d.launchOnly)
  const has = new Set(listed.map(d => d.key))
  const known = new Set(PLAYER.flatMap(g => g.sections.flatMap(s => s.keys)))
  const groups = PLAYER.map(g => ({ ...g, sections: g.sections.map(s => ({ ...s, keys: s.keys.filter(k => has.has(k)) })) }))
  const rest = listed.filter(d => !d.advanced && !known.has(d.key)).map(d => d.key)
  groups[groups.length - 1].sections.push({ title: 'More', keys: rest })
  const place = (key: string) => UNTESTED.find(([, test]) => test.test(key))![0]
  const untested = listed.filter(d => d.advanced && !known.has(d.key)).map(d => d.key)
  groups.push({
    id: 'untested', title: 'Untested',
    note: 'These reach into the game’s own graphics settings. Some do nothing yet, and some can break the picture.',
    sections: UNTESTED.map(([title]) => ({ title, keys: untested.filter(key => place(key) === title) })),
  })
  return groups.map(g => ({ ...g, sections: g.sections.filter(s => s.keys.length) }))
}
