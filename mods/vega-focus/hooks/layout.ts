import type { Row } from './board'

const FRAME_ROWS = 2
const HEADER_ROWS = 1
const REPLY_ROWS = 2
const MOST_ROWS = 5
const LEAST_ROWS = 2
const FIRST_WIDE_LETTER = 0x1100

type Space = { maxRows: number; columns: number; hasReply: boolean; isFull: boolean }
export type Line = Row & { lines: number }
export type Layout = {
  isFramed: boolean
  hasHeader: boolean
  isCut: boolean
  pages: Line[]
  errors: { text: string; lines: number }[]
  others: Line[]
  unnamed: string[]
  taskWidth: number
  kindWidth: number
}

const cellsOf = (text: string) =>
  [...text].reduce((cells, letter) => cells + ((letter.codePointAt(0) ?? 0) < FIRST_WIDE_LETTER ? 1 : 2), 0)

function heightOf(text: string, width: number): number {
  let lines = 1
  let used = 0
  for (const word of text.split(' ')) {
    const cells = cellsOf(word)
    const isNewLine = used > 0 && used + 1 + cells > width
    const start = isNewLine || used === 0 ? 0 : used + 1
    const last = Math.max(0, start + cells - 1)
    if (isNewLine) lines += 1
    lines += Math.floor(last / width)
    used = (last % width) + 1
  }
  return lines
}

/** Gives every text one line, then the lines left over to the first texts that want more. */
function share(heights: number[], lines: number): number[] {
  let left = lines - heights.length
  return heights.map(height => {
    const more = Math.max(0, Math.min(height - 1, left))
    left -= more
    return 1 + more
  })
}

const limit = (lines = 1, height = 1) => (lines < height ? lines : Infinity)
const widest = (names: string[]) => Math.max(0, ...names.map(({ length }) => length))
const total = (heights: number[]) => heights.reduce((sum, height) => sum + height, 0)

/** What needs the user keeps its place; the frame, then the header, give way to it. */
export function layoutOf(rows: Row[], failures: string[], { maxRows, columns, hasReply, isFull }: Space): Layout {
  const inner = Math.max(2, columns - 4)
  const kindWidth = widest(rows.map(({ kind }) => kind))
  const taskWidth = Math.min(Math.floor(columns / 3), widest(rows.map(({ task }) => task)))
  const textWidth = Math.max(2, inner - kindWidth - taskWidth - 4)
  const isAlone = rows.length === 1
  const isWhole = ({ kind }: Row) => isAlone || kind === 'PAGE'
  const pages = rows.filter(isWhole)
  const rest = rows.filter(row => !isWhole(row))

  const space = isFull ? Infinity : hasReply ? maxRows - 1 : maxRows
  const leastOthers = Math.min(rest.length, LEAST_ROWS + 1)
  const errorHeights = failures.map(text => heightOf(`error  ${text}`, inner))
  const errorLines = share(errorHeights, space - pages.length - leastOthers)
  const pageHeights = pages.map(({ text }) => heightOf(text, textWidth))
  const pageLines = share(pageHeights, space - total(errorLines) - leastOthers)

  const needed = total(errorLines) + total(pageHeights) + leastOthers
  const isFramed = FRAME_ROWS + HEADER_ROWS + needed <= (isFull ? maxRows : space)
  const hasHeader = HEADER_ROWS + needed <= space
  const taken = total(errorLines) + total(pageLines)
    + (isFramed ? FRAME_ROWS : 0) + (hasHeader ? HEADER_ROWS : 0) + (isFramed && hasReply ? REPLY_ROWS : 0)
  const room = Math.max(leastOthers, space - taken)
  const fits = isFull || rest.length <= Math.min(room, MOST_ROWS)
  const count = fits ? rest.length : Math.min(MOST_ROWS, Math.max(1, room - 1))
  const others = rest.slice(0, count).map(row => ({ ...row, lines: isFull ? Infinity : 1 }))

  return {
    isFramed, hasHeader, taskWidth, kindWidth, others,
    pages: pages.map((row, i) => ({ ...row, lines: limit(pageLines[i], pageHeights[i]) })),
    errors: failures.map((text, i) => ({ text, lines: limit(errorLines[i], errorHeights[i]) })),
    unnamed: [...new Set(rest.slice(count).map(({ task }) => task))],
    isCut: !isFull && (!fits || rows.some(row => row.others > 0) || rest.some(({ text }) => cellsOf(text) > textWidth)
      || total(pageLines) < total(pageHeights) || total(errorLines) < total(errorHeights)),
  }
}
