import { useState } from 'react'

import { useCanEdit, type SprintDetail, type SprintStatus } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'

import { CreateSprintForm } from './create-sprint-form'
import { SprintGroup } from './sprint-group'

const GROUPS: { status: SprintStatus; title: string }[] = [
  { status: 'active', title: 'Active' },
  { status: 'planned', title: 'Planned' },
  { status: 'completed', title: 'Completed' },
]

interface Props {
  projectId: string
  sprints: readonly SprintDetail[]
  taskCounts: ReadonlyMap<string, number>
  selectedId: string | undefined
  onSelect: (sprintId: string) => void
  report: FeedbackReport
}

export const SprintSidebar = ({
  projectId,
  sprints,
  taskCounts,
  selectedId,
  onSelect,
  report,
}: Props) => {
  const canEdit = useCanEdit(projectId)
  const [isCreating, setIsCreating] = useState(false)

  return (
    <aside className="flex min-h-0 flex-col gap-3 overflow-auto border-r border-border bg-[rgba(16,18,20,0.72)] px-[0.95rem] pt-4 pb-5 max-[800px]:max-h-[40vh] max-[800px]:border-r-0 max-[800px]:border-b">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-[0.95rem]">Sprints</h2>
        {canEdit && (
          <Button
            variant="outline"
            aria-label="New sprint"
            aria-expanded={isCreating}
            onClick={() => setIsCreating((isOpen) => !isOpen)}
          >
            +
          </Button>
        )}
      </div>

      {isCreating && (
        <CreateSprintForm
          projectId={projectId}
          report={report}
          onClose={() => setIsCreating(false)}
          onCreated={onSelect}
        />
      )}
      {sprints.length === 0 && !isCreating && (
        <p className="my-4 text-muted-foreground">
          No sprints yet.{canEdit && ' Create one to plan work.'}
        </p>
      )}
      {GROUPS.map(({ status, title }) => (
        <SprintGroup
          key={status}
          title={title}
          sprints={sprints.filter((sprint) => sprint.status === status)}
          taskCounts={taskCounts}
          selectedId={selectedId}
          onSelect={onSelect}
        />
      ))}
    </aside>
  )
}
