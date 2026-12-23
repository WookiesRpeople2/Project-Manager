import { createFileRoute } from '@tanstack/react-router'

import { StatsPage } from '@/pages/stats'
import { projectQueries, sprintQueries } from '@/shared/api'

export const Route = createFileRoute('/_authed/projects/$projectId/stats')({
  loader: ({ context: { queryClient }, params: { projectId } }) =>
    Promise.all([
      queryClient.ensureQueryData(projectQueries.board(projectId)),
      queryClient.ensureQueryData(sprintQueries.list(projectId)),
    ]),
  component: StatsPage,
})
