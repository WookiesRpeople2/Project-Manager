import { useQueryClient, useSuspenseQuery } from '@tanstack/react-query'
import { z } from 'zod'

import { $api, accountQueries } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { useAppForm } from '@/shared/ui/form'
import { Panel } from '@/shared/ui/panel'

const passwordSchema = z
  .object({
    current: z.string(),
    next: z.string().min(6, 'Use at least 6 characters'),
    confirmation: z.string(),
  })
  .refine(({ next, confirmation }) => next === confirmation, {
    path: ['confirmation'],
    message: 'Passwords do not match',
  })

interface Props {
  report: FeedbackReport
}

export const PasswordForm = ({ report }: Props) => {
  const queryClient = useQueryClient()
  const { data: user } = useSuspenseQuery(accountQueries.currentUser())
  const change = $api.useMutation('put', '/api/auth/password')
  const form = useAppForm({
    defaultValues: { current: '', next: '', confirmation: '' },
    validators: { onSubmit: passwordSchema },
    onSubmit: async ({ value, formApi }) => {
      report.clear()
      try {
        const updated = await change.mutateAsync({
          body: {
            new_password: value.next,
            ...(user.has_password ? { current_password: value.current } : {}),
          },
        })
        queryClient.setQueryData(accountQueries.currentUser().queryKey, updated)
        formApi.reset()
        report.success(user.has_password ? 'Password changed' : 'Password set')
      } catch (error) {
        report.failure(error)
      }
    },
  })

  return (
    <Panel className="gap-3">
      <div className="grid gap-1">
        <h2 className="text-base font-semibold">Password</h2>
        {!user.has_password && (
          <p className="text-sm text-muted-foreground">
            You sign in with emailed links. Set a password to sign in with it too.
          </p>
        )}
      </div>
      <form.AppForm>
        <form.FormElement className="grid max-w-sm gap-[0.85rem]">
          <input
            type="text"
            name="username"
            autoComplete="username"
            value={user.email}
            readOnly
            hidden
          />
          {user.has_password && (
            <form.AppField name="current">
              {(field) => (
                <field.TextField
                  label="Current password"
                  type="password"
                  autoComplete="current-password"
                />
              )}
            </form.AppField>
          )}
          <form.AppField name="next">
            {(field) => (
              <field.TextField label="New password" type="password" autoComplete="new-password" />
            )}
          </form.AppField>
          <form.AppField name="confirmation">
            {(field) => (
              <field.TextField
                label="Confirm new password"
                type="password"
                autoComplete="new-password"
              />
            )}
          </form.AppField>
          <form.SubmitButton className="justify-self-start" pendingLabel="Saving…">
            {user.has_password ? 'Change password' : 'Set password'}
          </form.SubmitButton>
        </form.FormElement>
      </form.AppForm>
    </Panel>
  )
}
