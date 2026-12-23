import { useQueryClient } from '@tanstack/react-query'

import { $api, projectQueries, type ProjectBoard } from '@/shared/api'

import { updateBoard, upsertTask } from '../model/board-cache'

export const useMoveTask = (projectId: string, onError: (error: unknown) => void) => {
  const queryClient = useQueryClient()
  const { queryKey } = projectQueries.board(projectId)

  return $api.useMutation('patch', '/api/projects/{project_id}/tasks/{task_id}/move', {
    onMutate: ({ params, body }) => {
      const previous = queryClient.getQueryData<ProjectBoard>(queryKey)
      updateBoard(queryClient, projectId, (board) => ({
        ...board,
        tasks: board.tasks.map((task) =>
          task.id === params.path.task_id ? { ...task, ...body } : task,
        ),
      }))
      void queryClient.cancelQueries({ queryKey })
      return previous
    },
    onSuccess: (task) => upsertTask(queryClient, projectId, task),
    onError: (error, _variables, previous) => {
      queryClient.setQueryData(queryKey, previous)
      onError(error)
      return queryClient.invalidateQueries({ queryKey })
    },
  })
}
