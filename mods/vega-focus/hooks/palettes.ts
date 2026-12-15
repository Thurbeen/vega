import type { Color } from 'claude-code'

type Role = 'text' | 'muted' | 'accent' | 'needs' | 'error' | 'done' | 'border'
export type Palette = { name: string; background?: Color } & Record<Role, Color>

export const PALETTES: [Palette, ...Palette[]] = [
  { name: 'Slate', background: '#1c2027', text: '#dde1e8', muted: '#a0a8b6', accent: '#93b8de', needs: '#e5bd74', error: '#f2938a', done: '#98c9a0', border: '#4a5362' },
  { name: 'Doom', background: '#1c0f0b', text: '#ecd9b9', muted: '#b99f82', accent: '#ff8c24', needs: '#ffd43b', error: '#ff6b57', done: '#86d152', border: '#84301d' },
  { name: 'Phosphor', background: '#07150d', text: '#b9f3c4', muted: '#7db88a', accent: '#4dff88', needs: '#ffe066', error: '#ff8474', done: '#62dfc0', border: '#22643c' },
  { name: 'Paper', background: '#f6f0e2', text: '#2b2620', muted: '#645a4c', accent: '#28588a', needs: '#844c00', error: '#a5241b', done: '#33652a', border: '#b9ab8d' },
  { name: 'Frost', background: '#edf2f8', text: '#0f1c2b', muted: '#485869', accent: '#5638ad', needs: '#874500', error: '#ad1038', done: '#086350', border: '#9fb1c4' },
  { name: 'Terminal', text: 'text', muted: 'inactive', accent: 'claude', needs: 'warning', error: 'error', done: 'success', border: 'subtle' },
]

export const paletteNamed = (name: string) => PALETTES.find(each => each.name === name) ?? PALETTES[0]
