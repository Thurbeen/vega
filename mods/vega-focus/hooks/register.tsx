import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { Item, Mode } from '../types'
import { boardOf } from './board'

const REFRESH_MS = 5000
const ROWS_BESIDE_PAGES = 5
const HIDDEN = [
  'UserMessage', 'AssistantMessage', 'ToolUse', 'ToolResult', 'ToolGroup', 'ToolProgress', 'CommandOutput',
  'Spinner', 'TurnDuration', 'InfoNotice', 'Welcome', 'StatusLine', 'SessionMode',
] as const

const mode = atom({ plugin: 'vega-focus', key: 'mode' } as const, 'on' as Mode)
const items = atom({ plugin: 'vega-focus', key: 'items' } as const, [] as Item[])
const reply = atom({ plugin: 'vega-focus', key: 'reply' } as const, '')
const failure = atom({ plugin: 'vega-focus', key: 'failure' } as const, '')
const unreadable = atom({ plugin: 'vega-focus', key: 'unreadable' } as const, '')
const isCollapsed = atom({ plugin: 'vega-focus', key: 'isCollapsed' } as const, false)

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
    await update($, unreadable, () => `Fleet cannot be read: ${error instanceof Error ? error.message : String(error)}`)
  }
}

export const register: Register = on => {
  let isRefreshing = false
  let apiError = ''

  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'vega-focus', description: 'Leave or enter the focus screen' })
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

  on('command.run', { command: 'vega-focus' }, async $ => {
    await update($, mode, now => (now === 'on' ? 'off' : 'on'))
    return {}
  })

  on('command.run', async ($, e, next) => {
    const ran = await next(e)
    const { text } = ran
    if (e.command !== 'vega-focus' && text) await update($, reply, () => text)
    return ran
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
    if (e.origin.kind === 'composer') {
      await update($, mode, now => (now === 'transcript' ? 'on' : now))
      await update($, reply, () => '')
      await update($, failure, () => '')
    }
    return next(e)
  })

  on('session.append', ($, e, next) => {
    const { content } = e.message
    if (e.origin.kind === 'model' && e.origin.model === '<synthetic>' && Array.isArray(content)) {
      apiError = content.map(block => (block.type === 'text' ? block.text : '')).join(' ').trim()
    }
    return next(e)
  })

  on('turn.complete', async ($, e, next) => {
    if (e.agentId === undefined) {
      const hasFailed = e.reason === 'error' || e.reason === 'refusal'
      const why = hasFailed ? apiError || `The turn ended: ${e.reason}` : ''
      apiError = ''
      await update($, failure, () => why)
      if (e.answer !== '' && !hasFailed) await update($, reply, () => e.answer)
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
    if (!(await read($, isCollapsed)) || count === 0) return <Box />
    return <Text bold color="warning">{`${count} need you`}</Text>
  })

  on('ui.render', { surface: 'terminal', component: 'AbovePrompt' }, async ($, e, next) => {
    const { isCollapsed: isFolded, hasSurvey, isWorking } = e.props
    if ((await read($, isCollapsed)) !== isFolded) {
      $.clock.after(0, () => void update($, isCollapsed, () => isFolded))
    }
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
          <Text wrap="truncate-end">
            <Text bold color={item.kind === 'PAGE' ? 'error' : 'warning'}>{item.kind.padEnd(9)}</Text>
            {`  ${item.task.padEnd(taskWidth)}  ${item.text}`}
          </Text>
        ))}
        {more > 0 && <Text dimColor>{`${more} more: ask VEGA for the status`}</Text>}
        {shown.length > 0 && text !== '' && <Text> </Text>}
        {text !== '' && <Markdown text={text} />}
        {isWorking && <Text dimColor>working</Text>}
      </Box>
    )
  })
}
