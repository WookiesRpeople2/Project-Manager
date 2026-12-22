import { useQueryClient } from '@tanstack/react-query'
import { z } from 'zod'

import { ObjectiveList, useToggleObjective } from '@/entities/sprint'
import { $api, sprintQueries, useCanEdit, type SprintDetail } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { useAppForm } from '@/shared/ui/form'
import { Panel } from '@/shared/ui/panel'

const objectiveSchema = z.object({ title: z.string().trim().min(1, 'Title is required') })

interface Props {
  projectId: string
  sprint: SprintDetail
  isReadOnly: boolean
  report: FeedbackReport
}

export const SprintObjectives = ({ projectId, sprint, isReadOnly, report }: Props) => {
  const queryClient = useQueryClient()
  const canEdit = useCanEdit(projectId)
  const refresh = () => queryClient.invalidateQueries(sprintQueries.list(projectId))
  const path = { project_id: projectId, sprint_id: sprint.id }
  const toggle = useToggleObjective(projectId, report.failure)
  const create = $api.useMutation(
    'post',
    '/api/projects/{project_id}/sprints/{sprint_id}/objectives',
    { onSuccess: refresh },
  )
  const remove = $api.useMutation(
    'delete',
    '/api/projects/{project_id}/sprints/{sprint_id}/objectives/{objective_id}',
    { onSuccess: refresh, onError: report.failure },
  )
  const form = useAppForm({
    defaultValues: { title: '' },
    validators: { onSubmit: objectiveSchema },
    onSubmit: async ({ value, formApi }) => {
      report.clear()
      try {
        await create.mutateAsync({ params: { path }, body: { title: value.title.trim() } })
        formApi.reset()
      } catch (error) {
        report.failure(error)
      }
    },
  })

  return (
    <Panel>
      <div className="flex items-center justify-between gap-3">
        <h3 className="my-4">Objectives</h3>
        <span className="text-muted-foreground">
          {sprint.objectives.filter(({ done }) => done).length}/{sprint.objectives.length} done
        </span>
      </div>
      <ObjectiveList
        objectives={sprint.objectives}
        emptyText="No objectives yet."
        onToggle={canEdit ? toggle : undefined}
        renderAction={
          isReadOnly
            ? undefined
            : ({ id }) => (
                <Button
                  variant="outline"
                  onClick={() => remove.mutate({ params: { path: { ...path, objective_id: id } } })}
                >
                  Remove
                </Button>
              )
        }
      />
      {!isReadOnly && (
        <form.AppForm>
          <form.FormElement className="flex flex-wrap items-center gap-[0.45rem]">
            <form.AppField name="title">
              {(field) => <field.TextField placeholder="Add objective…" />}
            </form.AppField>
            <form.SubmitButton>Add</form.SubmitButton>
          </form.FormElement>
        </form.AppForm>
      )}
    </Panel>
  )
}
