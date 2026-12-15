export type Mode = 'on' | 'off' | 'transcript'
export type Kind = 'PAGE' | 'needs you' | 'blocked' | 'attention'
export type Item = { kind: Kind; task: string; text: string }

declare module 'claude-code' {
  interface PluginState {
    'vega-focus': {
      mode: Mode
      items: Item[]
      reply: string
      failure: string
      unreadable: string
      isCollapsed: boolean
    }
  }
}
