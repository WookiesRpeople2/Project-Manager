import { useQuery, useQueryClient, useSuspenseQuery } from '@tanstack/react-query'
import { Eye, EyeOff } from 'lucide-react'

import { $api, accountQueries, taskQueries, type ProjectMember } from '@/shared/api'
import { Button } from '@/shared/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/shared/ui/tooltip'

interface Props {
  projectId: string
  taskId: string
  members: readonly ProjectMember[]
  onError: (error: unknown) => void
}

export const WatchButton = ({ projectId, taskId, members, onError }: Props) => {
  const queryClient = useQueryClient()
  const watchersQuery = taskQueries.watchers(projectId, taskId)
  const { data: user } = useSuspenseQuery(accountQueries.currentUser())
  const { data: watchers } = useQuery(watchersQuery)
  const refresh = { onSuccess: () => queryClient.invalidateQueries(watchersQuery), onError }
  const watch = $api.useMutation('put', '/api/projects/{project_id}/tasks/{task_id}/watch', refresh)
  const unwatch = $api.useMutation(
    'delete',
    '/api/projects/{project_id}/tasks/{task_id}/watch',
    refresh,
  )
  const ids = watchers?.user_ids ?? []
  const isWatching = ids.includes(user.id)
  const names = members.filter(({ user_id }) => ids.includes(user_id)).map(({ name }) => name)
  const toggle = isWatching ? unwatch : watch

  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="outline"
            disabled={watchers === undefined || watch.isPending || unwatch.isPending}
            onClick={() =>
              toggle.mutate({ params: { path: { project_id: projectId, task_id: taskId } } })
            }
          />
        }
      >
        {isWatching ? <EyeOff /> : <Eye />}
        {isWatching ? 'Unwatch' : 'Watch'}
      </TooltipTrigger>
      <TooltipContent>
        {names.length === 0 ? 'Nobody is watching this task' : `Watching: ${names.join(', ')}`}
      </TooltipContent>
    </Tooltip>
  )
}
