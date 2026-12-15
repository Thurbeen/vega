import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { Board, Mode } from '../types'
import { boardOf, rowsOf } from './board'
import { layoutOf } from './layout'
import type { Line } from './layout'
import { PALETTES, paletteNamed } from './palettes'
import { oneLine, printable } from './printable'

const REFRESH_MS = 5000
const SHORT_TEXT = 40
const CHOICE_SHOWN_MS = 6000
const HIDDEN = [
  'UserMessage', 'AssistantMessage', 'ToolUse', 'ToolResult', 'ToolGroup', 'ToolProgress',
  'Spinner', 'TurnDuration', 'InfoNotice', 'Welcome', 'StatusLine', 'SessionMode',
] as const

const mode = atom({ plugin: 'vega-focus', key: 'mode' } as const, 'on' as Mode)
const board = atom({ plugin: 'vega-focus', key: 'board' } as const, null as Board | null)
const isFull = atom({ plugin: 'vega-focus', key: 'isFull' } as const, false)
const isChoosing = atom({ plugin: 'vega-focus', key: 'isChoosing' } as const, false)
const palette = atom({ plugin: 'vega-focus', key: 'palette' } as const, PALETTES[0].name)
const reply = atom({ plugin: 'vega-focus', key: 'reply' } as const, '')
const failure = atom({ plugin: 'vega-focus', key: 'failure' } as const, '')
const unreadable = atom({ plugin: 'vega-focus', key: 'unreadable' } as const, '')

const cut = (name: string, width: number) => (name.length > width ? `${name.slice(0, width - 1)}…` : name)

const FULL_KEY = 'ctrl+x n'
const fitted = (lines: number) =>
  lines === Infinity ? { wrap: 'wrap' } as const : lines === 1 ? { wrap: 'truncate-end' } as const : { wrap: 'wrap', maxLines: lines } as const

const isFromUser = ({ kind }: { kind: string }) => kind === 'composer' || kind === 'bridge'

async function refresh($: EngineInterface) {
  try {
    const tasks = await $.process.run(['fleet', 'list', 'task', '--json'])
    const attention = await $.process.run(['fleet', 'attention', '--json'])
    const failed = [tasks, attention].find(({ exitCode }) => exitCode !== 0)
    if (failed) throw new Error(failed.stderr.trim() || `fleet exited ${failed.exitCode}`)
    const now = boardOf(JSON.parse(tasks.stdout), JSON.parse(attention.stdout))
    await update($, board, () => now)
    await update($, unreadable, () => '')
  } catch (error) {
    await update($, unreadable, () =>
      oneLine(`Fleet cannot be read: ${error instanceof Error ? error.message : String(error)}`))
  }
}

async function showLastReply($: EngineInterface) {
  const last = (await $.session.messages()).filter(({ role, text }) => role === 'assistant' && text !== '').at(-1)
  await update($, reply, () => printable(last?.text ?? ''))
}

async function showKeptPalette($: EngineInterface) {
  const kept = await $.store.get('palette')
  if (typeof kept === 'string') await update($, palette, () => kept)
}

let choices = 0

async function choose($: EngineInterface, name: string) {
  const choice = ++choices
  await $.store.set('palette', name)
  await update($, palette, () => name)
  await update($, isChoosing, () => true)
  $.clock.after(CHOICE_SHOWN_MS, () => {
    if (choice === choices) void update($, isChoosing, () => false)
  })
}

export const register: Register = on => {
  let isRefreshing = false
  let apiError = ''
  let isUsersTurn = false
  let isUsersFailure = false

  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'vega-focus', description: 'Leave or enter the focus screen' })
    await $.command.register({ name: 'vega-palette', description: 'Choose the colours of the focus screen', argumentHint: '[name]' })
    await showKeptPalette($)
    await showLastReply($)
    const tick = async () => {
      if (isRefreshing) return
      isRefreshing = true
      await refresh($)
      isRefreshing = false
    }
    void tick()
    $.clock.every(REFRESH_MS, () => void tick())
    return next(e)
  })

  on('session.load', async ($, e, next) => {
    const loaded = await next(e)
    if (loaded.skip === undefined) {
      isUsersFailure = false
      await update($, failure, () => '')
      await showKeptPalette($)
      await showLastReply($)
    }
    return loaded
  })

  on('command.run', { command: 'vega-focus' }, async $ => {
    await update($, mode, now => (now === 'on' ? 'off' : 'on'))
    return {}
  })

  on('command.run', { command: 'vega-palette' }, async ($, e) => {
    const names = PALETTES.map(({ name }) => name)
    const wanted = e.args.trim().toLowerCase()
    const name = names.find(each => each.toLowerCase() === wanted)
    if (!name) return { text: `Palettes: ${names.join(', ')}. Choose one with /vega-palette NAME, or press ctrl+x c for the next one.` }
    await choose($, name)
    return (await read($, mode)) === 'on' ? {} : { text: `The focus screen now uses ${name}.` }
  })

  on('ui.key', { component: 'Prompt', key: ['ctrl+x c'] }, async $ => {
    const now = PALETTES.indexOf(paletteNamed(await read($, palette)))
    await choose($, (PALETTES[now + 1] ?? PALETTES[0]).name)
    return {}
  })

  on('ui.key', { component: 'Prompt', key: ['ctrl+x n'] }, async $ => {
    await update($, isFull, now => !now)
    return {}
  })

  on('ui.key', { component: 'Prompt', key: ['ctrl+x v'] }, async $ => {
    await update($, mode, now => (now === 'on' ? 'off' : 'on'))
    return {}
  })

  on('ui.key', { component: 'Prompt', key: ['o'], ctrl: true }, async ($, e, next) => {
    await update($, mode, now => (now === 'on' ? 'transcript' : now))
    return next(e)
  })

  on('prompt.submit', async ($, e, next) => {
    if (isFromUser(e.origin)) {
      await update($, mode, now => (now === 'transcript' ? 'on' : now))
      await update($, reply, () => '')
      await update($, failure, () => '')
      isUsersFailure = false
    }
    return next(e)
  })

  on('session.append', ($, e, next) => {
    if (e.agentId === undefined && isFromUser(e.origin)) isUsersTurn = true
    const { content } = e.message
    if (e.agentId === undefined && e.origin.kind === 'model' && e.origin.model === '<synthetic>' && Array.isArray(content)) {
      apiError = content.map(block => (block.type === 'text' ? block.text : '')).join(' ').trim()
    }
    return next(e)
  })

  on('turn.complete', async ($, e, next) => {
    if (e.agentId === undefined) {
      const wasUsersTurn = isUsersTurn
      isUsersTurn = false
      const hasFailed = e.reason === 'error' || e.reason === 'refusal'
      const why = hasFailed ? apiError || `The turn ended: ${e.reason}` : ''
      apiError = ''
      if (hasFailed) {
        isUsersFailure ||= wasUsersTurn
        await update($, failure, () => oneLine(why))
      } else if (e.reason === 'answer') {
        if (wasUsersTurn) isUsersFailure = false
        if (!isUsersFailure) await update($, failure, () => '')
        if (e.answer !== '') await update($, reply, () => printable(e.answer))
      }
    }
    return next(e)
  })

  on('ui.render', { surface: 'terminal', component: HIDDEN }, async ($, e, next) => {
    const isExpanded = 'isExpanded' in e.props && e.props.isExpanded === true
    if ((await read($, mode)) !== 'on' || isExpanded) return next(e)
    const { Box } = $.ui.resolve(e)
    return <Box />
  })

  on('ui.render', { surface: 'terminal', component: 'AgentRow' }, async ($, e, next) =>
    (await read($, mode)) === 'on' ? next({ ...e, props: { ...e.props, isHidden: true } }) : next(e))

  on('ui.render', { surface: 'terminal', component: 'PromptHint' }, async ($, e, next) => {
    if ((await read($, mode)) !== 'on') return next(e)
    const { Box, Text } = $.ui.resolve(e)
    const colours = paletteNamed(await read($, palette))
    const items = (await read($, board))?.items ?? []
    const count = rowsOf(items).length
    const texts = [...items.map(({ text }) => text), await read($, unreadable), await read($, failure)]
    const mayBeCut = items.length > 1 || texts.some(({ length }) => length > SHORT_TEXT)
    const errors = [
      ...((await read($, unreadable)) ? ['Fleet cannot be read'] : []),
      ...((await read($, failure)) ? ['a turn failed'] : []),
    ]
    if (count === 0 && errors.length === 0) return <Box />
    return (
      <Text wrap="truncate-end" backgroundColor={colours.background}>
        {count > 0 && <Text bold color={colours.needs}>{count === 1 ? ' 1 needs you ' : ` ${count} need you `}</Text>}
        {errors.length > 0 && <Text color={colours.error}>{`${count > 0 ? '· ' : ' '}${errors.join(' · ')} `}</Text>}
        {mayBeCut && <Text color={colours.muted}>{`· ${FULL_KEY} `}</Text>}
      </Text>
    )
  })

  on('ui.render', { surface: 'terminal', component: 'AbovePrompt' }, async ($, e, next) => {
    const { bodyColumns, hasSurvey, isWorking, maxRows } = e.props
    if ((await read($, mode)) !== 'on' || hasSurvey) return next(e)

    const { Box, Markdown, Text } = $.ui.resolve(e)
    const colours = paletteNamed(await read($, palette))
    const now = await read($, board)
    const unread = await read($, unreadable)
    const errors = [unread, await read($, failure)].filter(error => error !== '')
    const text = await read($, reply)
    const full = await read($, isFull)
    const items = now?.items ?? []
    const rows = full ? items.map(item => ({ ...item, others: 0 })) : rowsOf(items)
    const layout = layoutOf(rows, errors, { maxRows, columns: bodyColumns, hasReply: text !== '', isFull: full })
    const { isCut, isFramed, kindWidth, taskWidth, unnamed } = layout

    const counts = now && {
      running: `  ${now.counts.running} running`,
      waiting: ` · ${now.counts.waiting} waiting · `,
      finished: `${now.counts.finished} finished`,
      unshipped: now.counts.unshipped > 0 ? ` · ${now.counts.unshipped} stuck or failed` : '',
    }
    const isNaming = await read($, isChoosing)
    const aside = unread !== '' ? ' · as last read' : rows.length === 0 && !isNaming ? ' · nothing needs you' : ''
    const taken = `VEGA${Object.values(counts ?? {}).join('')}${aside}`.length
    const key = full ? `${FULL_KEY}: short` : `${FULL_KEY}: in full`
    const hint = !full && !isCut ? '' : taken + 2 + key.length <= bodyColumns - 4 ? key : FULL_KEY
    const header = (
      <Box flexDirection="row" justifyContent="space-between">
        <Text wrap="truncate-end">
          <Text bold color={colours.accent}>VEGA</Text>
          {counts && <Text color={colours.text}>{counts.running}</Text>}
          {counts && <Text color={colours.muted}>{counts.waiting}</Text>}
          {counts && <Text color={colours.done}>{counts.finished}</Text>}
          {counts && <Text color={colours.needs}>{counts.unshipped}</Text>}
          {counts && <Text color={colours.muted}>{aside}</Text>}
        </Text>
        <Box flexShrink={0} marginLeft={1}>
          {isNaming
            ? <Text color={colours.accent}>{`${colours.name} · ctrl+x c: next`}</Text>
            : isWorking
              ? <Text color={colours.accent}>working</Text>
              : <Text color={colours.muted}>{hint}</Text>}
        </Box>
      </Box>
    )
    const line = (row: Line) => (
      <Box flexDirection="row">
        <Box flexShrink={0}>
          <Text bold color={row.kind === 'PAGE' ? colours.error : colours.needs}>{row.kind.padEnd(kindWidth)}</Text>
          <Text bold color={colours.text}>{`  ${cut(row.task, taskWidth).padEnd(taskWidth)}  `}</Text>
        </Box>
        <Box flexGrow={1} flexShrink={1}>
          <Text color={colours.text} {...fitted(row.lines)}>{row.text}</Text>
        </Box>
        {row.others > 0 && <Box flexShrink={0}><Text color={colours.muted}>{` +${row.others}`}</Text></Box>}
      </Box>
    )
    const errorLines = layout.errors.map(({ text: error, lines }) => (
      <Text color={colours.error} {...fitted(lines)}><Text bold>error  </Text>{error}</Text>
    ))
    const frame = isFramed ? { borderStyle: 'round', borderColor: colours.border } as const : {}

    return (
      <Box flexDirection="column">
        <Box flexDirection="column" paddingX={1} backgroundColor={colours.background} {...frame}>
          {isFramed && header}
          {full && errorLines}
          {layout.pages.map(line)}
          {!full && errorLines}
          {layout.others.map(line)}
          {unnamed.length > 0 && <Text wrap="truncate-end" color={colours.needs}>{`${unnamed.length} more: `}<Text color={colours.text}>{unnamed.join(', ')}</Text></Text>}
          {!isFramed && layout.hasHeader && header}
        </Box>
        {text !== '' && <Markdown text={text} />}
      </Box>
    )
  })
}
