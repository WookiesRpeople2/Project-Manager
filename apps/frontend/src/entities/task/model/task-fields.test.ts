import assert from 'node:assert/strict'
import { test } from 'node:test'

import { filledFields, visibleFields } from './task-fields.ts'
import { emptyTaskForm } from './task-form.ts'

void test('a hidden field stays visible while it has content', () => {
  const { details } = emptyTaskForm
  const filled = filledFields({ ...emptyTaskForm, details: { ...details, story_points: 0 } })

  assert.deepEqual(filledFields(emptyTaskForm), [])
  assert.deepEqual(filled, ['story_points'])
  assert.deepEqual(visibleFields(['story_points', 'mockups', 'docs'], filled), [
    'requirements',
    'features',
    'story_points',
    'commits',
  ])
})
