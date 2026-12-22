import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Link } from '@tanstack/react-router'

import { $api, documentQueries, taskQueries, useCanEdit } from '@/shared/api'
import { Button } from '@/shared/ui/button'
import { useAppForm } from '@/shared/ui/form'
import { OptionSelect } from '@/shared/ui/option-select'

interface Props {
  projectId: string
  taskId: string
  onError: (error: unknown) => void
}

const pinnedName = ({ pinned, name }: { pinned: boolean; name: string }) =>
  pinned ? `[pinned] ${name}` : name

const defaultValues: { documentId: string | null } = { documentId: null }

export const TaskDocuments = ({ projectId, taskId, onError }: Props) => {
  const queryClient = useQueryClient()
  const canEdit = useCanEdit(projectId)
  const linkedQuery = taskQueries.documents(projectId, taskId)
  const linked = useQuery(linkedQuery)
  const all = useQuery(documentQueries.all(projectId))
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

  const linkedIds = new Set(linked.data?.map(({ id }) => id))
  const linkable = all.data?.filter(({ id }) => !linkedIds.has(id)) ?? []
  const path = { project_id: projectId, task_id: taskId }

  const form = useAppForm({
    defaultValues,
    onSubmit: ({ value, formApi }) => {
      if (value.documentId === null) return
      link.mutate({ params: { path }, body: { document_id: value.documentId } })
      formApi.reset()
    },
  })

  return (
    <div className="grid gap-[0.9rem]">
      {canEdit && (
        <form.AppForm>
          <form.FormElement className="flex items-center gap-[0.45rem]">
            <form.AppField name="documentId">
              {(field) => (
                <OptionSelect
                  aria-label="Document to link"
                  value={field.state.value}
                  onValueChange={field.handleChange}
                  options={[
                    { value: null, label: 'Link a document…' },
                    ...linkable.map((document) => ({
                      value: document.id,
                      label: `${pinnedName(document)} (${document.kind})`,
                    })),
                  ]}
                />
              )}
            </form.AppField>
            <form.Subscribe selector={({ values }) => values.documentId}>
              {(documentId) => (
                <form.SubmitButton disabled={documentId === null}>Link</form.SubmitButton>
              )}
            </form.Subscribe>
          </form.FormElement>
        </form.AppForm>
      )}
      {all.data?.length === 0 && (
        <p className="text-muted-foreground">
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
      {linked.data?.length === 0 && (
        <p className="text-muted-foreground">No documents linked to this task.</p>
      )}
      <ul className="grid gap-2">
        {linked.data?.map((document) => (
          <li
            key={document.id}
            className="flex items-center justify-between gap-3 rounded-md border border-border px-[0.65rem] py-[0.55rem]"
          >
            <Link
              to="/projects/$projectId/documents"
              params={{ projectId }}
              search={{ doc: document.id }}
              className="min-w-0 flex-1 hover:underline"
            >
              {pinnedName(document)}
              <small className="text-muted-foreground"> {document.kind}</small>
            </Link>
            {canEdit && (
              <Button
                variant="outline"
                onClick={() =>
                  unlink.mutate({ params: { path: { ...path, document_id: document.id } } })
                }
              >
                Unlink
              </Button>
            )}
          </li>
        ))}
      </ul>
    </div>
  )
}
