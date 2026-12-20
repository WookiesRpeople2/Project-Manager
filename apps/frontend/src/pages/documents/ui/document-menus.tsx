import { useSuspenseQuery } from '@tanstack/react-query'
import {
  Check,
  Ellipsis,
  FolderInput,
  Maximize2,
  Minimize2,
  Pencil,
  Pin,
  PinOff,
  Trash,
} from 'lucide-react'

import { documentQueries, useCanEdit, type Document } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from '@/shared/ui/dropdown-menu'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/shared/ui/tooltip'

import { useDocumentMutations } from '../api/use-document-mutations'

interface Props {
  projectId: string
  document: Document
  isFullscreen: boolean
  report: FeedbackReport
  onToggleFullscreen: () => void
  onClose: () => void
  editing?: { isActive: boolean; onToggle: () => void }
  onBeforeRemove?: () => void
}

export const DocumentMenus = ({
  projectId,
  document,
  isFullscreen,
  report,
  onToggleFullscreen,
  onClose,
  editing,
  onBeforeRemove,
}: Props) => {
  const { data: folders } = useSuspenseQuery(documentQueries.folders(projectId))
  const canEdit = useCanEdit(projectId)
  const { update, togglePin, remove } = useDocumentMutations()
  const params = { path: { project_id: projectId, doc_id: document.id } }
  const options = { onError: report.failure }

  const move = (folderId: string | null) =>
    update.mutate({ params, body: { folder_id: folderId } }, options)

  const removeDocument = () => {
    onBeforeRemove?.()
    remove.mutate({ params }, { ...options, onSuccess: onClose })
  }

  return (
    <>
      <Tooltip>
        <TooltipTrigger
          render={
            <Button
              variant="outline"
              className="size-9"
              aria-label={isFullscreen ? 'Exit full screen' : 'Full screen'}
              aria-pressed={isFullscreen}
              onClick={onToggleFullscreen}
            />
          }
        >
          {isFullscreen ? <Minimize2 /> : <Maximize2 />}
        </TooltipTrigger>
        <TooltipContent>{isFullscreen ? 'Exit full screen' : 'Full screen'}</TooltipContent>
      </Tooltip>
      {canEdit && (
        <DropdownMenu>
          <Tooltip>
            <TooltipTrigger
              render={
                <DropdownMenuTrigger
                  render={
                    <Button variant="outline" className="size-9" aria-label="More">
                      <Ellipsis />
                    </Button>
                  }
                />
              }
            />
            <TooltipContent>More</TooltipContent>
          </Tooltip>
          <DropdownMenuContent align="end">
            <DropdownMenuSub>
              <DropdownMenuSubTrigger>
                <FolderInput />
                Move to
              </DropdownMenuSubTrigger>
              <DropdownMenuSubContent side="left">
                <DropdownMenuRadioGroup value={document.folder_id} onValueChange={move}>
                  <DropdownMenuRadioItem value={null}>/</DropdownMenuRadioItem>
                  {folders.map(({ id, name }) => (
                    <DropdownMenuRadioItem key={id} value={id}>
                      {name}
                    </DropdownMenuRadioItem>
                  ))}
                </DropdownMenuRadioGroup>
              </DropdownMenuSubContent>
            </DropdownMenuSub>
            {editing && (
              <DropdownMenuItem onClick={editing.onToggle}>
                {editing.isActive ? <Check /> : <Pencil />}
                {editing.isActive ? 'Done editing' : 'Edit'}
              </DropdownMenuItem>
            )}
            <DropdownMenuItem onClick={() => togglePin.mutate({ params }, options)}>
              {document.pinned ? <PinOff /> : <Pin />}
              {document.pinned ? 'Unpin' : 'Pin'}
            </DropdownMenuItem>
            <DropdownMenuItem variant="destructive" onClick={removeDocument}>
              <Trash />
              Delete
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      )}
    </>
  )
}
