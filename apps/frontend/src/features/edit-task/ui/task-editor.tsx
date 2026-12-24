import { useStore } from '@tanstack/react-form'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import { Maximize2 } from 'lucide-react'
import {
  useEffect,
  useEffectEvent,
  useId,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from 'react'

import {
  filledFields,
  TaskDetailsFields,
  TaskFieldsMenu,
  taskFormValues,
  TaskLayout,
  TaskSection,
  TaskSpecFields,
  taskTitleSchema,
  useDeleteTask,
  useMoveTask,
  useUpdateTask,
  visibleFields,
  type TaskFormValues,
} from '@/entities/task'
import { taskQueries, useCanEdit, type ProjectBoard, type Task, type TaskField } from '@/shared/api'
import { positionAt, byPosition } from '@/shared/lib/ordering'
import { useFeedback } from '@/shared/lib/use-feedback'
import { useSaveState } from '@/shared/lib/use-save-state'
import { Button } from '@/shared/ui/button'
import { ButtonLink } from '@/shared/ui/button-link'
import { useConfirm } from '@/shared/ui/confirm'
import { FeedbackMessage } from '@/shared/ui/feedback-message'
import { Field, FieldLabel } from '@/shared/ui/field'
import { useAppForm } from '@/shared/ui/form'
import { OptionSelect } from '@/shared/ui/option-select'
import { SaveStatus } from '@/shared/ui/save-status'

import { SidebarDialog } from './sidebar-dialog'
import { SprintSelect } from './sprint-select'
import { TaskComments } from './task-comments'
import { TaskCommits } from './task-commits'
import { TaskDocuments } from './task-documents'
import { TaskMockups } from './task-mockups'
import { WatchButton } from './watch-button'

const AUTOSAVE_DELAY = 400
const dateTime = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })

interface Props {
  projectId: string
  task: Task
  board: ProjectBoard
  heading: ReactNode
  actions: ReactNode
  hasPageLink?: boolean
  canChangeFields?: boolean
  onDeleted: () => void
  onUpdated?: (task: Task) => void
}

export const TaskEditor = ({
  projectId,
  task,
  board,
  heading,
  actions,
  hasPageLink = false,
  canChangeFields = false,
  onDeleted,
  onUpdated,
}: Props) => {
  const { columns, features, members } = board
  const queryClient = useQueryClient()
  const navigate = useNavigate()
  const updateTask = useUpdateTask(projectId)
  const deleteTask = useDeleteTask(projectId)
  const confirm = useConfirm()
  const canEdit = useCanEdit(projectId)
  const statusId = useId()
  const { feedback, report } = useFeedback()
  const moveTask = useMoveTask(projectId, report.failure)
  const { state: saveState, track } = useSaveState()
  const [sprintId, setSprintId] = useState(task.sprint_id)
  const [hiddenFields, setHiddenFields] = useState(task.hidden_fields)
  const { data: documents = [] } = useQuery(taskQueries.documents(projectId, task.id))
  const { data: mockups = [] } = useQuery(taskQueries.mockups(projectId, task.id))
  const { data: commits = [] } = useQuery(taskQueries.commits(projectId, task.id))
  const [initialValues] = useState(() => taskFormValues(task))
  const savedValues = useRef(initialValues)
  const isDeleted = useRef(false)
  const lastSave = useRef(Promise.resolve())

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
      lastSave.current = save({ title: value.title, ...value.details, spec: value.spec })
      await lastSave.current
    },
  })

  const values = useStore(form.store, (state) => state.values)
  const filled: TaskField[] = [
    ...filledFields(values),
    ...(documents.length > 0 ? ['docs' as const] : []),
    ...(mockups.length > 0 ? ['mockups' as const] : []),
    ...(commits.length > 0 ? ['commits' as const] : []),
  ]
  const visible = visibleFields(hiddenFields, filled)

  const flush = useEffectEvent(() => void form.handleSubmit())
  useEffect(() => () => flush(), [])

  const openPage = async (event: MouseEvent) => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
    event.preventDefault()
    await lastSave.current
    await form.handleSubmit()
    await navigate({
      to: '/projects/$projectId/tasks/$taskId',
      params: { projectId, taskId: task.id },
    })
  }

  const changeSprint = (next: string | null) => {
    setSprintId(next)
    void save({ sprint_id: next })
  }

  const changeFields = (next: TaskField[]) => {
    setHiddenFields(next)
    void save({ hidden_fields: next })
  }

  const changeColumn = (columnId: string | null) => {
    if (columnId === null || columnId === task.column_id) return
    report.clear()
    const siblings = board.tasks
      .filter(({ column_id }) => column_id === columnId)
      .toSorted(byPosition)
    moveTask.mutate({
      params: { path: { project_id: projectId, task_id: task.id } },
      body: { column_id: columnId, position: positionAt(siblings, siblings.length) },
    })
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
      onDeleted()
    } catch (error) {
      isDeleted.current = false
      report.failure(error)
    }
  }

  return (
    <form.AppForm>
      <header className="flex flex-wrap items-center justify-between gap-3 px-5 pt-3">
        <div className="flex items-center gap-3">
          {heading}
          <SaveStatus state={saveState} className="text-left" />
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <WatchButton
            projectId={projectId}
            taskId={task.id}
            members={members}
            onError={report.failure}
          />
          {hasPageLink && (
            <ButtonLink
              to="/projects/$projectId/tasks/$taskId"
              params={{ projectId, taskId: task.id }}
              onClick={(event) => void openPage(event)}
              className="border border-border bg-transparent text-foreground hover:bg-secondary"
            >
              <Maximize2 aria-hidden="true" />
              Full page
            </ButtonLink>
          )}
          {actions}
        </div>
      </header>
      <div className="border-b border-border px-5 py-3">
        <form.AppField name="title">
          {(field) => (
            <field.TextField
              aria-label="Task title"
              disabled={!canEdit}
              className="text-[1.25rem] font-[650]"
            />
          )}
        </form.AppField>
      </div>
      <FeedbackMessage feedback={feedback} className="mx-5 mt-3" />
      <TaskLayout
        sidebar={
          <>
            <fieldset disabled={!canEdit} className="contents">
              <Field>
                <FieldLabel htmlFor={statusId}>Status</FieldLabel>
                <OptionSelect
                  id={statusId}
                  value={task.column_id}
                  onValueChange={changeColumn}
                  options={columns
                    .toSorted(byPosition)
                    .map(({ id, name }) => ({ value: id, label: name }))}
                />
              </Field>
              <TaskDetailsFields
                form={form}
                fields="details"
                features={features}
                members={members}
                visible={visible}
              >
                <SprintSelect
                  projectId={projectId}
                  currentSprintId={task.sprint_id}
                  value={sprintId}
                  onChange={changeSprint}
                />
              </TaskDetailsFields>
            </fieldset>
            {visible.includes('docs') && (
              <TaskDocuments projectId={projectId} taskId={task.id} onError={report.failure} />
            )}
            {visible.includes('mockups') && (
              <SidebarDialog title="Mockups" count={mockups.length}>
                <TaskMockups projectId={projectId} taskId={task.id} onError={report.failure} />
              </SidebarDialog>
            )}
            {visible.includes('commits') && (
              <SidebarDialog title="Commits" count={commits.length}>
                <TaskCommits projectId={projectId} task={task} />
              </SidebarDialog>
            )}
            {canEdit && canChangeFields && (
              <TaskFieldsMenu hidden={hiddenFields} filled={filled} onChange={changeFields} />
            )}
            {canEdit && (
              <div className="col-span-full mt-3 grid gap-[0.45rem]">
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
            <p className="col-span-full border-t border-border pt-3 text-xs text-muted-foreground">
              Created {dateTime.format(new Date(task.created_at))}
              <br />
              Updated {dateTime.format(new Date(task.updated_at))}
            </p>
          </>
        }
        requirements={
          visible.includes('requirements') ? (
            <fieldset disabled={!canEdit} className="contents">
              <TaskSpecFields form={form} fields="spec" isReadOnly={!canEdit} />
            </fieldset>
          ) : undefined
        }
      >
        <fieldset disabled={!canEdit} className="contents">
          <TaskSection title="Description">
            <form.AppField name="details.description">
              {(field) => <field.TextareaField aria-label="Description" rows={4} />}
            </form.AppField>
          </TaskSection>
        </fieldset>
        <TaskSection title="Comments">
          <TaskComments
            projectId={projectId}
            taskId={task.id}
            members={members}
            onError={report.failure}
          />
        </TaskSection>
      </TaskLayout>
    </form.AppForm>
  )
}

const isSameForm = (a: TaskFormValues, b: TaskFormValues): boolean =>
  JSON.stringify(a) === JSON.stringify(b)

const validateTitle = (title: string) => {
  const { error } = taskTitleSchema.safeParse(title)
  return error === undefined ? undefined : { fields: { title: error.issues[0]?.message } }
}
