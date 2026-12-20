import { useQueryClient, useSuspenseQuery } from '@tanstack/react-query'
import { z } from 'zod'

import { $api, accountQueries, projectQueries, type ProjectMember } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Badge } from '@/shared/ui/badge'
import { Button } from '@/shared/ui/button'
import { useConfirm } from '@/shared/ui/confirm'
import { useAppForm } from '@/shared/ui/form'
import { Panel } from '@/shared/ui/panel'

const memberSchema = z.object({ email: z.email('Enter a valid email') })

interface Props {
  projectId: string
  report: FeedbackReport
}

export const Members = ({ projectId, report }: Props) => {
  const queryClient = useQueryClient()
  const confirm = useConfirm()
  const { data: user } = useSuspenseQuery(accountQueries.currentUser())
  const { data: members } = useSuspenseQuery(projectQueries.members(projectId))
  const add = $api.useMutation('post', '/api/projects/{project_id}/members', {
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries(projectQueries.members(projectId)),
        queryClient.invalidateQueries(projectQueries.board(projectId)),
      ]),
  })
  const form = useAppForm({
    defaultValues: { email: '' },
    validators: { onSubmit: memberSchema },
    onSubmit: async ({ value, formApi }) => {
      report.clear()
      try {
        await add.mutateAsync({ params: { path: { project_id: projectId } }, body: value })
        formApi.reset()
      } catch (error) {
        report.failure(error)
      }
    },
  })

  const isOwner = members.some(({ user_id, role }) => user_id === user.id && role === 'owner')

  const makeOwner = async ({ name, email }: ProjectMember) => {
    const isConfirmed = await confirm({
      title: `Make ${name} an owner?`,
      description: 'Owners can change every project setting and manage members.',
      action: 'Make owner',
    })
    if (!isConfirmed) return
    report.clear()
    add.mutate(
      { params: { path: { project_id: projectId } }, body: { email, role: 'owner' } },
      { onError: report.failure },
    )
  }

  return (
    <Panel className="gap-3">
      <h2 className="text-base font-semibold">Members</h2>
      <ul className="grid gap-2">
        {members.map((member) => (
          <li
            key={member.user_id}
            className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-2 rounded-md border border-border bg-background px-[0.6rem] py-2"
          >
            <div className="min-w-0 wrap-anywhere">
              <strong>{member.name}</strong>
              <p className="text-sm text-muted-foreground">{member.email}</p>
            </div>
            <div className="flex items-center gap-2">
              {isOwner && member.role !== 'owner' && (
                <Button
                  variant="outline"
                  size="sm"
                  disabled={add.isPending}
                  aria-label={`Make ${member.name} an owner`}
                  onClick={() => void makeOwner(member)}
                >
                  Make owner
                </Button>
              )}
              <Badge>{member.role}</Badge>
            </div>
          </li>
        ))}
      </ul>
      <form.AppForm>
        <form.FormElement className="flex flex-wrap items-center gap-[0.45rem]">
          <form.AppField name="email">
            {(field) => (
              <field.TextField
                type="email"
                aria-label="Member email"
                placeholder="colleague@email.com"
              />
            )}
          </form.AppField>
          <form.SubmitButton>Add member</form.SubmitButton>
        </form.FormElement>
      </form.AppForm>
    </Panel>
  )
}
