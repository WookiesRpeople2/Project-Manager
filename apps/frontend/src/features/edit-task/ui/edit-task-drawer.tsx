import { useQueryClient } from '@tanstack/react-query'
import { useEffect, useEffectEvent, useRef, useState } from 'react'

import {
  TaskDetailsFields,
  taskFormValues,
  TaskSpecFields,
  taskTitleSchema,
  useDeleteTask,
  useUpdateTask,
  type TaskFormValues,
} from '@/entities/task'
import { taskQueries, useCanEdit, type Feature, type ProjectMember, type Task } from '@/shared/api'
import { useFeedback } from '@/shared/lib/use-feedback'
import { useSaveState } from '@/shared/lib/use-save-state'
import { Button } from '@/shared/ui/button'
import { useConfirm } from '@/shared/ui/confirm'
import { FeedbackMessage } from '@/shared/ui/feedback-message'
import { useAppForm } from '@/shared/ui/form'
import { SaveStatus } from '@/shared/ui/save-status'
import { Sheet, SheetClose, SheetContent, SheetTitle } from '@/shared/ui/sheet'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/ui/tabs'

import { SprintSelect } from './sprint-select'
import { TaskComments } from './task-comments'
import { TaskCommits } from './task-commits'
import { TaskDocuments } from './task-documents'
import { TaskMockups } from './task-mockups'
import { WatchButton } from './watch-button'

const TABS = ['details', 'spec', 'comments', 'docs', 'mockups', 'commits'] as const
const AUTOSAVE_DELAY = 400

interface Props {
  projectId: string
  task: Task
  features: readonly Feature[]
  members: readonly ProjectMember[]
  onClose: () => void
  onUpdated?: (task: Task) => void
}

export const EditTaskDrawer = ({
  projectId,
  task,
  features,
  members,
  onClose,
  onUpdated,
}: Props) => {
  const queryClient = useQueryClient()
  const updateTask = useUpdateTask(projectId)
  const deleteTask = useDeleteTask(projectId)
  const confirm = useConfirm()
  const canEdit = useCanEdit(projectId)
  const { feedback, report } = useFeedback()
  const { state: saveState, track } = useSaveState()
  const [sprintId, setSprintId] = useState(task.sprint_id)
  const [initialValues] = useState(() => taskFormValues(task))
  const savedValues = useRef(initialValues)
  const isDeleted = useRef(false)

  const save = async (patch: Parameters<typeof updateTask>[1]) => {
    report.clear()
    try {
      const updated = await track(() => updateTask(task.id, patch))
      if (updated.assignee_id !== task.assignee_id) {
        void queryClient.invalidateQueries(taskQueries.watchers(projectId, task.id))
      }
      onUpdated?.(updated)
    } catch (error) {
      report.failure(error)
    }
  }

  const form = useAppForm({
    defaultValues: initialValues,
    validators: { onChange: ({ value }) => validateTitle(value.title) },
    listeners: {
      onChangeDebounceMs: AUTOSAVE_DELAY,
      onChange: ({ formApi }) => void formApi.handleSubmit(),
    },
    onSubmit: async ({ value }) => {
      if (isDeleted.current || isSameForm(value, savedValues.current)) return
      savedValues.current = value
      await save({ title: value.title, ...value.details, spec: value.spec })
    },
  })

  const flush = useEffectEvent(() => void form.handleSubmit())
  useEffect(() => () => flush(), [])

  const changeSprint = (next: string | null) => {
    setSprintId(next)
    void save({ sprint_id: next })
  }

  const removeFromSprint = async () => {
    const isConfirmed = await confirm({
      title: 'Remove this task from its sprint?',
      action: 'Remove',
    })
    if (isConfirmed) changeSprint(null)
  }

  const remove = async () => {
    const isConfirmed = await confirm({ title: 'Delete this task?', action: 'Delete' })
    if (!isConfirmed) return
    try {
      isDeleted.current = true
      await deleteTask(task.id)
      onClose()
    } catch (error) {
      isDeleted.current = false
      report.failure(error)
    }
  }

  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent>
        <form.AppForm>
          <header className="flex items-start justify-between gap-3 border-b border-border px-[1.05rem] py-[0.95rem]">
            <div>
              <div className="flex items-center justify-between gap-3">
                <SheetTitle className="font-mono text-[0.7rem] font-medium text-muted-foreground">
                  TASK-{task.task_number}
                </SheetTitle>
                <SaveStatus state={saveState} />
              </div>
              <form.AppField name="title">
                {(field) => (
                  <field.TextField
                    aria-label="Task title"
                    disabled={!canEdit}
                    className="mt-[0.3rem] text-[1.15rem] font-[650]"
                  />
                )}
              </form.AppField>
            </div>
            <div className="flex shrink-0 items-center gap-2">
              <WatchButton
                projectId={projectId}
                taskId={task.id}
                members={members}
                onError={report.failure}
              />
              <SheetClose>Close</SheetClose>
            </div>
          </header>

          <Tabs defaultValue="details">
            <TabsList>
              {TABS.map((tab) => (
                <TabsTrigger key={tab} value={tab}>
                  {tab}
                </TabsTrigger>
              ))}
            </TabsList>
            <FeedbackMessage feedback={feedback} className="mx-4 mt-2" />
            <div className="min-h-0 flex-1 overflow-auto p-4">
              <TabsContent value="details" className="grid gap-[0.9rem]">
                <fieldset disabled={!canEdit} className="contents">
                  <TaskDetailsFields
                    form={form}
                    fields="details"
                    features={features}
                    members={members}
                  >
                    <SprintSelect
                      projectId={projectId}
                      currentSprintId={task.sprint_id}
                      value={sprintId}
                      onChange={changeSprint}
                    />
                  </TaskDetailsFields>
                </fieldset>
                {canEdit && (
                  <div className="my-3 grid gap-[0.45rem]">
                    {sprintId !== null && (
                      <Button variant="outline" onClick={() => void removeFromSprint()}>
                        Remove from sprint
                      </Button>
                    )}
                    <Button variant="destructive" onClick={() => void remove()}>
                      Delete task
                    </Button>
                  </div>
                )}
              </TabsContent>
              <TabsContent value="spec" className="grid gap-[0.9rem]">
                <fieldset disabled={!canEdit} className="contents">
                  <TaskSpecFields form={form} fields="spec" isReadOnly={!canEdit} />
                </fieldset>
              </TabsContent>
              <TabsContent value="comments">
                <TaskComments
                  projectId={projectId}
                  taskId={task.id}
                  members={members}
                  onError={report.failure}
                />
              </TabsContent>
              <TabsContent value="docs">
                <TaskDocuments projectId={projectId} taskId={task.id} onError={report.failure} />
              </TabsContent>
              <TabsContent value="mockups">
                <TaskMockups projectId={projectId} taskId={task.id} onError={report.failure} />
              </TabsContent>
              <TabsContent value="commits">
                <TaskCommits projectId={projectId} task={task} />
              </TabsContent>
            </div>
          </Tabs>
        </form.AppForm>
      </SheetContent>
    </Sheet>
  )
}

const isSameForm = (a: TaskFormValues, b: TaskFormValues): boolean =>
  JSON.stringify(a) === JSON.stringify(b)

const validateTitle = (title: string) => {
  const { error } = taskTitleSchema.safeParse(title)
  return error === undefined ? undefined : { fields: { title: error.issues[0]?.message } }
}
