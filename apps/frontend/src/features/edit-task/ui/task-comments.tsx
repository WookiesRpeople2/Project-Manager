import { useQuery, useQueryClient, useSuspenseQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { z } from 'zod'

import { $api, accountQueries, taskQueries, useCanEdit, type ProjectMember } from '@/shared/api'
import { initials } from '@/shared/lib/initials'
import { Avatar, AvatarFallback } from '@/shared/ui/avatar'
import { Button } from '@/shared/ui/button'
import { useConfirm } from '@/shared/ui/confirm'
import { useAppForm } from '@/shared/ui/form'
import { Markdown } from '@/shared/ui/markdown'

const commentSchema = z.object({ body: z.string().trim().min(1, 'Write a comment first') })
const dateTime = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })

interface Props {
  projectId: string
  taskId: string
  members: readonly ProjectMember[]
  onError: (error: unknown) => void
}

export const TaskComments = ({ projectId, taskId, members, onError }: Props) => {
  const queryClient = useQueryClient()
  const confirm = useConfirm()
  const canEdit = useCanEdit(projectId)
  const { data: user } = useSuspenseQuery(accountQueries.currentUser())
  const commentsQuery = taskQueries.comments(projectId, taskId)
  const { data: comments = [], isSuccess } = useQuery(commentsQuery)
  const refresh = { onSuccess: () => queryClient.invalidateQueries(commentsQuery) }
  const create = $api.useMutation(
    'post',
    '/api/projects/{project_id}/tasks/{task_id}/comments',
    refresh,
  )
  const update = $api.useMutation(
    'patch',
    '/api/projects/{project_id}/tasks/{task_id}/comments/{comment_id}',
    refresh,
  )
  const remove = $api.useMutation(
    'delete',
    '/api/projects/{project_id}/tasks/{task_id}/comments/{comment_id}',
    { ...refresh, onError },
  )
  const path = { project_id: projectId, task_id: taskId }
  const isOwner = members.some(({ user_id, role }) => user_id === user.id && role === 'owner')

  const [editingId, setEditingId] = useState<string | null>(null)

  const removeComment = async (commentId: string) => {
    const isConfirmed = await confirm({ title: 'Delete this comment?', action: 'Delete' })
    if (isConfirmed) remove.mutate({ params: { path: { ...path, comment_id: commentId } } })
  }

  return (
    <div className="grid gap-[0.9rem]">
      {isSuccess && comments.length === 0 && (
        <p className="text-muted-foreground">No comments yet.</p>
      )}
      <ul className="grid gap-5">
        {comments.map(({ id, author_id, author_name, body, created_at }) => (
          <li key={id} className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3">
            <CommentAvatar name={author_name} />
            <div className="min-w-0">
              <div className="flex min-h-8 items-center justify-between gap-3">
                <p className="min-w-0 text-sm wrap-anywhere">
                  <strong>{author_name ?? 'Deleted user'}</strong>{' '}
                  <time dateTime={created_at} className="ml-1 text-xs text-muted-foreground">
                    {dateTime.format(new Date(created_at))}
                  </time>
                </p>
                {canEdit && editingId !== id && (
                  <div className="flex shrink-0">
                    {author_id === user.id && (
                      <Button
                        variant="ghost"
                        size="xs"
                        aria-label="Edit your comment"
                        onClick={() => setEditingId(id)}
                      >
                        Edit
                      </Button>
                    )}
                    {(author_id === user.id || isOwner) && (
                      <Button
                        variant="ghost"
                        size="xs"
                        aria-label={`Delete comment by ${author_name ?? 'deleted user'}`}
                        onClick={() => void removeComment(id)}
                      >
                        Delete
                      </Button>
                    )}
                  </div>
                )}
              </div>
              {canEdit && editingId === id ? (
                <CommentForm
                  id={id}
                  label="Edit your comment"
                  defaultBody={body}
                  action="Save"
                  pendingLabel="Saving…"
                  onSubmit={async (value) => {
                    await update.mutateAsync({
                      params: { path: { ...path, comment_id: id } },
                      body: value,
                    })
                    setEditingId(null)
                  }}
                  onCancel={() => setEditingId(null)}
                  onError={onError}
                />
              ) : (
                <Markdown className="border-0 bg-transparent p-0 wrap-anywhere *:first:mt-0 *:last:mb-0">
                  {body}
                </Markdown>
              )}
            </div>
          </li>
        ))}
      </ul>
      {canEdit && (
        <div className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 border-t border-border pt-4">
          <CommentAvatar name={user.name} />
          <CommentForm
            id="new-comment"
            label="Add a comment"
            action="Comment"
            pendingLabel="Commenting…"
            onSubmit={(value) => create.mutateAsync({ params: { path }, body: value })}
            onError={onError}
          />
        </div>
      )}
    </div>
  )
}

interface CommentFormProps {
  id: string
  label: string
  defaultBody?: string
  action: string
  pendingLabel: string
  onSubmit: (value: z.infer<typeof commentSchema>) => Promise<unknown>
  onCancel?: () => void
  onError: (error: unknown) => void
}

const CommentForm = ({
  id,
  label,
  defaultBody = '',
  action,
  pendingLabel,
  onSubmit,
  onCancel,
  onError,
}: CommentFormProps) => {
  const form = useAppForm({
    defaultValues: { body: defaultBody },
    validators: { onSubmit: commentSchema },
    onSubmit: async ({ value, formApi }) => {
      try {
        await onSubmit(value)
        formApi.reset()
      } catch (error) {
        onError(error)
      }
    },
  })

  return (
    <form.AppForm>
      <form.FormElement className="grid gap-2">
        <form.AppField name="body">
          {(field) => (
            <field.TextareaField
              id={id}
              aria-label={label}
              rows={3}
              placeholder="Add a comment… Markdown works here"
              autoFocus={onCancel !== undefined}
            />
          )}
        </form.AppField>
        <div className="flex justify-end gap-2">
          {onCancel !== undefined && (
            <Button variant="ghost" onClick={onCancel}>
              Cancel
            </Button>
          )}
          <form.SubmitButton pendingLabel={pendingLabel}>{action}</form.SubmitButton>
        </div>
      </form.FormElement>
    </form.AppForm>
  )
}

const CommentAvatar = ({ name }: { name: string | null }) => (
  <Avatar aria-hidden="true">
    <AvatarFallback className="bg-brand-soft text-xs text-brand">
      {name === null ? '?' : initials(name)}
    </AvatarFallback>
  </Avatar>
)
