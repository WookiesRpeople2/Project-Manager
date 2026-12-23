import type { SprintDetail } from '@/shared/api'

const DAY = 86_400_000
const DEFAULT_LENGTH = 13
const MARGIN = 2

export interface GanttRow {
  sprint: SprintDetail
  left: number
  width: number
}

export interface GanttTick {
  key: string
  left: number
  label: string
}

export interface Gantt {
  rows: GanttRow[]
  ticks: GanttTick[]
  today: number | null
}

const parseDay = (value: string | null | undefined): Date | null => {
  if (!value) return null
  const date = new Date(`${value.slice(0, 10)}T00:00:00`)
  return Number.isNaN(date.getTime()) ? null : date
}

const startOfDay = (date: Date): Date =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate())

const addDays = (date: Date, days: number): Date =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate() + days)

const daysBetween = (from: Date, to: Date): number =>
  Math.round((startOfDay(to).getTime() - startOfDay(from).getTime()) / DAY)

const TICK_INTERVALS = [
  { above: 120, days: 14 },
  { above: 60, days: 7 },
  { above: 30, days: 4 },
]

const tickInterval = (span: number): number =>
  TICK_INTERVALS.find(({ above }) => span > above)?.days ?? 2

const formatTick = (date: Date, span: number): string =>
  date.toLocaleDateString(
    undefined,
    span > 120 ? { month: 'short', year: '2-digit' } : { month: 'short', day: 'numeric' },
  )

const datedRange = (sprint: SprintDetail) => {
  const start = parseDay(sprint.starts_on) ?? parseDay(sprint.started_at)
  if (start === null) return []
  const end =
    parseDay(sprint.ends_on) ?? parseDay(sprint.ended_at) ?? addDays(start, DEFAULT_LENGTH)
  return [start <= end ? { sprint, start, end } : { sprint, start: end, end: start }]
}

export const buildGantt = (sprints: readonly SprintDetail[]): Gantt | null => {
  const ranges = sprints
    .flatMap(datedRange)
    .toSorted((a, b) => a.start.getTime() - b.start.getTime())
  const [first] = ranges
  if (first === undefined) return null

  const lastEnd = new Date(Math.max(...ranges.map(({ end }) => end.getTime())))
  const min = addDays(first.start, -MARGIN)
  const max = addDays(lastEnd, MARGIN)
  const span = Math.max(daysBetween(min, max), 1)
  const offset = (date: Date) => (daysBetween(min, date) / span) * 100

  const interval = tickInterval(span)
  const days = Array.from({ length: Math.floor(span / interval) + 1 }, (_, i) => i * interval)
  if (days.at(-1) !== span) days.push(span)

  const today = startOfDay(new Date())
  return {
    rows: ranges.map(({ sprint, start, end }) => ({
      sprint,
      left: offset(start),
      width: Math.max(offset(end) - offset(start), 1.5),
    })),
    ticks: days.map((day) => {
      const date = addDays(min, day)
      return { key: date.toISOString(), left: offset(date), label: formatTick(date, span) }
    }),
    today: today >= min && today <= max ? offset(today) : null,
  }
}

export const isDated = (sprint: SprintDetail): boolean => datedRange(sprint).length > 0
