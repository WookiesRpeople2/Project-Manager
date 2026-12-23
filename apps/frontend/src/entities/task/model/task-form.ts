import { z } from 'zod'

import type { Task, TaskPriority, TaskSpec } from '@/shared/api'

export interface TaskDetails {
  assignee_id: string | null
  feature_ids: string[]
  priority: TaskPriority
  story_points: number | null
  description: string
}

export interface TaskFormValues {
  title: string
  details: TaskDetails
  spec: TaskSpec
}

export const PRIORITY_OPTIONS = (['low', 'medium', 'high', 'urgent'] satisfies TaskPriority[]).map(
  (priority) => ({ value: priority, label: priority }),
)

export const emptyTaskForm: TaskFormValues = {
  title: '',
  details: {
    assignee_id: null,
    feature_ids: [],
    priority: 'medium',
    story_points: null,
    description: '',
  },
  spec: { goal: '', criteria: [], details: '' },
}

export const taskFormValues = (task: Task): TaskFormValues => ({
  title: task.title,
  details: {
    assignee_id: task.assignee_id,
    feature_ids: task.feature_ids,
    priority: task.priority,
    story_points: task.story_points,
    description: task.description,
  },
  spec: task.spec,
})

export const isEmptySpec = ({ goal, criteria, details }: TaskSpec): boolean =>
  goal === '' && details === '' && criteria.length === 0

export const taskTitleSchema = z.string().trim().min(1, 'Title is required')
