import { useQuery } from '@tanstack/react-query'

import { documentQueries, type Document } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'

import { isTextDocument } from '../model/document-text'
import { FilePreview } from './file-preview'
import { TextDocument } from './text-document'

export interface DocumentViewerProps {
  projectId: string
  document: Document
  isNew: boolean
  isFullscreen: boolean
  report: FeedbackReport
  onToggleFullscreen: () => void
  onClose: () => void
}

export const DocumentViewer = (props: DocumentViewerProps) => {
  const { projectId, document } = props
  const isText = isTextDocument(document)
  const { data: content, isPending } = useQuery({
    ...documentQueries.content(projectId, document.id),
    enabled: isText,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  })

  if (!isText) return <FilePreview {...props} />
  if (isPending) return <p className="my-4 text-muted-foreground">Loading…</p>
  return <TextDocument {...props} initialContent={typeof content === 'string' ? content : ''} />
}
