export type Mode = 'on' | 'off' | 'transcript'
export type Kind = 'PAGE' | 'needs you' | 'blocked' | 'stuck' | 'checks' | 'attention' | 'review' | 'merge'
export type Item = { kind: Kind; task: string; text: string }
export type Counts = { running: number; waiting: number; finished: number; unshipped: number }
export type Board = { counts: Counts; items: Item[] }

declare module 'claude-code' {
  interface PluginState {
    'vega-focus': {
      mode: Mode
      board: Board | null
      isFull: boolean
      isChoosing: boolean
      palette: string
      reply: string
      failure: string
      unreadable: string
    }
  }
}
