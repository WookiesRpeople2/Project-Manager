import { useQuery, useQueryClient, useSuspenseQuery } from '@tanstack/react-query'
import { getRouteApi } from '@tanstack/react-router'
import { ExternalLink, Plus } from 'lucide-react'
import { useEffect, useState } from 'react'
import { z } from 'zod'

import {
  $api,
  accountQueries,
  errorMessage,
  projectQueries,
  type DiscordTargetUpdate,
  type DiscordTargetView,
} from '@/shared/api'
import { useFeedback } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { Checkbox } from '@/shared/ui/checkbox'
import { FeedbackMessage } from '@/shared/ui/feedback-message'
import { Field, FieldLabel } from '@/shared/ui/field'
import { useAppForm } from '@/shared/ui/form'
import { OptionSelect } from '@/shared/ui/option-select'
import { Panel } from '@/shared/ui/panel'

const route = getRouteApi('/_authed/projects/$projectId/integrations')

const schema = z.object({
  email_enabled: z.boolean(),
  discord_enabled: z.boolean(),
  days: z.string().regex(/^(?:[0-9]|[12][0-9]|30)$/, 'Enter a whole number from 0 to 30'),
})

type DestinationKind = 'channel' | 'dm'

const destinationKey = (kind: DestinationKind, id: string) => `${kind}:${id}`

const parseDestinationKey = (
  value: string | null,
): { kind: DestinationKind; id: string } | null => {
  if (value === null) return null
  const separator = value.indexOf(':')
  if (separator <= 0) return null
  const kind = value.slice(0, separator)
  const id = value.slice(separator + 1)
  if ((kind !== 'channel' && kind !== 'dm') || id.length === 0) return null
  return { kind, id }
}

const targetIdentity = (target: {
  kind: DestinationKind
  channel_id?: string | null
  user_id?: string | null
}) => {
  if (target.kind === 'channel' && target.channel_id) {
    return destinationKey('channel', target.channel_id)
  }
  if (target.kind === 'dm' && target.user_id) {
    return destinationKey('dm', target.user_id)
  }
  return null
}

const toDraft = (target: DiscordTargetView): DiscordTargetUpdate => ({
  kind: target.kind,
  guild_id: target.guild_id ?? null,
  channel_id: target.channel_id ?? null,
  user_id: target.user_id ?? null,
  label: target.label ?? null,
})

export const IntegrationsPage = () => {
  const { projectId } = route.useParams()
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const queryClient = useQueryClient()
  const { feedback, report } = useFeedback()
  const { data: user } = useSuspenseQuery(accountQueries.currentUser())
  const { data: discord } = useSuspenseQuery(accountQueries.discord())
  const { data: members } = useSuspenseQuery(projectQueries.members(projectId))
  const { data: settings } = useSuspenseQuery(projectQueries.integrations(projectId))
  const canEdit = members.some(({ user_id, role }) => user_id === user.id && role === 'owner')
  const save = $api.useMutation('put', '/api/projects/{project_id}/integrations')
  const connectDiscord = $api.useMutation('post', '/api/auth/discord', {
    onSuccess: ({ url }) => window.location.assign(url),
    onError: report.failure,
  })
  const disconnectDiscord = $api.useMutation('delete', '/api/auth/discord', {
    onSuccess: async () => {
      await queryClient.invalidateQueries(accountQueries.discord())
      report.success('Discord disconnected')
    },
    onError: report.failure,
  })

  const [targets, setTargets] = useState<DiscordTargetUpdate[]>(() =>
    settings.discord_targets.map(toDraft),
  )
  const [guildId, setGuildId] = useState<string | null>(null)
  const [destination, setDestination] = useState<string | null>(null)

  const guildsQuery = useQuery({
    ...projectQueries.discordGuilds(projectId),
    enabled: canEdit && discord.connected,
  })
  const destinationsQuery = useQuery({
    ...projectQueries.discordDestinations(projectId, guildId ?? ''),
    enabled: canEdit && discord.connected && Boolean(guildId),
  })

  useEffect(() => {
    if (search.discord === undefined) return
    if (search.discord === 'connected') {
      report.success('Discord connected')
      void queryClient.invalidateQueries(accountQueries.discord())
    } else {
      report.failure(search.message ?? 'Discord connection failed')
    }
    void navigate({ search: {}, replace: true })
  }, [navigate, queryClient, report, search.discord, search.message])

  const form = useAppForm({
    defaultValues: {
      email_enabled: settings.email_enabled,
      discord_enabled: settings.discord_enabled,
      days: String(settings.days_in_column),
    },
    validators: { onSubmit: schema },
    onSubmit: async ({ value, formApi }) => {
      report.clear()
      try {
        const saved = await save.mutateAsync({
          params: { path: { project_id: projectId } },
          body: {
            email_enabled: value.email_enabled,
            discord_enabled: value.discord_enabled,
            discord_targets: targets,
            days_in_column: Number(value.days),
          },
        })
        queryClient.setQueryData(projectQueries.integrations(projectId).queryKey, saved)
        formApi.reset({
          email_enabled: saved.email_enabled,
          discord_enabled: saved.discord_enabled,
          days: String(saved.days_in_column),
        })
        setTargets(saved.discord_targets.map(toDraft))
        setGuildId(null)
        setDestination(null)
        report.success('Integrations saved')
        await navigate({
          to: '/projects/$projectId/settings',
          params: { projectId },
        })
      } catch (error) {
        report.failure(error)
      }
    },
  })

  const addDestination = () => {
    const parsed = parseDestinationKey(destination)
    if (!guildId || parsed === null) {
      report.failure('Pick a Discord server and a channel or person')
      return
    }
    const identity = destinationKey(parsed.kind, parsed.id)
    if (targets.some((target) => targetIdentity(target) === identity)) {
      report.failure('That destination is already added')
      return
    }
    const selected = destinationsQuery.data?.find(
      (option) => option.kind === parsed.kind && option.id === parsed.id,
    )
    const guildName = guildsQuery.data?.find((guild) => guild.id === guildId)?.name ?? guildId
    const next: DiscordTargetUpdate =
      parsed.kind === 'channel'
        ? {
            kind: 'channel',
            guild_id: guildId,
            channel_id: parsed.id,
            user_id: null,
            label: `${selected?.label ?? `#${parsed.id}`} · ${guildName}`,
          }
        : {
            kind: 'dm',
            guild_id: guildId,
            channel_id: null,
            user_id: parsed.id,
            label: `${selected?.label ?? `@${parsed.id}`} · ${guildName}`,
          }
    setTargets((current) => [...current, next])
    setDestination(null)
    report.clear()
  }

  return (
    <main className="mx-auto w-full max-w-3xl px-4 py-4 sm:px-6">
      <h1 className="mb-3 text-xl font-semibold">Integrations</h1>
      <p className="mb-3 text-sm text-muted-foreground">
        Choose how this project delivers sprint and stalled-task alerts.
      </p>
      {feedback && <FeedbackMessage className="mb-3" feedback={feedback} />}

      {canEdit ? (
        <form.AppForm>
          <form.FormElement className="grid gap-3">
            <Panel className="gap-3">
              <h2 className="text-base font-semibold">Email</h2>
              <p className="text-sm text-muted-foreground">
                Send project alert emails to verified members. Account verification email is
                unchanged.
              </p>
              <form.AppField name="email_enabled">
                {(field) => (
                  <label
                    htmlFor="email-enabled"
                    className="inline-flex cursor-pointer items-center gap-2 text-sm"
                  >
                    <Checkbox
                      id="email-enabled"
                      checked={field.state.value}
                      onCheckedChange={(checked) => field.handleChange(checked)}
                    />
                    Enable email alerts for this project
                  </label>
                )}
              </form.AppField>
            </Panel>

            <Panel className="gap-3">
              <h2 className="text-base font-semibold">Discord</h2>
              <p className="text-sm text-muted-foreground">
                Invite the bot, then add any mix of servers, channels, and people for private DMs.
              </p>

              {discord.connected && (
                <p className="text-xs text-muted-foreground">
                  To list people for DMs, enable Server Members Intent on the Discord bot.
                </p>
              )}

              {discord.connected ? (
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <p className="min-w-0 text-sm wrap-anywhere">
                    Connected as <strong>@{discord.username}</strong>
                  </p>
                  <Button
                    type="button"
                    variant="outline"
                    disabled={disconnectDiscord.isPending}
                    onClick={() => disconnectDiscord.mutate({})}
                  >
                    Disconnect
                  </Button>
                </div>
              ) : (
                <Button
                  type="button"
                  disabled={!discord.configured || connectDiscord.isPending}
                  onClick={() =>
                    connectDiscord.mutate({ body: { return_to: window.location.pathname } })
                  }
                >
                  Connect Discord
                </Button>
              )}

              {discord.bot_invite_url && (
                <a
                  href={discord.bot_invite_url}
                  target="_blank"
                  rel="noreferrer"
                  className="group flex items-start gap-3 rounded-md border border-border bg-secondary/50 px-3 py-2.5 transition-colors hover:border-border-strong hover:bg-secondary"
                >
                  <ExternalLink className="mt-0.5 size-4 shrink-0 text-muted-foreground transition-colors group-hover:text-foreground" />
                  <span className="grid min-w-0 gap-0.5">
                    <span className="text-sm font-medium text-foreground">
                      Invite bot to a server
                    </span>
                    <span className="text-xs text-muted-foreground">
                      Opens Discord so the bot can post in channels or DMs you pick here.
                    </span>
                  </span>
                </a>
              )}

              <form.AppField name="discord_enabled">
                {(field) => (
                  <label
                    htmlFor="discord-enabled"
                    className="inline-flex cursor-pointer items-center gap-2 text-sm"
                  >
                    <Checkbox
                      id="discord-enabled"
                      checked={field.state.value}
                      onCheckedChange={(checked) => field.handleChange(checked)}
                    />
                    Enable Discord alerts for this project
                  </label>
                )}
              </form.AppField>

              {targets.length > 0 && (
                <ul className="grid gap-2">
                  {targets.map((target, index) => (
                    <li
                      key={targetIdentity(target) ?? `${target.kind}-${index}`}
                      className="flex flex-wrap items-center justify-between gap-2 text-sm"
                    >
                      <span className="min-w-0 wrap-anywhere">
                        {target.label ??
                          (target.kind === 'channel'
                            ? `Channel ${target.channel_id ?? ''}`
                            : `DM ${target.user_id ?? ''}`)}
                      </span>
                      <Button
                        type="button"
                        variant="outline"
                        onClick={() =>
                          setTargets((current) => current.filter((_, i) => i !== index))
                        }
                      >
                        Remove
                      </Button>
                    </li>
                  ))}
                </ul>
              )}

              {discord.connected && (
                <div className="grid gap-3">
                  <Field>
                    <FieldLabel>Server</FieldLabel>
                    <OptionSelect
                      aria-label="Discord server"
                      placeholder={guildsQuery.isLoading ? 'Loading…' : 'Select a server'}
                      value={guildId}
                      onValueChange={(value) => {
                        setGuildId(value)
                        setDestination(null)
                      }}
                      options={(guildsQuery.data ?? []).map((guild) => ({
                        value: guild.id,
                        label: guild.name,
                      }))}
                    />
                  </Field>
                  <Field>
                    <FieldLabel>Send to</FieldLabel>
                    <div className="flex items-center gap-2">
                      <div className="min-w-0 flex-1">
                        <OptionSelect
                          aria-label="Discord destination"
                          placeholder={
                            !guildId
                              ? 'Pick a server first'
                              : destinationsQuery.isLoading
                                ? 'Loading…'
                                : destinationsQuery.isError
                                  ? 'Could not load destinations'
                                  : (destinationsQuery.data?.length ?? 0) === 0
                                    ? 'No channels found'
                                    : 'Channel or person'
                          }
                          value={destination}
                          onValueChange={setDestination}
                          options={(destinationsQuery.data ?? []).map((option) => ({
                            value: destinationKey(option.kind, option.id),
                            label: option.label,
                          }))}
                        />
                      </div>
                      <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        className="size-9"
                        aria-label="Add destination"
                        onClick={addDestination}
                      >
                        <Plus className="size-4" />
                      </Button>
                    </div>
                    {destinationsQuery.isError && (
                      <p className="text-sm text-destructive">
                        {errorMessage(destinationsQuery.error, 'Could not load destinations')}
                      </p>
                    )}
                  </Field>
                </div>
              )}
            </Panel>

            <Panel className="gap-3">
              <h2 className="text-base font-semibold">Stalled task threshold</h2>
              <p className="text-sm text-muted-foreground">
                Alert when someone else&apos;s assigned task sits in the same column too long. Tasks
                in the done column, which you choose in the settings, or past it are ignored.
              </p>
              <form.AppField name="days">
                {(field) => (
                  <field.TextField
                    label="Days in the same column (0 turns alerts off)"
                    type="number"
                    min={0}
                    max={30}
                    step={1}
                    required
                  />
                )}
              </form.AppField>
            </Panel>

            <form.SubmitButton className="justify-self-start">Save integrations</form.SubmitButton>
          </form.FormElement>
        </form.AppForm>
      ) : (
        <div className="grid gap-3">
          <Panel className="gap-2">
            <h2 className="text-base font-semibold">Email</h2>
            <p className="text-sm">{settings.email_enabled ? 'Enabled' : 'Disabled'}</p>
          </Panel>
          <Panel className="gap-2">
            <h2 className="text-base font-semibold">Discord</h2>
            <p className="text-sm">{settings.discord_enabled ? 'Enabled' : 'Disabled'}</p>
            {settings.discord_targets.length > 0 ? (
              <ul className="grid gap-1 text-sm text-muted-foreground">
                {settings.discord_targets.map((target) => (
                  <li key={target.id}>{target.label ?? target.kind}</li>
                ))}
              </ul>
            ) : (
              <p className="text-sm text-muted-foreground">No destinations configured</p>
            )}
          </Panel>
          <Panel className="gap-2">
            <h2 className="text-base font-semibold">Stalled task threshold</h2>
            <p className="text-sm">
              {settings.days_in_column === 0 ? 'Off' : `${settings.days_in_column} days`}
            </p>
          </Panel>
        </div>
      )}
    </main>
  )
}
