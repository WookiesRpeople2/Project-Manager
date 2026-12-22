import { useSuspenseQuery } from '@tanstack/react-query'

import type { MemberRole } from './generated/schema'
import { projectQueries } from './queries'

export const useProjectRole = (projectId: string): MemberRole => {
  const { data: projects } = useSuspenseQuery(projectQueries.list())
  return projects.find(({ id }) => id === projectId)?.role ?? 'viewer'
}

export const useCanEdit = (projectId: string): boolean => useProjectRole(projectId) !== 'viewer'
