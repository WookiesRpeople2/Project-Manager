import { Link, getRouteApi } from '@tanstack/react-router'

import { $api, errorMessage } from '@/shared/api'
import { Button } from '@/shared/ui/button'

import { useStartSession } from '../api/use-start-session'
import { pendingRedirect, rememberRedirect } from '../model/pending-redirect'
import { AuthCard } from './auth-card'

const route = getRouteApi('/magic-link')

export const MagicLinkPage = () => {
  const { token } = route.useSearch()
  const startSession = useStartSession(pendingRedirect())
  const consume = $api.useMutation('post', '/api/auth/magic-link/consume', {
    onSuccess: async (session) => {
      await startSession(session)
      rememberRedirect(undefined)
    },
  })

  if (token === undefined || consume.isError) {
    return (
      <AuthCard title="Sign in">
        <p role="alert" className="text-sm text-muted-foreground">
          {consume.isError
            ? errorMessage(consume.error, 'Sign-in failed')
            : 'Sign-in link is missing a token.'}
        </p>
        <p className="mt-4 text-muted-foreground">
          Request a new link from{' '}
          <Link to="/login" className="text-brand hover:underline">
            sign in
          </Link>
          .
        </p>
      </AuthCard>
    )
  }

  const isBusy = consume.isPending || consume.isSuccess

  return (
    <AuthCard title="Sign in">
      <p className="text-sm text-muted-foreground">Click below to finish signing in.</p>
      <Button
        className="mt-4"
        disabled={isBusy}
        onClick={() => consume.mutate({ body: { token } })}
      >
        {isBusy ? 'Signing in…' : 'Sign in'}
      </Button>
    </AuthCard>
  )
}
