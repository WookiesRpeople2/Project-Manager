import { createFileRoute } from '@tanstack/react-router'
import { z } from 'zod'

import { SettingsPage } from '@/pages/settings'
import { accountQueries, projectQueries, sprintQueries } from '@/shared/api'

const searchSchema = z.object({
  github: z.enum(['connected', 'error']).optional().catch(undefined),
  message: z.string().optional().catch(undefined),
})

export const Route = createFileRoute('/_authed/projects/$projectId/settings')({
  validateSearch: searchSchema,
  loader: ({ context: { queryClient }, params: { projectId } }) =>
    Promise.all([
      queryClient.ensureQueryData(accountQueries.github()),
      queryClient.ensureQueryData(sprintQueries.automation(projectId)),
      queryClient.ensureQueryData(projectQueries.board(projectId)),
      queryClient.ensureQueryData(projectQueries.members(projectId)),
      queryClient.ensureQueryData(projectQueries.repos(projectId)),
    ]),
  component: SettingsPage,
})
