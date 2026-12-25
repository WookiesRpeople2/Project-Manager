import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { SprintDetail } from '@/shared/api'

import { buildStats, percent, type StatsTask } from './project-stats.ts'

const NOW = new Date(2026, 11, 23, 12)

const task = (column: string, enteredAt: Date, rest: Partial<StatsTask> = {}): StatsTask => ({
  column_id: column,
  column_entered_at: enteredAt.toISOString(),
  assignee_id: null,
  sprint_id: null,
  feature_ids: [],
  ...rest,
})

const board = (tasks: StatsTask[]) => ({
  columns: [
    { id: 'done', project_id: 'p', name: 'Done', position: 2, is_done: true, created_at: '' },
    { id: 'todo', project_id: 'p', name: 'Todo', position: 1, is_done: false, created_at: '' },
    {
      id: 'archive',
      project_id: 'p',
      name: 'Archive',
      position: 3,
      is_done: false,
      created_at: '',
    },
  ],
  tasks,
  features: [{ id: 'f', project_id: 'p', name: 'F', description: '', color: '', created_at: '' }],
  members: [{ user_id: 'ana', email: '', name: 'Ana', role: 'owner' as const }],
})

const sprint = (id: string, startsOn: string): SprintDetail => ({
  id,
  project_id: 'p',
  name: id,
  goal: '',
  status: 'planned',
  starts_on: startsOn,
  ends_on: null,
  started_at: null,
  ended_at: null,
  created_at: '',
  objectives: [],
})

void test('counts the done column and later ones as done, in the week a task reached it', () => {
  const { overall, weeks } = buildStats(
    board([
      task('done', new Date(2026, 11, 21, 0)),
      task('done', new Date(2026, 11, 20, 23, 59)),
      task('archive', new Date(2020, 0, 1)),
      task('todo', new Date(2026, 11, 22)),
    ]),
    [],
    NOW,
  )
  assert.equal(percent(overall), 75)
  assert.deepEqual(
    weeks.map(({ count }) => count),
    [0, 0, 0, 0, 0, 0, 1, 1],
  )
})

void test('groups by sprint, feature, and assignee, leaving out empty groups', () => {
  const { sprints, features, people } = buildStats(
    board([
      task('done', NOW, { sprint_id: 'late', assignee_id: 'ana', feature_ids: ['f'] }),
      task('todo', NOW, { sprint_id: 'early', assignee_id: 'ana', feature_ids: ['f'] }),
    ]),
    [sprint('late', '2026-12-10'), sprint('empty', '2026-12-05'), sprint('early', '2026-12-01')],
    NOW,
  )
  const counts = (items: typeof sprints) => items.map(({ id, value, total }) => [id, value, total])
  assert.deepEqual(counts(sprints), [
    ['early', 0, 1],
    ['late', 1, 1],
  ])
  assert.deepEqual(counts(features), [['f', 1, 2]])
  assert.deepEqual(counts(people), [['ana', 1, 1]])
})

void test('an empty project has no progress instead of dividing by zero', () => {
  assert.equal(percent(buildStats(board([]), [], NOW).overall), 0)
})
