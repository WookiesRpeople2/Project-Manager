import type { ProjectBoard, SprintDetail, Task } from '@/shared/api'

const WEEKS = 8

export interface Progress {
  id: string
  label: string
  value: number
  total: number
}

export interface WeekCount {
  key: string
  label: string
  count: number
}

export interface ProjectStats {
  overall: Progress
  weeks: WeekCount[]
  columns: Progress[]
  sprints: Progress[]
  features: Progress[]
  people: Progress[]
}

export type StatsTask = Pick<
  Task,
  'column_id' | 'column_entered_at' | 'assignee_id' | 'sprint_id' | 'feature_ids'
>

type StatsBoard = Pick<ProjectBoard, 'columns' | 'features' | 'members'> & {
  tasks: readonly StatsTask[]
}

const startOfWeek = (date: Date, weeksAgo = 0): Date =>
  new Date(
    date.getFullYear(),
    date.getMonth(),
    date.getDate() - ((date.getDay() + 6) % 7) - weeksAgo * 7,
  )

const sprintStart = ({ starts_on, created_at }: SprintDetail): string => starts_on ?? created_at

const hasTasks = ({ total }: Progress): boolean => total > 0

export const buildStats = (
  { columns, tasks, features, members }: StatsBoard,
  sprints: readonly SprintDetail[],
  now = new Date(),
): ProjectStats => {
  const ordered = columns.toSorted((a, b) => a.position - b.position)
  const firstDone = ordered.findIndex(({ is_done }) => is_done)
  const doneColumns = new Set(firstDone < 0 ? [] : ordered.slice(firstDone).map(({ id }) => id))
  const isDone = (task: StatsTask) => doneColumns.has(task.column_id)
  const done = tasks.filter(isDone)
  const open = tasks.filter((task) => !isDone(task))
  const progress = (
    id: string,
    label: string,
    belongs: (task: StatsTask) => boolean,
  ): Progress => ({
    id,
    label,
    value: done.filter(belongs).length,
    total: tasks.filter(belongs).length,
  })
  const openOf = (id: string, label: string, assignee: string | null): Progress => ({
    id,
    label,
    value: open.filter(({ assignee_id }) => assignee_id === assignee).length,
    total: open.length,
  })

  return {
    overall: progress('all', 'All tasks', () => true),
    weeks: Array.from({ length: WEEKS }, (_, index) => {
      const start = startOfWeek(now, WEEKS - 1 - index)
      const end = startOfWeek(now, WEEKS - 2 - index)
      return {
        key: start.toISOString(),
        label: start.toLocaleDateString(undefined, { month: 'short', day: 'numeric' }),
        count: done.filter(({ column_entered_at }) => {
          const finished = new Date(column_entered_at)
          return finished >= start && finished < end
        }).length,
      }
    }),
    columns: ordered.map(({ id, name }) => ({
      id,
      label: name,
      value: tasks.filter(({ column_id }) => column_id === id).length,
      total: tasks.length,
    })),
    sprints: sprints
      .toSorted((a, b) => sprintStart(a).localeCompare(sprintStart(b)))
      .map(({ id, name }) => progress(id, name, ({ sprint_id }) => sprint_id === id))
      .filter(hasTasks),
    features: features
      .map(({ id, name }) => progress(id, name, ({ feature_ids }) => feature_ids.includes(id)))
      .filter(hasTasks),
    people: [
      ...members.map(({ user_id, name }) => openOf(user_id, name, user_id)),
      openOf('unassigned', 'Unassigned', null),
    ]
      .filter(({ value }) => value > 0)
      .toSorted((a, b) => b.value - a.value),
  }
}

export const percent = ({ value, total }: Progress): number =>
  total === 0 ? 0 : Math.round((value / total) * 100)

export const progressText = ({ value, total }: Progress, showTotal: boolean): string =>
  showTotal ? `${value} of ${total}` : String(value)
