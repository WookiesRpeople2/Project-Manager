import { Link, getRouteApi } from '@tanstack/react-router'
import { useState } from 'react'
import { z } from 'zod'

import { $api, errorMessage } from '@/shared/api'
import { useAppForm } from '@/shared/ui/form'

import { useStartSession } from '../api/use-start-session'
import { AuthCard } from './auth-card'

const loginSchema = z.object({
  email: z.email('Enter a valid email'),
  password: z.string().min(1, 'Password is required'),
})

const route = getRouteApi('/_guest/login')

export const LoginPage = () => {
  const { redirect } = route.useSearch()
  const startSession = useStartSession(redirect)
  const login = $api.useMutation('post', '/api/auth/login', { onSuccess: startSession })
  const resend = $api.useMutation('post', '/api/auth/resend-verification')
  const [email, setEmail] = useState('')
  const [needsVerification, setNeedsVerification] = useState(false)
  const [resendNote, setResendNote] = useState<string | null>(null)
  const form = useAppForm({
    defaultValues: { email: '', password: '' },
    validators: { onSubmit: loginSchema },
    onSubmit: async ({ value }) => {
      setEmail(value.email.trim())
      setNeedsVerification(false)
      setResendNote(null)
      try {
        await login.mutateAsync({ body: value })
      } catch (error) {
        const message = errorMessage(error, 'Login failed')
        setNeedsVerification(message.toLowerCase().includes('verify your email'))
      }
    },
  })

  return (
    <AuthCard title="Sign in">
      <form.AppForm>
        <form.FormElement className="grid gap-[0.85rem]">
          <p className="my-4 text-muted-foreground">Access your projects and boards.</p>
          {login.isError && (
            <p role="alert" className="text-destructive">
              {errorMessage(login.error, 'Login failed')}
            </p>
          )}
          {resendNote && <output className="text-sm text-muted-foreground">{resendNote}</output>}
          <form.AppField name="email">
            {(field) => <field.TextField label="Email" type="email" autoComplete="email" />}
          </form.AppField>
          <form.AppField name="password">
            {(field) => (
              <field.TextField label="Password" type="password" autoComplete="current-password" />
            )}
          </form.AppField>
          <form.SubmitButton pendingLabel="Signing in…">Sign in</form.SubmitButton>
          {needsVerification && (
            <button
              type="button"
              className="justify-self-start text-sm text-brand hover:underline"
              disabled={resend.isPending || email.length === 0}
              onClick={() => {
                void (async () => {
                  try {
                    await resend.mutateAsync({ body: { email } })
                    setResendNote('Verification email sent if that account needs it.')
                  } catch (error: unknown) {
                    setResendNote(errorMessage(error, 'Could not resend verification email'))
                  }
                })()
              }}
            >
              Resend verification email
            </button>
          )}
          <p className="my-4 text-muted-foreground">
            No account?{' '}
            <Link to="/register" search={{ redirect }} className="text-brand hover:underline">
              Create one
            </Link>
          </p>
        </form.FormElement>
      </form.AppForm>
    </AuthCard>
  )
}
