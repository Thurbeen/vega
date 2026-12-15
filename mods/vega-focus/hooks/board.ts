import type { Item, Kind } from '../types'
import { printable } from './printable'

type Fact = { kind: string; id?: unknown; text?: unknown }
type Condition = { type: string; status: string; reason?: string }
export type Task = {
  metadata: { name: string; labels?: Record<string, string> }
  status?: {
    declared?: Fact[]
    answered?: Record<string, unknown>
    conditions?: Condition[]
  }
}
export type Attention = { kind: string; task: string; summary: string }

const MISSION_CONTROL = 'vega'
const URGENCY: Kind[] = ['PAGE', 'needs you', 'blocked', 'attention']

const oneLine = (text: string) => printable(text.replace(/\s+/g, ' ')).trim()
const wording = ({ kind, id, text }: Fact) => [text, id].find(value => typeof value === 'string') ?? kind

function itemsOf({ metadata: { name, labels = {} }, status = {} }: Task): Item[] {
  const { declared = [], answered = {}, conditions = [] } = status
  const item = (kind: Kind, text: string): Item => ({ kind, task: name, text: oneLine(text) })
  const decision = labels['vega.fleet.dev/needs']

  return [
    ...declared.filter(fact => fact.kind === 'Page').map(page => item('PAGE', wording(page))),
    ...(decision ? [item('needs you', decision)] : []),
    ...declared
      .filter(fact => fact.kind === 'Question' && !(String(fact.id) in answered))
      .map(question => item('needs you', wording(question))),
    ...conditions
      .filter(({ type, status }) => type === 'NeedsAttention' && status === 'True')
      .map(({ reason }) => item('attention', reason ?? 'needs attention')),
  ]
}

export function boardOf(tasks: Task[], attention: Attention[]): Item[] {
  const blocked = attention
    .filter(({ kind, task }) => kind === 'Blocked' && task !== MISSION_CONTROL)
    .map(({ task, summary }): Item => ({ kind: 'blocked', task, text: oneLine(summary) }))
  const items = tasks.filter(task => task.metadata.name !== MISSION_CONTROL).flatMap(itemsOf)

  return [...items, ...blocked].sort((a, b) => URGENCY.indexOf(a.kind) - URGENCY.indexOf(b.kind))
}
