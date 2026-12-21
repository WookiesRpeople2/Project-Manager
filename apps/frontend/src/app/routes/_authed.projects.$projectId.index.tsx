import { createFileRoute } from '@tanstack/react-router'
import { z } from 'zod'

import { BoardPage } from '@/pages/board'
import { projectQueries, sprintQueries } from '@/shared/api'

const searchSchema = z.object({ task: z.string().optional().catch(undefined) })

export const Route = createFileRoute('/_authed/projects/$projectId/')({
  validateSearch: searchSchema,
  loader: ({ context: { queryClient }, params: { projectId } }) =>
    Promise.all([
      queryClient.ensureQueryData(projectQueries.board(projectId)),
      queryClient.ensureQueryData(sprintQueries.list(projectId)),
      queryClient.ensureQueryData(projectQueries.commitCounts(projectId)),
    ]),
  component: BoardPage,
})
