import { useSuspenseQuery } from '@tanstack/react-query'
import { getRouteApi } from '@tanstack/react-router'
import { cn } from 'cn'
import { useEffect, useState } from 'react'

import { documentQueries, useCanEdit } from '@/shared/api'
import { useFeedback } from '@/shared/lib/use-feedback'

import { DocumentViewer } from './document-viewer'
import { Library } from './library'

const route = getRouteApi('/_authed/projects/$projectId/documents')

export const DocumentsPage = () => {
  const { projectId } = route.useParams()
  const [folderId, setFolderId] = useState<string | null>(null)
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [createdId, setCreatedId] = useState<string | null>(null)
  const [isFullscreen, setIsFullscreen] = useState(false)
  const { data: documents } = useSuspenseQuery(documentQueries.all(projectId))
  const { feedback, report } = useFeedback()
  const canEdit = useCanEdit(projectId)
  const selected = documents.find(({ id }) => id === selectedId)

  useEffect(() => {
    if (!isFullscreen) return undefined
    const exit = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setIsFullscreen(false)
    }
    window.addEventListener('keydown', exit)
    return () => window.removeEventListener('keydown', exit)
  }, [isFullscreen])

  const openFolder = (nextFolderId: string | null) => {
    setFolderId(nextFolderId)
  }

  const openCreated = (documentId: string) => {
    setCreatedId(documentId)
    setSelectedId(documentId)
  }

  const closeDocument = () => {
    setSelectedId(null)
    setIsFullscreen(false)
  }

  return (
    <div className="flex flex-1 flex-col">
      <main
        className={cn(
          'mx-auto grid w-full flex-1 items-stretch',
          isFullscreen
            ? 'fixed inset-0 z-40 grid-cols-1 overflow-y-auto bg-background'
            : 'max-w-[1480px] grid-cols-[300px_minmax(0,1fr)] gap-4 px-[1.35rem] py-4 max-[800px]:grid-cols-1',
        )}
      >
        {!isFullscreen && (
          <Library
            projectId={projectId}
            folderId={folderId}
            documents={documents}
            selectedId={selectedId}
            feedback={feedback}
            report={report}
            onOpenFolder={openFolder}
            onSelect={setSelectedId}
            onCreated={openCreated}
          />
        )}
        <section
          className={cn(
            'flex h-full min-h-0 min-w-0 flex-col bg-card',
            isFullscreen
              ? 'min-h-screen px-6 pt-5 pb-6'
              : 'rounded-md border border-border px-5 pt-[1.15rem] pb-5 max-[800px]:min-h-[70vh]',
          )}
        >
          {selected === undefined ? (
            <p className="my-4 py-8 text-muted-foreground">
              {canEdit
                ? 'Create a doc to write, or upload a PDF / file.'
                : 'Select a document to read.'}
            </p>
          ) : (
            <DocumentViewer
              key={selected.id}
              projectId={projectId}
              document={selected}
              startsEditing={selected.id === createdId}
              isFullscreen={isFullscreen}
              report={report}
              onToggleFullscreen={() => setIsFullscreen((isOpen) => !isOpen)}
              onClose={closeDocument}
            />
          )}
        </section>
      </main>
    </div>
  )
}
