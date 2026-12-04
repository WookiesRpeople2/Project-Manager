import { useState } from 'react'
import { z } from 'zod'

import { $api, errorMessage } from '@/shared/api'
import { useAppForm } from '@/shared/ui/form'

import { rememberRedirect } from '../model/pending-redirect'

const magicLinkSchema = z.object({
  email: z.email('Enter a valid email'),
})

interface Props {
  redirect: string | undefined
}

export const MagicLinkForm = ({ redirect }: Props) => {
  const request = $api.useMutation('post', '/api/auth/magic-link')
  const [sentTo, setSentTo] = useState<string | null>(null)
  const form = useAppForm({
    defaultValues: { email: '' },
    validators: { onSubmit: magicLinkSchema },
    onSubmit: async ({ value }) => {
      setSentTo(null)
      rememberRedirect(redirect)
      try {
        await request.mutateAsync({ body: value })
        setSentTo(value.email.trim())
      } catch {
        return
      }
    },
  })

  return (
    <form.AppForm>
      <form.FormElement className="grid gap-[0.85rem]">
        {request.isError && (
          <p role="alert" className="text-destructive">
            {errorMessage(request.error, 'Could not send the sign-in link')}
          </p>
        )}
        {sentTo !== null && (
          <output className="text-sm text-muted-foreground">
            If an account exists for {sentTo}, a sign-in link is on its way. You can ask for a new
            one after a minute.
          </output>
        )}
        <form.AppField name="email">
          {(field) => <field.TextField label="Email" type="email" autoComplete="email" />}
        </form.AppField>
        <form.SubmitButton pendingLabel="Sending…">Email me a sign-in link</form.SubmitButton>
      </form.FormElement>
    </form.AppForm>
  )
}
