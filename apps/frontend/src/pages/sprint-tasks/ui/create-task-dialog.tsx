import { useQueryClient } from '@tanstack/react-query'

import {
  emptyTaskForm,
  isEmptySpec,
  TaskDetailsFields,
  TaskLayout,
  TaskSection,
  TaskSpecFields,
  taskTitleSchema,
  upsertTask,
  useUpdateTask,
} from '@/entities/task'
import { $api, type Feature, type ProjectMember, type Task } from '@/shared/api'
import { useFeedback } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { Dialog, DialogClose, DialogContent, DialogTitle } from '@/shared/ui/dialog'
import { FeedbackMessage } from '@/shared/ui/feedback-message'
import { useAppForm } from '@/shared/ui/form'

interface Props {
  projectId: string
  sprintId: string
  columnId: string
  features: readonly Feature[]
  members: readonly ProjectMember[]
  onClose: () => void
  onCreated: (task: Task) => void
}

export const CreateTaskDialog = ({
  projectId,
  sprintId,
  columnId,
  features,
  members,
  onClose,
  onCreated,
}: Props) => {
  const queryClient = useQueryClient()
  const { feedback, report } = useFeedback()
  const create = $api.useMutation('post', '/api/projects/{project_id}/tasks')
  const updateTask = useUpdateTask(projectId)

  const form = useAppForm({
    defaultValues: emptyTaskForm,
    onSubmit: async ({ value: { title, details, spec } }) => {
      report.clear()
      const { error } = taskTitleSchema.safeParse(title)
      if (error !== undefined) {
        report.failure(new Error(error.issues[0]?.message))
        return
      }
      try {
        const task = await create.mutateAsync({
          params: { path: { project_id: projectId } },
          body: { title: title.trim(), column_id: columnId, sprint_id: sprintId, ...details },
        })
        upsertTask(queryClient, projectId, task)
        onCreated(isEmptySpec(spec) ? task : await updateTask(task.id, { spec }))
      } catch (submitError) {
        report.failure(submitError)
      }
    },
  })

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <form.AppForm>
          <form.FormElement className="flex min-h-0 flex-1 flex-col">
            <header className="flex items-center justify-between gap-3 px-5 pt-3">
              <DialogTitle className="font-mono text-sm font-medium text-muted-foreground">
                New task
              </DialogTitle>
              <DialogClose>Close</DialogClose>
            </header>
            <div className="border-b border-border px-5 py-3">
              <form.AppField name="title">
                {(field) => (
                  <field.TextField
                    placeholder="Task title…"
                    className="text-[1.25rem] font-[650]"
                    autoFocus
                  />
                )}
              </form.AppField>
            </div>
            <FeedbackMessage feedback={feedback} className="mx-5 mt-3" />
            <TaskLayout
              sidebar={
                <TaskDetailsFields
                  form={form}
                  fields="details"
                  features={features}
                  members={members}
                />
              }
            >
              <TaskSection title="Description">
                <form.AppField name="details.description">
                  {(field) => (
                    <field.TextareaField
                      aria-label="Description"
                      rows={4}
                      placeholder="What needs to be done?"
                    />
                  )}
                </form.AppField>
              </TaskSection>
              <TaskSection title="Spec">
                <TaskSpecFields form={form} fields="spec" />
              </TaskSection>
            </TaskLayout>
            <footer className="flex justify-end gap-2 border-t border-border px-5 py-3">
              <Button variant="outline" onClick={onClose}>
                Cancel
              </Button>
              <form.SubmitButton pendingLabel="Creating…">Create task</form.SubmitButton>
            </footer>
          </form.FormElement>
        </form.AppForm>
      </DialogContent>
    </Dialog>
  )
}
