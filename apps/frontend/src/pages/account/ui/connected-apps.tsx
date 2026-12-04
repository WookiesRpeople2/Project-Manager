import { useQueryClient, useSuspenseQuery } from '@tanstack/react-query'

import { $api, accountQueries, type ConnectedApp } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { useConfirm } from '@/shared/ui/confirm'
import { Panel } from '@/shared/ui/panel'

const dateTime = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })

const formatted = (timestamp: string) => dateTime.format(new Date(timestamp))

interface Props {
  report: FeedbackReport
}

export const ConnectedApps = ({ report }: Props) => {
  const queryClient = useQueryClient()
  const confirm = useConfirm()
  const { data: apps } = useSuspenseQuery(accountQueries.connectedApps())
  const revoke = $api.useMutation('delete', '/api/oauth/connections/{connection_id}', {
    onMutate: report.clear,
    onSuccess: async () => {
      await queryClient.invalidateQueries(accountQueries.connectedApps())
      report.success('Access revoked')
    },
    onError: report.failure,
  })

  const revokeApp = async (app: ConnectedApp) => {
    const isConfirmed = await confirm({
      title: `Revoke ${app.client_name}?`,
      description:
        'The app loses access to your projects right away. Connect it again from the app to restore access.',
      action: 'Revoke access',
    })
    if (!isConfirmed) return
    revoke.mutate({ params: { path: { connection_id: app.id } } })
  }

  return (
    <Panel className="gap-3">
      <div className="grid gap-1">
        <h2 className="text-base font-semibold">Connected apps</h2>
        <p className="text-sm text-muted-foreground">
          AI assistants and editors you allowed to use your projects through MCP.
        </p>
      </div>
      <ul className="grid gap-2">
        {apps.length === 0 && <li className="text-muted-foreground">No connected apps.</li>}
        {apps.map((app) => (
          <li
            key={app.id}
            className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-border bg-background px-3 py-[0.65rem]"
          >
            <div className="min-w-0 wrap-anywhere">
              <strong>{app.client_name}</strong>
              <dl className="mt-1 grid grid-cols-[auto_1fr] gap-x-2 text-[0.8rem] text-muted-foreground">
                <dt>Connected</dt>
                <dd>
                  <time dateTime={app.connected_at}>{formatted(app.connected_at)}</time>
                </dd>
                <dt>Last refresh</dt>
                <dd>
                  {app.last_refreshed_at === null ? (
                    'Never'
                  ) : (
                    <time dateTime={app.last_refreshed_at}>{formatted(app.last_refreshed_at)}</time>
                  )}
                </dd>
              </dl>
            </div>
            <Button
              variant="outline"
              disabled={revoke.isPending}
              onClick={() => void revokeApp(app)}
            >
              Revoke
            </Button>
          </li>
        ))}
      </ul>
    </Panel>
  )
}
