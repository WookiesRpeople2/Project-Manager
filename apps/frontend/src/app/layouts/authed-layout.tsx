import { useQueryClient, useSuspenseQuery } from '@tanstack/react-query'
import {
  Link,
  Outlet,
  useMatches,
  useMatchRoute,
  useNavigate,
  type LinkProps,
} from '@tanstack/react-router'
import { CircleUser, LogOut } from 'lucide-react'
import { useLayoutEffect, useRef } from 'react'

import { accountQueries, projectQueries } from '@/shared/api'
import { clearToken } from '@/shared/auth'
import { Avatar, AvatarFallback } from '@/shared/ui/avatar'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/shared/ui/dropdown-menu'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/shared/ui/tooltip'

const LINKS = [
  { to: '/projects/$projectId', label: 'Board', exact: true },
  { to: '/projects/$projectId/sprints', label: 'Sprints', exact: false },
  { to: '/projects/$projectId/roadmap', label: 'Roadmap', exact: false },
  { to: '/projects/$projectId/stats', label: 'Stats', exact: false },
  { to: '/projects/$projectId/documents', label: 'Docs', exact: false },
  { to: '/projects/$projectId/settings', label: 'Settings', exact: false },
] as const satisfies { to: LinkProps['to']; label: string; exact: boolean }[]

export const AuthedLayout = () => {
  const projectId = useMatches({
    select: (matches) => {
      const params = matches.at(-1)?.params
      return params && 'projectId' in params ? params.projectId : undefined
    },
  })
  const matchRoute = useMatchRoute()
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const { data: user } = useSuspenseQuery(accountQueries.currentUser())
  const { data: projects } = useSuspenseQuery(projectQueries.list())
  const projectName = projects.find(({ id }) => id === projectId)?.name
  const section =
    projectId === undefined
      ? undefined
      : LINKS.find(({ to, exact }) =>
          matchRoute({ to, params: { projectId }, fuzzy: !exact, includeSearch: false }),
        )
  const sectionName = section?.label

  const tabsRef = useRef<HTMLElement>(null)
  const indicatorRef = useRef<HTMLSpanElement>(null)
  const pointerTab = useRef<string | null>(null)

  useLayoutEffect(() => {
    const tabs = tabsRef.current
    const indicator = indicatorRef.current
    const activeTab = tabs?.querySelector<HTMLAnchorElement>('[data-status="active"]')
    if (!tabs || !indicator || !activeTab) return undefined

    const placeIndicator = (animate: boolean) => {
      const transform = `translateX(${activeTab.offsetLeft}px) scaleX(${activeTab.offsetWidth})`
      if (indicator.style.transform === transform) return
      indicator.toggleAttribute('data-slide', animate && indicator.style.transform !== '')
      indicator.style.transform = transform
      indicator.style.opacity = '1'
    }

    placeIndicator(pointerTab.current === sectionName)
    pointerTab.current = null
    const observer = new ResizeObserver(() => placeIndicator(false))
    observer.observe(tabs)
    for (const tab of tabs.querySelectorAll('a')) observer.observe(tab)
    return () => observer.disconnect()
  }, [sectionName])

  const signOut = async () => {
    clearToken()
    await navigate({ to: '/login' })
    queryClient.clear()
  }

  return (
    <div className="flex min-h-dvh flex-col">
      <header className="sticky top-0 z-20 grid shrink-0 auto-rows-auto grid-cols-[minmax(0,1fr)_auto] grid-rows-[3.5rem] items-center gap-x-4 border-b border-border bg-background/95 px-4 backdrop-blur-md md:grid-cols-[minmax(0,1fr)_auto_auto]">
        <nav
          aria-label="Breadcrumb"
          className="flex min-w-0 items-center gap-2 text-sm font-semibold"
        >
          <Link
            to="/"
            activeOptions={{ exact: true }}
            className="shrink-0 text-muted-foreground hover:text-foreground data-[status=active]:text-foreground"
          >
            Projects
          </Link>
          {projectId !== undefined && (
            <>
              <span aria-hidden="true" className="text-muted-foreground">
                /
              </span>
              <Tooltip>
                <TooltipTrigger
                  render={
                    <Link
                      to="/projects/$projectId"
                      params={{ projectId }}
                      className="min-w-0 truncate hover:underline"
                    />
                  }
                >
                  {projectName ?? 'Project'}
                </TooltipTrigger>
                {projectName != null && <TooltipContent>{projectName}</TooltipContent>}
              </Tooltip>
              {sectionName !== undefined && (
                <>
                  <span aria-hidden="true" className="text-muted-foreground">
                    /
                  </span>
                  <span aria-current="page" className="shrink-0">
                    {sectionName}
                  </span>
                </>
              )}
            </>
          )}
        </nav>
        <DropdownMenu>
          <DropdownMenuTrigger
            type="button"
            aria-label={`Account menu for ${user.name}`}
            className="col-start-2 row-start-1 inline-flex size-10 items-center justify-center rounded-full hover:bg-secondary focus-visible:outline-2 focus-visible:outline-ring data-popup-open:bg-secondary md:col-start-3"
          >
            <Avatar aria-hidden="true">
              <AvatarFallback>
                {Array.from(user.name.trim())[0]?.toLocaleUpperCase() ?? '?'}
              </AvatarFallback>
            </Avatar>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" aria-label="Account" className="text-sm">
            <div className="max-w-56 truncate border-b border-border px-2.5 py-2 text-muted-foreground">
              {user.name}
            </div>
            <DropdownMenuItem render={<Link to="/account" />}>
              <CircleUser aria-hidden="true" />
              Account
            </DropdownMenuItem>
            <DropdownMenuItem variant="destructive" onClick={() => void signOut()}>
              <LogOut aria-hidden="true" />
              Sign out
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        {projectId !== undefined && (
          <div className="col-span-2 row-start-2 overflow-x-auto py-2 md:col-span-1 md:col-start-2 md:row-start-1">
            <nav
              ref={tabsRef}
              className="relative flex w-max items-center gap-[0.8rem] text-[0.9rem] font-semibold"
              aria-label="Project"
            >
              {LINKS.map(({ to, label, exact }) => (
                <Link
                  key={to}
                  to={to}
                  params={{ projectId }}
                  activeOptions={{ exact, includeSearch: false }}
                  onClick={(event) => {
                    pointerTab.current =
                      event.detail > 0 &&
                      !event.metaKey &&
                      !event.ctrlKey &&
                      !event.shiftKey &&
                      !event.altKey &&
                      sectionName !== label
                        ? label
                        : null
                  }}
                  className="text-muted-foreground hover:text-foreground data-[status=active]:text-foreground"
                >
                  {label}
                </Link>
              ))}
              <span
                ref={indicatorRef}
                aria-hidden="true"
                className="pointer-events-none absolute -bottom-1 left-0 h-0.5 w-px origin-left bg-brand opacity-0 motion-safe:data-slide:transition-transform motion-safe:data-slide:duration-150 motion-safe:data-slide:ease-[cubic-bezier(0.77,0,0.175,1)]"
              />
            </nav>
          </div>
        )}
      </header>
      <Outlet />
    </div>
  )
}
