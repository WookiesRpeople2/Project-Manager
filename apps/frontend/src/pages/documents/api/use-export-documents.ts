import { useMutation, useQueryClient } from '@tanstack/react-query'

import { documentQueries } from '@/shared/api'
import { downloadBlob } from '@/shared/lib/download-blob'

export const useExportDocuments = (projectId: string, onError: (error: unknown) => void) => {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: () => queryClient.fetchQuery(documentQueries.archive(projectId)),
    onSuccess: (archive) => downloadBlob(archive, 'documents.zip'),
    onError,
  })
}
