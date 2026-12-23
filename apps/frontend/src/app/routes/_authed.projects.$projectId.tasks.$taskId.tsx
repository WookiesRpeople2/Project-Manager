import { createFileRoute } from '@tanstack/react-router'

import { TaskPage } from '@/pages/task'
import { projectQueries, sprintQueries } from '@/shared/api'

export const Route = createFileRoute('/_authed/projects/$projectId/tasks/$taskId')({
  loader: ({ context: { queryClient }, params: { projectId } }) =>
    Promise.all([
      queryClient.ensureQueryData(projectQueries.board(projectId)),
      queryClient.ensureQueryData(sprintQueries.list(projectId)),
    ]),
  component: TaskPage,
})
