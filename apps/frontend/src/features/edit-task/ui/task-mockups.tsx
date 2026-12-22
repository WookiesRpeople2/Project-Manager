import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Maximize2, Minimize2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { z } from 'zod'

import { $api, taskQueries, useCanEdit, type TaskMockup } from '@/shared/api'
import { Button } from '@/shared/ui/button'
import { FileButton } from '@/shared/ui/file-button'
import { useAppForm } from '@/shared/ui/form'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/shared/ui/tooltip'

import { MockupPreview } from './mockup-preview'

interface Props {
  projectId: string
  taskId: string
  onError: (error: unknown) => void
}

const embedSchema = z.object({ url: z.string().trim().min(1, 'A URL is required') })

export const TaskMockups = ({ projectId, taskId, onError }: Props) => {
  const queryClient = useQueryClient()
  const canEdit = useCanEdit(projectId)
  const mockupsQuery = taskQueries.mockups(projectId, taskId)
  const { data: mockups = [] } = useQuery(mockupsQuery)
  const refresh = { onSuccess: () => queryClient.invalidateQueries(mockupsQuery), onError }
  const embed = $api.useMutation(
    'post',
    '/api/projects/{project_id}/tasks/{task_id}/mockups',
    refresh,
  )
  const upload = $api.useMutation(
    'post',
    '/api/projects/{project_id}/tasks/{task_id}/mockups/upload',
    refresh,
  )
  const remove = $api.useMutation(
    'delete',
    '/api/projects/{project_id}/tasks/{task_id}/mockups/{mockup_id}',
    refresh,
  )
  const path = { project_id: projectId, task_id: taskId }

  const form = useAppForm({
    defaultValues: { url: '' },
    validators: { onSubmit: embedSchema },
    onSubmit: ({ value, formApi }) => {
      embed.mutate({ params: { path }, body: { url: value.url.trim(), title: 'Embed' } })
      formApi.reset()
    },
  })

  const uploadFile = (file: File, kind: 'html' | 'file') =>
    upload.mutate({ params: { path }, body: { file, kind, title: file.name } })

  return (
    <div className="grid gap-[0.9rem]">
      {canEdit && (
        <>
          <form.AppForm>
            <form.FormElement className="flex items-center gap-[0.45rem]">
              <form.AppField name="url">
                {(field) => <field.TextField placeholder="Figma / iframe URL" required />}
              </form.AppField>
              <form.SubmitButton>Embed</form.SubmitButton>
            </form.FormElement>
          </form.AppForm>
          <div className="flex flex-wrap items-center gap-[0.45rem]">
            <FileButton
              accept=".html,.htm"
              label="Upload HTML"
              disabled={upload.isPending}
              onSelect={(file) => uploadFile(file, 'html')}
            >
              Upload HTML
            </FileButton>
            <FileButton
              accept="image/*,.pdf,.html"
              label="Upload file / PDF / image"
              disabled={upload.isPending}
              onSelect={(file) => uploadFile(file, 'file')}
            >
              Upload file / PDF / image
            </FileButton>
          </div>
        </>
      )}
      {mockups.map((mockup) => (
        <MockupCard
          key={mockup.id}
          projectId={projectId}
          mockup={mockup}
          onRemove={
            canEdit
              ? () => remove.mutate({ params: { path: { ...path, mockup_id: mockup.id } } })
              : undefined
          }
        />
      ))}
    </div>
  )
}

interface MockupCardProps {
  projectId: string
  mockup: TaskMockup
  onRemove: (() => void) | undefined
}

const MockupCard = ({ projectId, mockup, onRemove }: MockupCardProps) => {
  const [isFullscreen, setIsFullscreen] = useState(false)
  const title = mockup.title === '' ? mockup.kind : mockup.title

  useEffect(() => {
    if (!isFullscreen) return undefined
    const exit = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      event.stopPropagation()
      setIsFullscreen(false)
    }
    window.addEventListener('keydown', exit, true)
    return () => window.removeEventListener('keydown', exit, true)
  }, [isFullscreen])

  return (
    <>
      <div className="grid gap-2">
        <div className="flex items-center justify-between gap-3">
          <strong>{title}</strong>
          <div className="flex items-center gap-[0.45rem]">
            <FullscreenButton isFullscreen={false} onClick={() => setIsFullscreen(true)} />
            {onRemove && (
              <Button variant="outline" onClick={onRemove}>
                Remove
              </Button>
            )}
          </div>
        </div>
        <MockupPreview projectId={projectId} mockup={mockup} />
      </div>
      {isFullscreen &&
        createPortal(
          <div className="fixed inset-0 z-[60] flex flex-col bg-background px-6 pt-5 pb-6">
            <div className="mb-4 flex items-center justify-between gap-3">
              <strong>{title}</strong>
              <FullscreenButton isFullscreen onClick={() => setIsFullscreen(false)} />
            </div>
            <div className="flex min-h-0 flex-1 items-center justify-center">
              <MockupPreview projectId={projectId} mockup={mockup} className="h-full min-h-0" />
            </div>
          </div>,
          document.body,
        )}
    </>
  )
}

interface FullscreenButtonProps {
  isFullscreen: boolean
  onClick: () => void
}

const FullscreenButton = ({ isFullscreen, onClick }: FullscreenButtonProps) => (
  <Tooltip>
    <TooltipTrigger
      render={
        <Button
          variant="outline"
          className="size-9"
          aria-label={isFullscreen ? 'Exit full screen' : 'Full screen'}
          aria-pressed={isFullscreen}
          onClick={onClick}
        />
      }
    >
      {isFullscreen ? <Minimize2 /> : <Maximize2 />}
    </TooltipTrigger>
    <TooltipContent>{isFullscreen ? 'Exit full screen' : 'Full screen'}</TooltipContent>
  </Tooltip>
)
