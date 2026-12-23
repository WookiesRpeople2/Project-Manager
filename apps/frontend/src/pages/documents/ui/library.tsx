import { useSuspenseQuery } from '@tanstack/react-query'
import { Download, FilePlus, FolderPlus, LoaderCircle, Upload, X } from 'lucide-react'
import { useState } from 'react'

import { documentQueries, useCanEdit, type Document } from '@/shared/api'
import type { Feedback, FeedbackReport } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { FeedbackMessage } from '@/shared/ui/feedback-message'
import { FileButton } from '@/shared/ui/file-button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/shared/ui/tooltip'

import { useDocumentMutations, useFolderMutations } from '../api/use-document-mutations'
import { useExportDocuments } from '../api/use-export-documents'
import { CreateNameForm } from './create-name-form'
import { DocumentTree } from './document-tree'

const ACTION = 'size-8 p-0'

interface Props {
  projectId: string
  folderId: string | null
  documents: readonly Document[]
  selectedId: string | null
  feedback: Feedback | null
  report: FeedbackReport
  onOpenFolder: (folderId: string | null) => void
  onSelect: (documentId: string) => void
  onCreated: (documentId: string) => void
}

export const Library = ({
  projectId,
  folderId,
  documents,
  selectedId,
  feedback,
  report,
  onOpenFolder,
  onSelect,
  onCreated,
}: Props) => {
  const { data: folders } = useSuspenseQuery(documentQueries.folders(projectId))
  const canEdit = useCanEdit(projectId)
  const documentMutations = useDocumentMutations()
  const folderMutations = useFolderMutations(projectId)
  const exportDocuments = useExportDocuments(projectId, report.failure)
  const [isNamingFolder, setIsNamingFolder] = useState(false)
  const params = { path: { project_id: projectId } }
  const target = folders.find(({ id }) => id === folderId)
  const targetId = target?.id ?? null

  const createFolder = async (name: string) => {
    report.clear()
    await folderMutations.create.mutateAsync({ params, body: { name, parent_id: targetId } })
    setIsNamingFolder(false)
  }

  const createDocument = (parentId: string | null) => {
    report.clear()
    documentMutations.create.mutate(
      { params, body: { name: 'Untitled', content: '', folder_id: parentId } },
      { onSuccess: ({ id }) => onCreated(id), onError: report.failure },
    )
  }

  const uploadDocument = (file: File) => {
    report.clear()
    documentMutations.upload.mutate(
      { params, body: { file, name: file.name, folder_id: targetId } },
      { onSuccess: ({ id }) => onSelect(id), onError: report.failure },
    )
  }

  return (
    <aside className="sticky top-18 flex h-[calc(100dvh-5.5rem)] min-h-0 flex-col self-start max-[800px]:static max-[800px]:h-auto">
      <div className="flex items-center gap-1">
        <h2 className="mr-auto text-[0.95rem]">Library</h2>
        {canEdit && (
          <>
            <Tooltip>
              <TooltipTrigger
                render={
                  <Button
                    variant="ghost"
                    className={ACTION}
                    aria-label="New folder"
                    aria-expanded={isNamingFolder}
                    onClick={() => setIsNamingFolder((isOpen) => !isOpen)}
                  />
                }
              >
                <FolderPlus />
              </TooltipTrigger>
              <TooltipContent>New folder</TooltipContent>
            </Tooltip>
            <Tooltip>
              <TooltipTrigger
                render={
                  <FileButton
                    accept=".pdf,.md,.markdown,.txt,image/*"
                    className={`${ACTION} justify-center border-none hover:text-foreground`}
                    label={documentMutations.upload.isPending ? 'Uploading' : 'Upload'}
                    disabled={documentMutations.upload.isPending}
                    onSelect={uploadDocument}
                  >
                    {documentMutations.upload.isPending ? (
                      <LoaderCircle className="motion-safe:animate-spin" />
                    ) : (
                      <Upload />
                    )}
                  </FileButton>
                }
              />
              <TooltipContent>
                {documentMutations.upload.isPending ? 'Uploading…' : 'Upload'}
              </TooltipContent>
            </Tooltip>
          </>
        )}
        <Tooltip>
          <TooltipTrigger
            render={
              <Button
                variant="ghost"
                className={ACTION}
                aria-label={exportDocuments.isPending ? 'Exporting' : 'Download all'}
                disabled={exportDocuments.isPending}
                onClick={() => exportDocuments.mutate()}
              />
            }
          >
            {exportDocuments.isPending ? (
              <LoaderCircle className="motion-safe:animate-spin" />
            ) : (
              <Download />
            )}
          </TooltipTrigger>
          <TooltipContent>
            {exportDocuments.isPending ? 'Exporting…' : 'Download all'}
          </TooltipContent>
        </Tooltip>
      </div>

      {canEdit && (
        <div className="my-2 grid gap-1">
          <Button
            variant="outline"
            disabled={documentMutations.create.isPending}
            onClick={() => createDocument(targetId)}
          >
            <FilePlus />
            New doc
          </Button>
          <p className="flex h-6 min-w-0 items-center gap-1 text-xs text-muted-foreground">
            <span className="min-w-0 truncate">
              Adds to{' '}
              <strong className="text-foreground">
                {target?.name ?? 'the top of the library'}
              </strong>
            </span>
            {target !== undefined && (
              <Button
                variant="ghost"
                size="icon"
                aria-label="Add to the top of the library instead"
                onClick={() => onOpenFolder(null)}
              >
                <X />
              </Button>
            )}
          </p>
        </div>
      )}

      {isNamingFolder && (
        <CreateNameForm
          placeholder={target === undefined ? 'Folder name…' : `New folder in ${target.name}…`}
          onCreate={createFolder}
          onError={report.failure}
          onCancel={() => setIsNamingFolder(false)}
        />
      )}
      <FeedbackMessage feedback={feedback} className="my-4" />

      <DocumentTree
        projectId={projectId}
        folders={folders}
        documents={documents}
        selectedId={selectedId}
        report={report}
        onOpenFolder={onOpenFolder}
        onSelect={onSelect}
        onCreateDocument={createDocument}
        onCreateFolder={(parentId) => {
          onOpenFolder(parentId)
          setIsNamingFolder(true)
        }}
      />
    </aside>
  )
}
