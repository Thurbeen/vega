import type { Board, Item, Kind } from '../types'
import { printable } from './printable'

type Fact = { kind: string; id?: unknown; text?: unknown }
type Condition = { type: string; status: string; reason?: string }
export type Task = {
  metadata: { name: string; labels?: Record<string, string> }
  status?: {
    phase?: string
    agentState?: string
    result?: { outcome: string }
    declared?: Fact[]
    answered?: Record<string, unknown>
    conditions?: Condition[]
  }
}
export type Attention = { id?: string; kind: string; task: string; summary: string }
export type Row = Item & { others: number }

const MISSION_CONTROL = 'vega'
const URGENCY: Kind[] = ['PAGE', 'needs you', 'blocked', 'stuck', 'checks', 'attention', 'review', 'merge']
const FROM_ATTENTION: Record<string, Kind> = {
  Blocked: 'blocked', Outcome: 'stuck', Checks: 'checks', Review: 'review', Merge: 'merge',
}

const oneLine = (text: string) => printable(text.replace(/\s+/g, ' ')).trim()
const wording = ({ kind, id, text }: Fact) => [text, id].find(value => typeof value === 'string') ?? kind

function itemsOf({ metadata: { name, labels = {} }, status = {} }: Task): Item[] {
  const { declared = [], answered = {}, conditions = [] } = status
  const item = (kind: Kind, text: string): Item => ({ kind, task: name, text: oneLine(text) })
  const repairs = conditions
    .filter(({ type, status }) => type === 'NeedsAttention' && status === 'True')
    .map(({ reason }) => item('attention', reason ?? 'needs attention'))
  if (name === MISSION_CONTROL) return repairs
  const decision = labels['vega.fleet.dev/needs']

  return [
    ...declared.filter(fact => fact.kind === 'Page').map(page => item('PAGE', wording(page))),
    ...(decision ? [item('needs you', decision)] : []),
    ...declared
      .filter(fact => fact.kind === 'Question' && !(String(fact.id) in answered))
      .map(question => item('needs you', wording(question))),
    ...repairs,
  ]
}

export function boardOf(tasks: Task[], attention: Attention[]): Board {
  const workers = tasks.filter(({ metadata }) => metadata.name !== MISSION_CONTROL)
  const concluded = workers.filter(({ status }) => status?.phase === 'Concluded')
  const finished = concluded.length
  const unshipped = concluded.filter(({ status }) => ['stuck', 'failed'].includes(status?.result?.outcome ?? '')).length
  const running = workers.filter(({ status }) => status?.phase !== 'Concluded' && status?.agentState === 'working').length
  const reported = attention.flatMap(({ id, kind, task, summary }): Item[] => {
    const isForgeRepair = id?.includes('/Repair/Forge/')
    const shown = isForgeRepair ? 'attention' : FROM_ATTENTION[kind]
    return shown && (isForgeRepair || task !== MISSION_CONTROL) ? [{ kind: shown, task, text: oneLine(summary) }] : []
  })

  return {
    counts: { running, waiting: workers.length - running - finished, finished, unshipped },
    items: [...tasks.flatMap(itemsOf), ...reported]
      .sort((a, b) => URGENCY.indexOf(a.kind) - URGENCY.indexOf(b.kind)),
  }
}

export function rowsOf(items: Item[]): Row[] {
  const rows: Row[] = []
  for (const item of items) {
    const row = rows.find(({ kind, task }) => item.kind !== 'PAGE' && kind !== 'PAGE' && task === item.task)
    if (row) row.others += 1
    else rows.push({ ...item, others: 0 })
  }
  return rows
}
