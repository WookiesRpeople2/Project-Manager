import { useSuspenseQuery } from '@tanstack/react-query'
import { getRouteApi } from '@tanstack/react-router'
import { useMemo, useState } from 'react'

import { useDeleteTask, useMoveTask } from '@/entities/task'
import { EditTaskDialog } from '@/features/edit-task'
import { TaskBoard } from '@/features/task-board'
import { projectQueries, sprintQueries, useCanEdit, type Task } from '@/shared/api'
import { useFeedback } from '@/shared/lib/use-feedback'
import { Badge } from '@/shared/ui/badge'
import { useConfirm } from '@/shared/ui/confirm'
import { FeedbackMessage } from '@/shared/ui/feedback-message'

import { CreateTaskDialog } from './create-task-dialog'
import { SprintSummary } from './sprint-summary'

type OpenDialog = { kind: 'edit'; taskId: string } | { kind: 'create'; columnId: string }

const route = getRouteApi('/_authed/projects/$projectId/sprints/$sprintId/tasks')

export const SprintTasksPage = () => {
  const { projectId, sprintId } = route.useParams()
  const { data: sprint } = useSuspenseQuery(sprintQueries.detail(projectId, sprintId))
  const { data: board } = useSuspenseQuery(projectQueries.board(projectId))
  const { data: commitCounts } = useSuspenseQuery(projectQueries.commitCounts(projectId))
  const { feedback, report } = useFeedback()
  const [dialog, setDialog] = useState<OpenDialog | null>(null)
  const moveTask = useMoveTask(projectId, report.failure)
  const deleteTask = useDeleteTask(projectId)
  const confirm = useConfirm()

  const countsByTask = useMemo(
    () => new Map(commitCounts.map(({ task_id, count }) => [task_id, count])),
    [commitCounts],
  )
  const tasks = board.tasks.filter((task) => task.sprint_id === sprintId)
  const isCompleted = sprint.status === 'completed'
  const canEdit = useCanEdit(projectId)
  const isReadOnly = isCompleted || !canEdit
  const edited = dialog?.kind === 'edit' && board.tasks.find(({ id }) => id === dialog.taskId)
  const closeDialog = () => setDialog(null)

  const removeTask = async (task: Task) => {
    const isConfirmed = await confirm({
      title: `Delete TASK-${task.task_number}?`,
      action: 'Delete',
    })
    if (!isConfirmed) return
    try {
      await deleteTask(task.id)
      report.success(`Deleted TASK-${task.task_number}`)
    } catch (error) {
      report.failure(error)
    }
  }

  return (
    <div className="flex flex-1 flex-col overflow-hidden">
      <div className="grid min-h-0 w-full flex-1 grid-cols-[minmax(240px,300px)_minmax(0,1fr)] border-t border-border max-[980px]:grid-cols-1">
        <SprintSummary
          projectId={projectId}
          sprint={sprint}
          tasks={board.tasks}
          isReadOnly={isReadOnly}
          report={report}
        />
        <section className="flex min-h-0 min-w-0 flex-col overflow-hidden">
          <div className="flex flex-wrap items-center gap-2 px-[1.15rem] py-2">
            <h1 className="font-semibold">{sprint.name}</h1>
            <Badge variant={sprint.status}>{sprint.status}</Badge>
          </div>
          <FeedbackMessage feedback={feedback} className="px-[1.15rem] py-2" />
          {isCompleted && (
            <p className="px-[1.15rem] py-2 text-muted-foreground">
              This sprint is completed — tasks are read-only here.
            </p>
          )}
          <TaskBoard
            board={board}
            tasks={tasks}
            commitCounts={countsByTask}
            onOpenTask={({ id }) => setDialog({ kind: 'edit', taskId: id })}
            onMove={
              isReadOnly
                ? undefined
                : (taskId, { columnId, position }, handlers) =>
                    moveTask.mutate(
                      {
                        params: { path: { project_id: projectId, task_id: taskId } },
                        body: { column_id: columnId, position },
                      },
                      handlers,
                    )
            }
            onAddTask={
              isReadOnly ? undefined : (columnId) => setDialog({ kind: 'create', columnId })
            }
            onDeleteTask={isReadOnly ? undefined : (task) => void removeTask(task)}
          />
        </section>
      </div>

      {dialog?.kind === 'create' && (
        <CreateTaskDialog
          projectId={projectId}
          sprintId={sprintId}
          columnId={dialog.columnId}
          features={board.features}
          members={board.members}
          onClose={closeDialog}
          onCreated={(task) => {
            setDialog({ kind: 'edit', taskId: task.id })
            report.success(`Created TASK-${task.task_number}`)
          }}
        />
      )}
      {edited && (
        <EditTaskDialog
          key={edited.id}
          projectId={projectId}
          task={edited}
          board={board}
          canChangeFields
          onClose={closeDialog}
          onUpdated={(task) => {
            if (task.sprint_id === sprintId) return
            closeDialog()
            report.success(`TASK-${task.task_number} removed from sprint`)
          }}
        />
      )}
    </div>
  )
}
