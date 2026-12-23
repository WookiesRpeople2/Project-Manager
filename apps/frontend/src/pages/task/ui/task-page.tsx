import { useSuspenseQuery } from '@tanstack/react-query'
import { getRouteApi, Link } from '@tanstack/react-router'

import { useBoardEvents } from '@/entities/task'
import { TaskEditor } from '@/features/edit-task'
import { projectQueries } from '@/shared/api'
import { ButtonLink } from '@/shared/ui/button-link'
import { PageMessage } from '@/shared/ui/page-message'

const route = getRouteApi('/_authed/projects/$projectId/tasks/$taskId')

export const TaskPage = () => {
  const { projectId, taskId } = route.useParams()
  const navigate = route.useNavigate()
  const { data: board } = useSuspenseQuery(projectQueries.board(projectId))
  const task = board.tasks.find(({ id }) => id === taskId)

  useBoardEvents(projectId)

  if (task === undefined) {
    return (
      <PageMessage>
        This task does not exist or was deleted.{' '}
        <Link
          to="/projects/$projectId"
          params={{ projectId }}
          className="text-brand hover:underline"
        >
          Back to the board
        </Link>
      </PageMessage>
    )
  }

  return (
    <main className="mx-auto flex w-[min(90rem,100%)] flex-1 flex-col">
      <TaskEditor
        key={task.id}
        projectId={projectId}
        task={task}
        board={board}
        heading={
          <h1 className="font-mono text-sm font-medium whitespace-nowrap text-muted-foreground">
            TASK-{task.task_number}
          </h1>
        }
        actions={
          <ButtonLink
            to="/projects/$projectId"
            params={{ projectId }}
            className="border border-border bg-transparent text-foreground hover:bg-secondary"
          >
            Back to board
          </ButtonLink>
        }
        onDeleted={() => void navigate({ to: '/projects/$projectId', params: { projectId } })}
      />
    </main>
  )
}
