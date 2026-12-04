import { getRouteApi } from '@tanstack/react-router'
import { useEffect } from 'react'

import { $api, errorMessage } from '@/shared/api'
import { Button } from '@/shared/ui/button'

import { redirectDestination } from '../model/oauth-request'
import { AuthCard } from './auth-card'

const route = getRouteApi('/oauth/authorize')

export const AuthorizeAgentPage = () => {
  const request = route.useSearch()
  const consent = $api.useQuery('get', '/api/oauth/consent', { params: { query: request } })
  const decide = $api.useMutation('post', '/api/oauth/consent', {
    onSuccess: ({ redirect_url }) => window.location.assign(redirect_url),
  })
  const errorRedirect = consent.data?.error_redirect

  useEffect(() => {
    if (errorRedirect != null) window.location.replace(errorRedirect)
  }, [errorRedirect])

  if (consent.isPending || errorRedirect != null) {
    return (
      <AuthCard title="Connect an app">
        <p className="text-sm text-muted-foreground">Checking the request…</p>
      </AuthCard>
    )
  }

  if (consent.isError) {
    return (
      <AuthCard title="Can't connect this app">
        <p role="alert" className="text-sm text-destructive">
          {errorMessage(consent.error, 'This authorization request is invalid.')}
        </p>
        <p className="text-sm text-muted-foreground">
          Start the connection again from the app you were setting up.
        </p>
      </AuthCard>
    )
  }

  const { client_name: clientName, redirect_uri: redirectUri, local_redirect: local } = consent.data
  const submit = (approve: boolean) => decide.mutate({ body: { approve, request } })

  return (
    <AuthCard title={`Connect ${clientName}`}>
      <p className="text-sm text-muted-foreground">
        <strong className="text-foreground">{clientName}</strong> wants to use Project Manager on
        your behalf through MCP. It will be able to see and create projects, columns, sprints,
        features and tasks in every project you belong to.
      </p>
      <dl className="grid gap-1 rounded-lg border border-border p-3 text-sm">
        <dt className="text-muted-foreground">Access will be sent to</dt>
        <dd className="font-mono break-all">{redirectDestination(redirectUri)}</dd>
      </dl>
      {local && (
        <p role="note" className="text-sm text-destructive">
          This app runs on your device, so Project Manager can't verify who it is. Only continue if
          you started this connection yourself.
        </p>
      )}
      {decide.isError && (
        <p role="alert" className="text-sm text-destructive">
          {errorMessage(decide.error, 'Could not complete the authorization.')}
        </p>
      )}
      <div className="mt-2 flex flex-wrap justify-end gap-2">
        <Button variant="outline" disabled={decide.isPending} onClick={() => submit(false)}>
          Deny
        </Button>
        <Button disabled={decide.isPending} onClick={() => submit(true)}>
          {decide.isPending ? 'Connecting…' : 'Allow access'}
        </Button>
      </div>
    </AuthCard>
  )
}
