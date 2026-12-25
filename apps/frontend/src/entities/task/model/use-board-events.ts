import { useQueryClient, type QueryClient } from '@tanstack/react-query'

import { projectQueries, taskQueries, useProjectSocket, type ProjectEvent } from '@/shared/api'

import {
  removeColumn,
  removeTask,
  updateBoard,
  upsertColumn,
  upsertFeature,
  upsertTask,
} from './board-cache'

interface BoardContext {
  queryClient: QueryClient
  projectId: string
}

type EventType = ProjectEvent['type']
type EventOf<Type extends EventType> = Extract<ProjectEvent, { type: Type }>
type EventHandlers = {
  [Type in EventType]?: (event: EventOf<Type>, context: BoardContext) => void
}

const storeTask = (
  { task }: EventOf<'task.created' | 'task.updated' | 'task.moved'>,
  { queryClient, projectId }: BoardContext,
) => upsertTask(queryClient, projectId, task)

const storeFeature = (
  { feature }: EventOf<'feature.created' | 'feature.updated'>,
  { queryClient, projectId }: BoardContext,
) => upsertFeature(queryClient, projectId, feature)

const storeColumn = (
  { column }: EventOf<'column.created' | 'column.updated'>,
  { queryClient, projectId }: BoardContext,
) => upsertColumn(queryClient, projectId, column)

const refreshCommitCounts = (_event: ProjectEvent, { queryClient, projectId }: BoardContext) =>
  void queryClient.invalidateQueries(projectQueries.commitCounts(projectId))

const refreshComments = (taskId: string, { queryClient, projectId }: BoardContext) =>
  void queryClient.invalidateQueries(taskQueries.comments(projectId, taskId))

const HANDLERS: EventHandlers = {
  'comment.created': ({ comment }, context) => refreshComments(comment.task_id, context),
  'comment.updated': ({ comment }, context) => refreshComments(comment.task_id, context),
  'comment.deleted': ({ task_id }, context) => refreshComments(task_id, context),
  'task.created': storeTask,
  'task.updated': storeTask,
  'task.moved': storeTask,
  'task.deleted': ({ task_id }, { queryClient, projectId }) =>
    removeTask(queryClient, projectId, task_id),
  'feature.created': storeFeature,
  'feature.updated': storeFeature,
  'feature.deleted': ({ feature_id }, { queryClient, projectId }) =>
    updateBoard(queryClient, projectId, (board) => ({
      ...board,
      features: board.features.filter(({ id }) => id !== feature_id),
      tasks: board.tasks.map((task) => ({
        ...task,
        feature_ids: task.feature_ids.filter((id) => id !== feature_id),
      })),
    })),
  'column.created': storeColumn,
  'column.updated': storeColumn,
  'column.deleted': ({ column_id }, { queryClient, projectId }) =>
    removeColumn(queryClient, projectId, column_id),
  'commit.linked': refreshCommitCounts,
  'commits.synced': refreshCommitCounts,
}

const handleEvent = <Type extends EventType>(
  type: Type,
  event: EventOf<Type>,
  context: BoardContext,
) => HANDLERS[type]?.(event, context)

export const useBoardEvents = (projectId: string): void => {
  const queryClient = useQueryClient()
  useProjectSocket(projectId, (event) => handleEvent(event.type, event, { queryClient, projectId }))
}
