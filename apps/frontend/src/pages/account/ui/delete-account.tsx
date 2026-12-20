import { useQueryClient, useSuspenseQuery } from '@tanstack/react-query'
import { useNavigate } from '@tanstack/react-router'
import { z } from 'zod'

import { $api, accountQueries } from '@/shared/api'
import { clearToken } from '@/shared/auth'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { useAppForm } from '@/shared/ui/form'
import { Panel } from '@/shared/ui/panel'

interface Props {
  report: FeedbackReport
}

export const DeleteAccount = ({ report }: Props) => {
  const queryClient = useQueryClient()
  const navigate = useNavigate()
  const { data: user } = useSuspenseQuery(accountQueries.currentUser())
  const remove = $api.useMutation('delete', '/api/auth/me')
  const form = useAppForm({
    defaultValues: { email: '' },
    validators: {
      onSubmit: z.object({
        email: z
          .string()
          .refine((email) => email.trim().toLowerCase() === user.email, `Type ${user.email}`),
      }),
    },
    onSubmit: async ({ value }) => {
      report.clear()
      try {
        await remove.mutateAsync({ body: value })
        clearToken()
        await navigate({ to: '/login' })
        queryClient.clear()
      } catch (error) {
        report.failure(error)
      }
    },
  })

  return (
    <Panel className="gap-3">
      <div className="grid gap-1">
        <h2 className="text-base font-semibold">Delete account</h2>
        <p className="text-sm text-muted-foreground">
          This cannot be undone. Projects where you are the only member are deleted with their tasks
          and files. Shared projects stay, but each one needs another owner first: choose one under
          Members in its settings.
        </p>
      </div>
      <form.AppForm>
        <form.FormElement className="grid max-w-sm gap-[0.85rem]">
          <form.AppField name="email">
            {(field) => (
              <field.TextField
                label={`Type ${user.email} to confirm`}
                type="email"
                autoComplete="off"
              />
            )}
          </form.AppField>
          <form.SubmitButton
            variant="destructive"
            className="justify-self-start"
            pendingLabel="Deleting…"
          >
            Delete account
          </form.SubmitButton>
        </form.FormElement>
      </form.AppForm>
    </Panel>
  )
}
