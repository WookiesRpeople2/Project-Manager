import { createFileRoute, redirect } from '@tanstack/react-router'

import { accountQueries, ApiError, projectQueries } from '@/shared/api'
import { clearToken, getToken } from '@/shared/auth'

import { AuthedLayout } from '../layouts/authed-layout'

const UNAUTHORIZED = 401

export const Route = createFileRoute('/_authed')({
  component: AuthedLayout,
  loader: ({ context: { queryClient } }) => queryClient.ensureQueryData(projectQueries.list()),
  beforeLoad: async ({ context: { queryClient }, location }) => {
    const signIn = { to: '/login', search: { redirect: location.href } } as const
    if (getToken() === null) throw redirect(signIn)
    try {
      await queryClient.ensureQueryData(accountQueries.currentUser())
    } catch (error) {
      if (!(error instanceof ApiError) || error.status !== UNAUTHORIZED) throw error
      clearToken()
      throw redirect(signIn)
    }
  },
})
