import { useQuery } from '@tanstack/react-query'

import { taskQueries, type Task } from '@/shared/api'
import { Badge } from '@/shared/ui/badge'

interface Props {
  projectId: string
  task: Task
}

export const TaskCommits = ({ projectId, task }: Props) => {
  const { data: commits = [], isSuccess } = useQuery(taskQueries.commits(projectId, task.id))

  return (
    <div className="grid gap-[0.9rem]">
      <p className="text-muted-foreground">
        Commits that mention <code>TASK-{task.task_number}</code> link automatically when repos are
        synced.
      </p>
      {isSuccess && commits.length === 0 && (
        <p className="text-muted-foreground">
          No linked commits yet. Sync from Settings after pushing.
        </p>
      )}
      <ul className="grid gap-2">
        {commits.map((commit) => (
          <li
            key={commit.id}
            className="grid grid-cols-[auto_auto_1fr_auto] items-center gap-2 rounded-md border border-border bg-background px-[0.6rem] py-2"
          >
            <code>{commit.sha.slice(0, 7)}</code>
            <Badge>{commit.repo_name}</Badge>
            <span>{commit.message.split('\n')[0]}</span>
            {commit.html_url !== null && (
              <a
                href={commit.html_url}
                target="_blank"
                rel="noreferrer"
                className="text-brand hover:underline"
              >
                GitHub
              </a>
            )}
          </li>
        ))}
      </ul>
    </div>
  )
}
