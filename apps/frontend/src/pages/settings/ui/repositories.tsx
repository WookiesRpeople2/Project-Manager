import { useQueryClient, useSuspenseQuery } from '@tanstack/react-query'

import { $api, projectQueries } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Badge } from '@/shared/ui/badge'
import { Button } from '@/shared/ui/button'
import { Panel } from '@/shared/ui/panel'

import { AddRepositoryForm } from './add-repository-form'

interface Props {
  projectId: string
  report: FeedbackReport
}

export const Repositories = ({ projectId, report }: Props) => {
  const queryClient = useQueryClient()
  const { data: repos } = useSuspenseQuery(projectQueries.repos(projectId))
  const path = { project_id: projectId }
  const sync = $api.useMutation('post', '/api/projects/{project_id}/commits/sync', {
    onMutate: report.clear,
    onSuccess: () => queryClient.invalidateQueries(projectQueries.commitCounts(projectId)),
    onError: report.failure,
  })
  const remove = $api.useMutation('delete', '/api/projects/{project_id}/repos/{repo_id}', {
    onMutate: report.clear,
    onSuccess: async () => {
      await queryClient.invalidateQueries(projectQueries.repos(projectId))
      report.success('Repository removed')
    },
    onError: report.failure,
  })

  return (
    <Panel className="gap-3">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold">Repositories</h2>
        <Button
          variant="outline"
          disabled={repos.length === 0 || sync.isPending}
          onClick={(event) => {
            const pointer = event.detail > 0
            sync.mutate(
              { params: { path } },
              {
                onSuccess: ({ synced, errors }) => {
                  const details = errors.length > 0 ? ` (${errors.length} repo error(s))` : ''
                  report.success(
                    `Synced ${synced} commits${details}`,
                    pointer && errors.length === 0 ? 'fade' : undefined,
                  )
                },
              },
            )
          }}
        >
          Sync all
        </Button>
      </div>
      <p className="text-sm text-muted-foreground">
        Commits mentioning <code>TASK-123</code> auto-link to tasks on sync.
      </p>
      <ul className="grid gap-2">
        {repos.length === 0 && <li className="text-muted-foreground">No repositories yet.</li>}
        {repos.map((repo) => (
          <li
            key={repo.id}
            className="flex items-start justify-between gap-3 rounded-md border border-border bg-background px-3 py-[0.65rem]"
          >
            <div className="min-w-0 wrap-anywhere">
              <strong>{repo.name}</strong>
              <Badge className="ml-[0.35rem]">{repo.kind}</Badge>
              <p className="mt-1 font-mono text-[0.8rem] break-all text-muted-foreground">
                {repo.kind === 'github' ? repo.github_repo : repo.local_path}
              </p>
            </div>
            <Button
              variant="outline"
              onClick={() => remove.mutate({ params: { path: { ...path, repo_id: repo.id } } })}
            >
              Remove
            </Button>
          </li>
        ))}
      </ul>
      <AddRepositoryForm projectId={projectId} report={report} />
    </Panel>
  )
}
