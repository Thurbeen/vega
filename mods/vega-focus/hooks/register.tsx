import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { Item, Mode } from '../types'
import { boardOf } from './board'
import { printable } from './printable'

const REFRESH_MS = 5000
const ROWS_BESIDE_PAGES = 5
const HIDDEN = [
  'UserMessage', 'AssistantMessage', 'ToolUse', 'ToolResult', 'ToolGroup', 'ToolProgress',
  'Spinner', 'TurnDuration', 'InfoNotice', 'Welcome', 'StatusLine', 'SessionMode',
] as const

const mode = atom({ plugin: 'vega-focus', key: 'mode' } as const, 'on' as Mode)
const items = atom({ plugin: 'vega-focus', key: 'items' } as const, [] as Item[])
const reply = atom({ plugin: 'vega-focus', key: 'reply' } as const, '')
const failure = atom({ plugin: 'vega-focus', key: 'failure' } as const, '')
const unreadable = atom({ plugin: 'vega-focus', key: 'unreadable' } as const, '')

const isFromUser = ({ kind }: { kind: string }) => kind === 'composer' || kind === 'bridge'

async function refresh($: EngineInterface) {
  try {
    const tasks = await $.process.run(['fleet', 'list', 'task', '--json'])
    const attention = await $.process.run(['fleet', 'attention', '--json'])
    const failed = [tasks, attention].find(({ exitCode }) => exitCode !== 0)
    if (failed) throw new Error(failed.stderr.trim() || `fleet exited ${failed.exitCode}`)
    const board = boardOf(JSON.parse(tasks.stdout), JSON.parse(attention.stdout))
    await update($, items, () => board)
    await update($, unreadable, () => '')
  } catch (error) {
    await update($, unreadable, () =>
      printable(`Fleet cannot be read: ${error instanceof Error ? error.message : String(error)}`))
  }
}

async function showLastReply($: EngineInterface) {
  const last = (await $.session.messages()).filter(({ role, text }) => role === 'assistant' && text !== '').at(-1)
  await update($, reply, () => printable(last?.text ?? ''))
}

export const register: Register = on => {
  let isRefreshing = false
  let apiError = ''
  let isUsersTurn = false
  let isUsersFailure = false

  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'vega-focus', description: 'Leave or enter the focus screen' })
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
      await showLastReply($)
    }
    return loaded
  })

  on('command.run', { command: 'vega-focus' }, async $ => {
    await update($, mode, now => (now === 'on' ? 'off' : 'on'))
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
        await update($, failure, () => printable(why))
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

  on('ui.render', { surface: 'terminal', component: 'PromptHint' }, async ($, e, next) => {
    if ((await read($, mode)) !== 'on') return next(e)
    const { Box, Text } = $.ui.resolve(e)
    const count = (await read($, items)).length
    const errors = [
      ...((await read($, unreadable)) ? ['Fleet cannot be read'] : []),
      ...((await read($, failure)) ? ['a turn failed'] : []),
    ]
    if (count === 0 && errors.length === 0) return <Box />
    return (
      <Text wrap="truncate-end">
        {count > 0 && <Text bold color="warning">{count === 1 ? '1 needs you' : `${count} need you`}</Text>}
        {count > 0 && errors.length > 0 && ' · '}
        <Text color="error">{errors.join(' · ')}</Text>
      </Text>
    )
  })

  on('ui.render', { surface: 'terminal', component: 'AbovePrompt' }, async ($, e, next) => {
    const { hasSurvey, isWorking } = e.props
    if ((await read($, mode)) !== 'on' || hasSurvey) return next(e)

    const { Box, Markdown, Text } = $.ui.resolve(e)
    const board = await read($, items)
    const pages = board.filter(({ kind }) => kind === 'PAGE').length
    const shown = board.slice(0, pages + ROWS_BESIDE_PAGES)
    const more = board.length - shown.length
    const errors = [await read($, unreadable), await read($, failure)].filter(text => text !== '')
    const text = await read($, reply)
    const taskWidth = Math.max(0, ...shown.map(({ task }) => task.length))

    return (
      <Box flexDirection="column">
        {errors.map(error => <Text color="error">{error}</Text>)}
        {shown.map(item => (
          <Box flexDirection="row">
            <Box flexShrink={0}>
              <Text bold color={item.kind === 'PAGE' ? 'error' : 'warning'}>{item.kind.padEnd(9)}</Text>
              <Text>{`  ${item.task.padEnd(taskWidth)}  `}</Text>
            </Box>
            <Text>{item.text}</Text>
          </Box>
        ))}
        {more > 0 && <Text dimColor>{`${more} more: ask VEGA for the status`}</Text>}
        {shown.length > 0 && text !== '' && <Text> </Text>}
        {text !== '' && <Markdown text={text} />}
        {isWorking && <Text dimColor>working</Text>}
      </Box>
    )
  })
}
