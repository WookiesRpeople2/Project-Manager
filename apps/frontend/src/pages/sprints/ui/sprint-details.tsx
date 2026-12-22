import { useCanEdit, type SprintDetail } from '@/shared/api'
import { formatRange } from '@/shared/lib/date-range'
import { pluralize } from '@/shared/lib/pluralize'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Badge } from '@/shared/ui/badge'
import { ButtonLink } from '@/shared/ui/button-link'
import { Panel } from '@/shared/ui/panel'

import { EditSprintForm } from './edit-sprint-form'
import { SprintActions } from './sprint-actions'
import { SprintObjectives } from './sprint-objectives'

interface Props {
  projectId: string
  sprint: SprintDetail
  taskCount: number
  report: FeedbackReport
  onSelect: (sprintId: string | null) => void
}

export const SprintDetails = ({ projectId, sprint, taskCount, report, onSelect }: Props) => {
  const canEdit = useCanEdit(projectId)
  const isReadOnly = sprint.status === 'completed' || !canEdit

  return (
    <div className="grid w-[min(720px,100%)] gap-[1.9rem]">
      <header className="-mb-4 flex items-start justify-between gap-4">
        <div>
          <Badge variant={sprint.status}>{sprint.status}</Badge>
          <h2 className="mt-[0.35rem] mb-[0.15rem]">{sprint.name}</h2>
          <p className="text-muted-foreground">{formatRange(sprint.starts_on, sprint.ends_on)}</p>
        </div>
        <SprintActions projectId={projectId} sprint={sprint} report={report} onSelect={onSelect} />
      </header>
      <EditSprintForm
        projectId={projectId}
        sprint={sprint}
        isReadOnly={isReadOnly}
        report={report}
      />
      <SprintObjectives
        projectId={projectId}
        sprint={sprint}
        isReadOnly={isReadOnly}
        report={report}
      />
      <Panel>
        <h3 className="my-4">Tasks</h3>
        <p className="text-muted-foreground">
          {pluralize(taskCount, 'task')} in this sprint. Open the sprint board to create, move, and
          organize work.
        </p>
        <ButtonLink
          to="/projects/$projectId/sprints/$sprintId/tasks"
          params={{ projectId, sprintId: sprint.id }}
        >
          Open sprint tasks
        </ButtonLink>
      </Panel>
    </div>
  )
}
