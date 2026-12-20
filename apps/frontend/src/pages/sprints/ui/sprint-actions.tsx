import { useQueryClient } from '@tanstack/react-query'

import { $api, projectQueries, sprintQueries, useCanEdit, type SprintDetail } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { ButtonLink } from '@/shared/ui/button-link'
import { useConfirm } from '@/shared/ui/confirm'

interface Props {
  projectId: string
  sprint: SprintDetail
  report: FeedbackReport
  onSelect: (sprintId: string | null) => void
}

export const SprintActions = ({ projectId, sprint, report, onSelect }: Props) => {
  const queryClient = useQueryClient()
  const confirm = useConfirm()
  const canEdit = useCanEdit(projectId)
  const init = { params: { path: { project_id: projectId, sprint_id: sprint.id } } }
  const refresh = () => queryClient.invalidateQueries(sprintQueries.list(projectId))

  const start = $api.useMutation('post', '/api/projects/{project_id}/sprints/{sprint_id}/start', {
    onSuccess: async ({ id, name }) => {
      await refresh()
      onSelect(id)
      report.success(`Started ${name}`)
    },
    onError: report.failure,
  })
  const end = $api.useMutation('post', '/api/projects/{project_id}/sprints/{sprint_id}/end', {
    onSuccess: async ({ id, name }) => {
      await refresh()
      onSelect(id)
      report.success(`Ended ${name}`)
    },
    onError: report.failure,
  })
  const remove = $api.useMutation('delete', '/api/projects/{project_id}/sprints/{sprint_id}', {
    onSuccess: async () => {
      await Promise.all([refresh(), queryClient.invalidateQueries(projectQueries.board(projectId))])
      onSelect(null)
      report.success('Sprint deleted')
    },
    onError: report.failure,
  })

  const confirmEnd = async () => {
    if (await confirm({ title: 'End this sprint?', action: 'End sprint' })) end.mutate(init)
  }
  const confirmRemove = async () => {
    if (await confirm({ title: 'Delete this sprint?', action: 'Delete' })) remove.mutate(init)
  }

  return (
    <div className="flex flex-wrap justify-end gap-[0.45rem]">
      <ButtonLink
        to="/projects/$projectId/sprints/$sprintId/tasks"
        params={{ projectId, sprintId: sprint.id }}
      >
        Open tasks
      </ButtonLink>
      {canEdit && sprint.status === 'planned' && (
        <Button disabled={start.isPending} onClick={() => start.mutate(init)}>
          Start sprint
        </Button>
      )}
      {canEdit && sprint.status === 'active' && (
        <Button disabled={end.isPending} onClick={() => void confirmEnd()}>
          End sprint
        </Button>
      )}
      {canEdit && sprint.status !== 'active' && (
        <Button variant="outline" disabled={remove.isPending} onClick={() => void confirmRemove()}>
          Delete
        </Button>
      )}
    </div>
  )
}
