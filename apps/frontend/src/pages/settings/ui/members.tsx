import { useQueryClient, useSuspenseQuery } from '@tanstack/react-query'
import { z } from 'zod'

import {
  $api,
  projectQueries,
  useProjectRole,
  type MemberRole,
  type ProjectMember,
} from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Badge } from '@/shared/ui/badge'
import { Button } from '@/shared/ui/button'
import { useConfirm } from '@/shared/ui/confirm'
import { useAppForm } from '@/shared/ui/form'
import { OptionSelect } from '@/shared/ui/option-select'
import { Panel } from '@/shared/ui/panel'

const ROLES: { value: MemberRole; label: string }[] = [
  { value: 'owner', label: 'Owner' },
  { value: 'member', label: 'Member' },
  { value: 'viewer', label: 'Viewer' },
]

const roleSchema = z.enum(['owner', 'member', 'viewer'])
const memberSchema = z.object({ email: z.email('Enter a valid email'), role: roleSchema })
const defaultValues: z.infer<typeof memberSchema> = { email: '', role: 'member' }

interface Props {
  projectId: string
  report: FeedbackReport
}

export const Members = ({ projectId, report }: Props) => {
  const queryClient = useQueryClient()
  const confirm = useConfirm()
  const isOwner = useProjectRole(projectId) === 'owner'
  const { data: members } = useSuspenseQuery(projectQueries.members(projectId))
  const refresh = () =>
    Promise.all([
      queryClient.invalidateQueries(projectQueries.members(projectId)),
      queryClient.invalidateQueries(projectQueries.board(projectId)),
      queryClient.invalidateQueries(projectQueries.list()),
    ])
  const setMember = $api.useMutation('post', '/api/projects/{project_id}/members', {
    onSuccess: refresh,
  })
  const removeMember = $api.useMutation('delete', '/api/projects/{project_id}/members/{user_id}', {
    onSuccess: refresh,
  })
  const params = { path: { project_id: projectId } }
  const form = useAppForm({
    defaultValues,
    validators: { onSubmit: memberSchema },
    onSubmit: async ({ value, formApi }) => {
      report.clear()
      try {
        await setMember.mutateAsync({ params, body: value })
        formApi.reset()
      } catch (error) {
        report.failure(error)
      }
    },
  })

  const changeRole = async ({ email }: ProjectMember, role: MemberRole) => {
    report.clear()
    try {
      await setMember.mutateAsync({ params, body: { email, role } })
    } catch (error) {
      report.failure(error)
    }
  }

  const remove = async ({ user_id: userId, name }: ProjectMember) => {
    const isConfirmed = await confirm({
      title: `Remove ${name} from this project?`,
      description: 'They lose access, and their tasks become unassigned.',
      action: 'Remove',
    })
    if (!isConfirmed) return
    report.clear()
    try {
      await removeMember.mutateAsync({ params: { path: { ...params.path, user_id: userId } } })
    } catch (error) {
      report.failure(error)
    }
  }

  return (
    <Panel className="gap-3">
      <h2 className="text-base font-semibold">Members</h2>
      <p className="text-sm text-muted-foreground">
        Owners manage the project and its members. Members edit its content. Viewers can only read.
      </p>
      <ul className="grid gap-2">
        {members.map((member) => (
          <li
            key={member.user_id}
            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border bg-background px-[0.6rem] py-2"
          >
            <div className="min-w-0 wrap-anywhere">
              <strong>{member.name}</strong>
              <p className="text-sm text-muted-foreground">{member.email}</p>
            </div>
            {isOwner ? (
              <div className="flex items-center gap-2">
                <OptionSelect
                  size="sm"
                  aria-label={`Role of ${member.name}`}
                  options={ROLES}
                  value={member.role}
                  onValueChange={(role) => void changeRole(member, roleSchema.parse(role))}
                />
                <Button
                  variant="outline"
                  aria-label={`Remove ${member.name}`}
                  onClick={() => void remove(member)}
                >
                  Remove
                </Button>
              </div>
            ) : (
              <Badge>{member.role}</Badge>
            )}
          </li>
        ))}
      </ul>
      {isOwner && (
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
            <form.AppField name="role">
              {(field) => (
                <OptionSelect
                  aria-label="Role"
                  options={ROLES}
                  value={field.state.value}
                  onValueChange={(role) => field.handleChange(roleSchema.parse(role))}
                />
              )}
            </form.AppField>
            <form.SubmitButton>Add member</form.SubmitButton>
          </form.FormElement>
        </form.AppForm>
      )}
    </Panel>
  )
}
