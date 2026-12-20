import { useSuspenseQuery } from '@tanstack/react-query'
import { Download, FilePlus, FolderPlus, LoaderCircle, Upload } from 'lucide-react'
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

const ACTION = 'h-9 w-full justify-center border-solid p-0 text-foreground'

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
  const [createMode, setCreateMode] = useState<'folder' | 'doc' | null>(null)
  const params = { path: { project_id: projectId } }

  const toggleMode = (mode: 'folder' | 'doc') =>
    setCreateMode((current) => (current === mode ? null : mode))

  const createFolder = async (name: string) => {
    report.clear()
    await folderMutations.create.mutateAsync({ params, body: { name, parent_id: folderId } })
    setCreateMode(null)
  }

  const createDocument = async (name: string) => {
    report.clear()
    const document = await documentMutations.create.mutateAsync({
      params,
      body: { name, content: `# ${name}\n\n`, folder_id: folderId },
    })
    setCreateMode(null)
    onCreated(document.id)
  }

  const uploadDocument = (file: File) => {
    report.clear()
    documentMutations.upload.mutate(
      { params, body: { file, name: file.name, folder_id: folderId } },
      { onError: report.failure },
    )
  }

  return (
    <aside className="flex min-h-0 flex-col">
      <h2 className="text-[0.95rem]">Library</h2>

      <div className="mt-[0.55rem] mb-[0.35rem] grid grid-cols-4 gap-[0.35rem]">
        {canEdit && (
          <>
            <Tooltip>
              <TooltipTrigger
                render={
                  <Button
                    variant="outline"
                    className={ACTION}
                    aria-label="New folder"
                    aria-expanded={createMode === 'folder'}
                    onClick={() => toggleMode('folder')}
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
                  <Button
                    variant="outline"
                    className={ACTION}
                    aria-label="New doc"
                    aria-expanded={createMode === 'doc'}
                    onClick={() => toggleMode('doc')}
                  />
                }
              >
                <FilePlus />
              </TooltipTrigger>
              <TooltipContent>New doc</TooltipContent>
            </Tooltip>
          </>
        )}
        <Tooltip>
          <TooltipTrigger
            render={
              <Button
                variant="outline"
                className={ACTION}
                aria-label={exportDocuments.isPending ? 'Exporting' : 'Download'}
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
          <TooltipContent>{exportDocuments.isPending ? 'Exporting…' : 'Download'}</TooltipContent>
        </Tooltip>
        {canEdit && (
          <Tooltip>
            <TooltipTrigger
              render={
                <FileButton
                  accept=".pdf,.md,.markdown,.txt,image/*"
                  className={ACTION}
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
        )}
      </div>

      {createMode !== null && (
        <CreateNameForm
          key={createMode}
          placeholder={createMode === 'folder' ? 'Folder name…' : 'Doc title…'}
          onCreate={createMode === 'folder' ? createFolder : createDocument}
          onError={report.failure}
          onCancel={() => setCreateMode(null)}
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
      />
    </aside>
  )
}
