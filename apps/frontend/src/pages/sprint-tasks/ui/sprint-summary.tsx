import { ObjectiveList, useToggleObjective } from '@/entities/sprint'
import { useCanEdit, type SprintDetail, type Task } from '@/shared/api'
import { formatRange } from '@/shared/lib/date-range'
import { pluralize } from '@/shared/lib/pluralize'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Panel } from '@/shared/ui/panel'

import { PullTasks } from './pull-tasks'

interface Props {
  projectId: string
  sprint: SprintDetail
  tasks: readonly Task[]
  isReadOnly: boolean
  report: FeedbackReport
}

export const SprintSummary = ({ projectId, sprint, tasks, isReadOnly, report }: Props) => {
  const canEdit = useCanEdit(projectId)
  const toggle = useToggleObjective(projectId, report.failure)
  const taskCount = tasks.filter(({ sprint_id }) => sprint_id === sprint.id).length

  return (
    <aside className="flex min-h-0 flex-col gap-[1.75rem] overflow-auto border-r border-border bg-[rgba(16,18,20,0.72)] px-[0.95rem] pt-4 pb-5 max-[980px]:max-h-[42vh] max-[980px]:border-r-0 max-[980px]:border-b">
      <Panel>
        <h2>Sprint</h2>
        <p className="leading-[1.45] whitespace-pre-wrap">
          {sprint.goal === '' ? 'No goal set.' : sprint.goal}
        </p>
        <p className="my-4 text-muted-foreground">
          {formatRange(sprint.starts_on, sprint.ends_on)}
        </p>
        <p className="my-4 text-muted-foreground">{pluralize(taskCount, 'task')} in this sprint</p>
      </Panel>
      <Panel>
        <div className="flex items-center justify-between gap-3">
          <h3>Objectives</h3>
          <span className="text-muted-foreground">
            {sprint.objectives.filter(({ done }) => done).length}/{sprint.objectives.length}
          </span>
        </div>
        <ObjectiveList
          objectives={sprint.objectives}
          emptyText="No objectives."
          onToggle={canEdit ? toggle : undefined}
        />
      </Panel>
      {!isReadOnly && (
        <PullTasks
          projectId={projectId}
          sprintId={sprint.id}
          backlog={tasks.filter(({ sprint_id }) => sprint_id === null)}
          report={report}
        />
      )}
    </aside>
  )
}
