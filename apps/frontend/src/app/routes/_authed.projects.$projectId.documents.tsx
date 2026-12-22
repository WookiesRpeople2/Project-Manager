import { createFileRoute } from '@tanstack/react-router'
import { z } from 'zod'

import { DocumentsPage } from '@/pages/documents'
import { documentQueries } from '@/shared/api'

const searchSchema = z.object({ doc: z.string().optional().catch(undefined) })

export const Route = createFileRoute('/_authed/projects/$projectId/documents')({
  validateSearch: searchSchema,
  loader: ({ context: { queryClient }, params: { projectId } }) =>
    Promise.all([
      queryClient.ensureQueryData(documentQueries.folders(projectId)),
      queryClient.ensureQueryData(documentQueries.all(projectId)),
    ]),
  component: DocumentsPage,
})
