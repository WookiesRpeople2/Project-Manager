import { createFileRoute, redirect } from '@tanstack/react-router'

import { AuthorizeAgentPage, oauthRequestSchema } from '@/pages/auth'
import { getToken } from '@/shared/auth'

export const Route = createFileRoute('/oauth/authorize')({
  validateSearch: oauthRequestSchema,
  beforeLoad: ({ location }) => {
    if (getToken() === null) throw redirect({ to: '/login', search: { redirect: location.href } })
  },
  component: AuthorizeAgentPage,
})
