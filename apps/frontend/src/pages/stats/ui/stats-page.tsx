import { useSuspenseQuery } from '@tanstack/react-query'
import { getRouteApi } from '@tanstack/react-router'
import { useMemo } from 'react'

import { projectQueries, sprintQueries } from '@/shared/api'
import { useFeedback } from '@/shared/lib/use-feedback'
import { FeedbackMessage } from '@/shared/ui/feedback-message'
import { Panel } from '@/shared/ui/panel'

import { buildStats, percent } from '../model/project-stats'
import { GanttPanel } from './gantt-panel'
import { ProgressList } from './progress-list'
import { WeeklyChart } from './weekly-chart'

const route = getRouteApi('/_authed/projects/$projectId/stats')

export const StatsPage = () => {
  const { projectId } = route.useParams()
  const { data: board } = useSuspenseQuery(projectQueries.board(projectId))
  const { data: sprints } = useSuspenseQuery(sprintQueries.list(projectId))
  const { feedback, report } = useFeedback()
  const stats = useMemo(() => buildStats(board, sprints), [board, sprints])
  const { overall } = stats
  const chartExport = { projectSlug: board.project.slug, report }
  const activeId = sprints.find(({ status }) => status === 'active')?.id
  const active = stats.sprints.find(({ id }) => id === activeId)
  const tiles = [
    {
      label: 'Tasks done',
      value: `${percent(overall)}%`,
      note: `${overall.value} of ${overall.total} tasks`,
    },
    {
      label: 'Current sprint',
      value: active === undefined ? '–' : `${percent(active)}%`,
      note:
        active === undefined
          ? 'No active sprint with tasks'
          : `${active.value} of ${active.total} tasks in ${active.label}`,
    },
    {
      label: 'Done this week',
      value: stats.weeks.at(-1)?.count ?? 0,
      note: `${stats.weeks.at(-2)?.count ?? 0} last week`,
    },
    {
      label: 'Still open',
      value: overall.total - overall.value,
      note: `${stats.people.find(({ id }) => id === 'unassigned')?.value ?? 0} without an assignee`,
    },
  ]

  return (
    <main className="mx-auto grid w-[min(1120px,100%)] gap-5 px-[1.35rem] pt-[1.6rem] pb-12">
      <div>
        <h1 className="text-[clamp(1.45rem,2.4vw,1.9rem)] tracking-[-0.03em]">Stats</h1>
        <p className="text-muted-foreground">
          How {board.project.name} is progressing. Tasks in the done column, or past it, count as
          done.
        </p>
      </div>
      <FeedbackMessage feedback={feedback} />
      <dl className="grid grid-cols-4 gap-5 max-[800px]:grid-cols-2">
        {tiles.map(({ label, value, note }) => (
          <Panel key={label} className="content-start gap-1">
            <dt className="text-sm text-muted-foreground">{label}</dt>
            <dd className="text-3xl font-semibold">{value}</dd>
            <dd className="text-sm text-muted-foreground">{note}</dd>
          </Panel>
        ))}
      </dl>
      <WeeklyChart {...chartExport} weeks={stats.weeks} />
      <div className="grid grid-cols-2 gap-5 max-[800px]:grid-cols-1">
        <ProgressList
          {...chartExport}
          title="Tasks by column"
          description="Where every task is right now"
          emptyText="No tasks yet."
          items={stats.columns}
        />
        <ProgressList
          {...chartExport}
          title="Open tasks by person"
          description="Work that is not done yet"
          emptyText="No open tasks."
          items={stats.people}
        />
        <ProgressList
          {...chartExport}
          title="Progress by sprint"
          description="Tasks done in each sprint"
          emptyText="No sprint has tasks yet."
          items={stats.sprints}
          showTotal
        />
        <ProgressList
          {...chartExport}
          title="Progress by feature"
          description="Tasks done for each feature"
          emptyText="No feature has tasks yet."
          items={stats.features}
          showTotal
        />
      </div>
      <GanttPanel {...chartExport} sprints={sprints} />
    </main>
  )
}
