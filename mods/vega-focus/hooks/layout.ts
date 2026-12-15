import type { Row } from './board'

const FRAME_ROWS = 2
const HEADER_ROWS = 1
const REPLY_ROWS = 2
const MOST_ROWS = 5
const LEAST_ROWS = 2

type Space = { maxRows: number; columns: number; hasReply: boolean; isFull: boolean }
export type Layout = {
  isFramed: boolean
  hasHeader: boolean
  pages: Row[]
  others: Row[]
  unnamed: string[]
  arePagesWhole: boolean
  areOthersWhole: boolean
  taskWidth: number
  kindWidth: number
}

function heightOf(text: string, width: number): number {
  let lines = 1
  let used = 0
  for (const { length } of text.split(' ')) {
    const isNewLine = used > 0 && used + 1 + length > width
    const start = isNewLine || used === 0 ? 0 : used + 1
    if (isNewLine) lines += 1
    lines += Math.floor(Math.max(0, start + length - 1) / width)
    used = (start + length - 1) % width + 1
  }
  return lines
}

const widest = (names: string[]) => Math.max(0, ...names.map(({ length }) => length))
const total = (heights: number[]) => heights.reduce((sum, height) => sum + height, 0)

/** What needs the user keeps its place; the frame, then the header, give way to it. */
export function layoutOf(rows: Row[], errors: string[], { maxRows, columns, hasReply, isFull }: Space): Layout {
  const inner = Math.max(1, columns - 4)
  const kindWidth = widest(rows.map(({ kind }) => kind))
  const taskWidth = Math.min(Math.floor(columns / 3), widest(rows.map(({ task }) => task)))
  const textWidth = Math.max(1, inner - kindWidth - taskWidth - 4)
  const pages = rows.filter(({ kind }) => kind === 'PAGE')
  const rest = rows.filter(({ kind }) => kind !== 'PAGE')

  const space = hasReply ? maxRows - 1 : maxRows
  const errorRows = total(errors.map(error => heightOf(`error  ${error}`, inner)))
  const leastOthers = Math.min(rest.length, LEAST_ROWS + 1)
  const pageRows = total(pages.map(({ text }) => heightOf(text, textWidth)))
  const isAlone = rows.length === 1 && rows[0]?.others === 0
  const arePagesWhole = isFull || isAlone || pageRows + errorRows + leastOthers <= space
  const urgent = (arePagesWhole ? pageRows : pages.length) + errorRows

  const isFramed = FRAME_ROWS + HEADER_ROWS + urgent + leastOthers <= space
  const hasHeader = HEADER_ROWS + urgent + leastOthers <= space
  const taken = urgent + (isFramed ? FRAME_ROWS : 0) + (hasHeader ? HEADER_ROWS : 0) + (isFramed && hasReply ? REPLY_ROWS : 0)
  const room = Math.max(leastOthers, space - taken)
  const count = isFull ? rest.length : rest.length <= Math.min(room, MOST_ROWS) ? rest.length : Math.min(MOST_ROWS, Math.max(1, room - 1))

  return {
    isFramed, hasHeader, pages, others: rest.slice(0, count), arePagesWhole, areOthersWhole: isFull || isAlone, taskWidth, kindWidth,
    unnamed: [...new Set(rest.slice(count).map(({ task }) => task))],
  }
}
