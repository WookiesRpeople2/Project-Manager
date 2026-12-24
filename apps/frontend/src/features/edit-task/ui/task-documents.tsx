import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Link } from '@tanstack/react-router'
import { ChevronDownIcon } from 'lucide-react'
import { useId } from 'react'

import { $api, documentQueries, taskQueries, useCanEdit } from '@/shared/api'
import { Field, FieldLabel } from '@/shared/ui/field'
import { Popover, PopoverContent, PopoverTrigger } from '@/shared/ui/popover'

import { documentTree, folderPaths } from '../model/document-tree'
import { DocumentPicker } from './document-picker'

interface Props {
  projectId: string
  taskId: string
  onError: (error: unknown) => void
}

export const TaskDocuments = ({ projectId, taskId, onError }: Props) => {
  const id = useId()
  const queryClient = useQueryClient()
  const canEdit = useCanEdit(projectId)
  const linkedQuery = taskQueries.documents(projectId, taskId)
  const { data: linked = [] } = useQuery(linkedQuery)
  const { data: all = [], isSuccess } = useQuery(documentQueries.all(projectId))
  const { data: folders = [] } = useQuery(documentQueries.folders(projectId))
  const refresh = { onSuccess: () => queryClient.invalidateQueries(linkedQuery), onError }
  const link = $api.useMutation(
    'post',
    '/api/projects/{project_id}/tasks/{task_id}/documents',
    refresh,
  )
  const unlink = $api.useMutation(
    'delete',
    '/api/projects/{project_id}/tasks/{task_id}/documents/{document_id}',
    refresh,
  )
  const path = { project_id: projectId, task_id: taskId }
  const linkedIds = new Set(linked.map((document) => document.id))
  const paths = folderPaths(documentTree(folders, all))

  const toggle = (documentId: string, isLinked: boolean) =>
    isLinked
      ? link.mutate({ params: { path }, body: { document_id: documentId } })
      : unlink.mutate({ params: { path: { ...path, document_id: documentId } } })

  return (
    <Field className="col-span-full">
      <FieldLabel id={`${id}-label`} htmlFor={id}>
        Docs
      </FieldLabel>
      <Popover>
        <PopoverTrigger
          id={id}
          aria-labelledby={`${id}-label ${id}`}
          disabled={!canEdit || all.length === 0}
          className="flex w-full min-w-0 items-center justify-between gap-1.5 rounded-md border border-input bg-background px-[0.7rem] py-[0.55rem] text-left outline-none focus-visible:border-ring disabled:cursor-not-allowed disabled:opacity-50 data-popup-open:border-ring"
        >
          {linked.length === 0 ? 'None' : `${linked.length} linked`}
          <ChevronDownIcon aria-hidden="true" className="size-4 shrink-0" />
        </PopoverTrigger>
        <PopoverContent aria-label="Link docs">
          <DocumentPicker
            folders={folders}
            documents={all}
            linkedIds={linkedIds}
            onToggle={toggle}
          />
        </PopoverContent>
      </Popover>
      {isSuccess && all.length === 0 && (
        <p className="text-sm font-normal">
          No documents yet. Create one in{' '}
          <Link
            to="/projects/$projectId/documents"
            params={{ projectId }}
            className="text-brand hover:underline"
          >
            Documents
          </Link>
          .
        </p>
      )}
      {linked.length > 0 && (
        <ul className="grid gap-1 font-normal">
          {linked.map((document) => (
            <li key={document.id} className="min-w-0">
              <Link
                to="/projects/$projectId/documents"
                params={{ projectId }}
                search={{ doc: document.id }}
                title={document.name}
                className="block truncate text-brand hover:underline"
              >
                {document.name}
              </Link>
              {paths.get(document.id) && (
                <small className="block truncate" title={paths.get(document.id)}>
                  {paths.get(document.id)}
                </small>
              )}
            </li>
          ))}
        </ul>
      )}
    </Field>
  )
}
