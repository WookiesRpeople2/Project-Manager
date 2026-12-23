import type { TaskField } from '@/shared/api'

import { isEmptySpec, type TaskFormValues } from './task-form.ts'

export const OPTIONAL_FIELDS = [
  { value: 'requirements', label: 'Requirements' },
  { value: 'features', label: 'Features' },
  { value: 'story_points', label: 'Story points' },
  { value: 'docs', label: 'Docs' },
  { value: 'mockups', label: 'Mockups' },
  { value: 'commits', label: 'Commits' },
] satisfies { value: TaskField; label: string }[]

export const filledFields = ({ details, spec }: TaskFormValues): TaskField[] => {
  const isFilled: Partial<Record<TaskField, boolean>> = {
    requirements: !isEmptySpec(spec),
    features: details.feature_ids.length > 0,
    story_points: details.story_points !== null,
  }
  return OPTIONAL_FIELDS.map(({ value }) => value).filter((field) => isFilled[field])
}

export const visibleFields = (
  hidden: readonly TaskField[],
  filled: readonly TaskField[],
): TaskField[] =>
  OPTIONAL_FIELDS.map(({ value }) => value).filter(
    (field) => !hidden.includes(field) || filled.includes(field),
  )
