import { Link, getRouteApi } from '@tanstack/react-router'
import { useState } from 'react'
import { z } from 'zod'

import { $api, errorMessage } from '@/shared/api'
import { useAppForm } from '@/shared/ui/form'

import { useStartSession } from '../api/use-start-session'
import { rememberRedirect } from '../model/pending-redirect'
import type { SignInMethod } from '../model/sign-in-method'
import { AuthCard } from './auth-card'
import { MethodPicker } from './method-picker'

const accountSchema = z.object({
  name: z.string().trim().min(1, 'Name is required'),
  email: z.email('Enter a valid email'),
  password: z.string(),
})

const schemas = {
  password: accountSchema.extend({ password: z.string().min(6, 'Use at least 6 characters') }),
  'magic-link': accountSchema,
}

const route = getRouteApi('/_guest/register')

export const RegisterPage = () => {
  const { redirect } = route.useSearch()
  const startSession = useStartSession(redirect)
  const register = $api.useMutation('post', '/api/auth/register')
  const [pendingEmail, setPendingEmail] = useState<string | null>(null)
  const [method, setMethod] = useState<SignInMethod>('password')
  const form = useAppForm({
    defaultValues: { name: '', email: '', password: '' },
    validators: { onSubmit: schemas[method] },
    onSubmit: async ({ value }) => {
      const { password, ...account } = value
      const usesPassword = method === 'password'
      if (!usesPassword) rememberRedirect(redirect)
      try {
        const result = await register.mutateAsync({
          body: usesPassword ? { ...account, password } : account,
        })
        if (result.session) {
          await startSession(result.session)
          return
        }
        setPendingEmail(result.email)
      } catch {
        return
      }
    },
  })

  if (pendingEmail) {
    return (
      <AuthCard title="Check your email">
        <p className="text-sm text-muted-foreground">
          We sent a {method === 'password' ? 'confirmation' : 'sign-in'} link to{' '}
          <strong>{pendingEmail}</strong>. Open it to finish creating your account.
        </p>
        <p className="my-4 text-muted-foreground">
          Already confirmed?{' '}
          <Link to="/login" search={{ redirect }} className="text-brand hover:underline">
            Sign in
          </Link>
        </p>
      </AuthCard>
    )
  }

  return (
    <AuthCard title="Create account">
      <MethodPicker value={method} onChange={setMethod} />
      <form.AppForm>
        <form.FormElement className="grid gap-[0.85rem]">
          {register.isError && (
            <p role="alert" className="text-destructive">
              {errorMessage(register.error, 'Register failed')}
            </p>
          )}
          <form.AppField name="name">
            {(field) => <field.TextField label="Name" autoComplete="name" />}
          </form.AppField>
          <form.AppField name="email">
            {(field) => <field.TextField label="Email" type="email" autoComplete="email" />}
          </form.AppField>
          {method === 'password' ? (
            <form.AppField name="password">
              {(field) => (
                <field.TextField label="Password" type="password" autoComplete="new-password" />
              )}
            </form.AppField>
          ) : (
            <p className="text-sm text-muted-foreground">
              No password needed: we email you a link each time you sign in.
            </p>
          )}
          <form.SubmitButton pendingLabel="Creating…">Create account</form.SubmitButton>
          <p className="my-4 text-muted-foreground">
            Have an account?{' '}
            <Link to="/login" search={{ redirect }} className="text-brand hover:underline">
              Sign in
            </Link>
          </p>
        </form.FormElement>
      </form.AppForm>
    </AuthCard>
  )
}
