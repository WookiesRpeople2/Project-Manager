import { Link, getRouteApi } from '@tanstack/react-router'
import { useState } from 'react'

import type { SignInMethod } from '../model/sign-in-method'
import { AuthCard } from './auth-card'
import { MagicLinkForm } from './magic-link-form'
import { MethodPicker } from './method-picker'
import { PasswordLoginForm } from './password-login-form'

const route = getRouteApi('/_guest/login')

export const LoginPage = () => {
  const { redirect } = route.useSearch()
  const [method, setMethod] = useState<SignInMethod>('password')

  return (
    <AuthCard title="Sign in">
      <p className="my-4 text-muted-foreground">Access your projects and boards.</p>
      <MethodPicker value={method} onChange={setMethod} />
      {method === 'password' ? (
        <PasswordLoginForm redirect={redirect} />
      ) : (
        <MagicLinkForm redirect={redirect} />
      )}
      <p className="my-4 text-muted-foreground">
        No account?{' '}
        <Link to="/register" search={{ redirect }} className="text-brand hover:underline">
          Create one
        </Link>
      </p>
    </AuthCard>
  )
}
