import { createFileRoute } from '@tanstack/react-router'

import { AccountPage } from '@/pages/account'
import { accountQueries } from '@/shared/api'

export const Route = createFileRoute('/_authed/account')({
  loader: ({ context: { queryClient } }) =>
    queryClient.ensureQueryData(accountQueries.connectedApps()),
  component: AccountPage,
})
