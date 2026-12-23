import { useStore } from '@tanstack/react-form'
import { useQueryClient } from '@tanstack/react-query'
import { useRef, useState } from 'react'

import {
  emptyTaskForm,
  filledFields,
  isEmptySpec,
  OPTIONAL_FIELDS,
  TaskDetailsFields,
  TaskFieldsMenu,
  TaskLayout,
  TaskSection,
  TaskSpecFields,
  taskTitleSchema,
  upsertTask,
  useUpdateTask,
  visibleFields,
} from '@/entities/task'
import { $api, type Feature, type ProjectMember, type Task, type TaskField } from '@/shared/api'
import { useFeedback } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { Dialog, DialogClose, DialogContent, DialogTitle } from '@/shared/ui/dialog'
import { FeedbackMessage } from '@/shared/ui/feedback-message'
import { useAppForm } from '@/shared/ui/form'
import { Textarea } from '@/shared/ui/textarea'

const AFTER_CREATION = new Set<TaskField>(['docs', 'mockups', 'commits'])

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
  const createComment = $api.useMutation(
    'post',
    '/api/projects/{project_id}/tasks/{task_id}/comments',
  )
  const updateTask = useUpdateTask(projectId)
  const [comment, setComment] = useState('')
  const createdTask = useRef<Task | null>(null)

  const [hiddenFields, setHiddenFields] = useState<TaskField[]>(() =>
    OPTIONAL_FIELDS.map(({ value }) => value),
  )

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
        const fields = { title: title.trim(), hidden_fields: hiddenFields, ...details }
        const isRetry = createdTask.current !== null
        const created =
          createdTask.current ??
          (await create.mutateAsync({
            params: { path: { project_id: projectId } },
            body: { column_id: columnId, sprint_id: sprintId, ...fields },
          }))
        createdTask.current = created
        if (!isRetry) upsertTask(queryClient, projectId, created)
        const task =
          isRetry || !isEmptySpec(spec)
            ? await updateTask(created.id, { ...fields, spec })
            : created
        if (comment.trim() !== '') {
          await createComment.mutateAsync({
            params: { path: { project_id: projectId, task_id: task.id } },
            body: { body: comment },
          })
        }
        onCreated(task)
      } catch (submitError) {
        report.failure(submitError)
      }
    },
  })

  const filled = filledFields(useStore(form.store, (state) => state.values))
  const visible = visibleFields(hiddenFields, filled)
  const later = OPTIONAL_FIELDS.filter(
    ({ value }) => AFTER_CREATION.has(value) && visible.includes(value),
  ).map(({ label }) => label)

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
                <>
                  <TaskDetailsFields
                    form={form}
                    fields="details"
                    features={features}
                    members={members}
                    visible={visible}
                  />
                  <TaskFieldsMenu
                    hidden={hiddenFields}
                    filled={filled}
                    onChange={setHiddenFields}
                  />
                  {later.length > 0 && (
                    <p className="col-span-full text-sm text-muted-foreground">
                      Ready to fill in once the task is created: {later.join(', ')}.
                    </p>
                  )}
                </>
              }
              requirements={
                visible.includes('requirements') ? (
                  <TaskSpecFields form={form} fields="spec" />
                ) : undefined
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
              <TaskSection title="Comments">
                <Textarea
                  aria-label="First comment"
                  rows={3}
                  value={comment}
                  onChange={(event) => setComment(event.target.value)}
                  placeholder="Add a first comment… Markdown works here"
                />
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
