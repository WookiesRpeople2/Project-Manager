import type { ReactNode } from 'react'

import type { Feature, ProjectMember, TaskField } from '@/shared/api'
import { withFieldGroup } from '@/shared/ui/form'

import { emptyTaskForm, PRIORITY_OPTIONS } from '../model/task-form'
import { FeaturePicks } from './feature-picks'
import { StoryPointsInput } from './story-points-input'

interface Props {
  features: readonly Feature[]
  members: readonly ProjectMember[]
  visible: readonly TaskField[]
  children?: ReactNode
}

const props: Props = { features: [], members: [], visible: [] }

export const TaskDetailsFields = withFieldGroup({
  defaultValues: emptyTaskForm.details,
  props,
  render: ({ group, features, members, visible, children }) => (
    <>
      <group.AppField name="assignee_id">
        {(field) => (
          <field.SelectField
            label="Assignee"
            options={[
              { value: null, label: 'Unassigned' },
              ...members.map(({ user_id: value, name: label }) => ({ value, label })),
            ]}
          />
        )}
      </group.AppField>
      {children}
      {visible.includes('features') && (
        <group.AppField name="feature_ids">
          {(field) => (
            <FeaturePicks
              features={features}
              selectedIds={field.state.value}
              onToggle={(id) =>
                field.handleChange((ids) =>
                  ids.includes(id) ? ids.filter((current) => current !== id) : [...ids, id],
                )
              }
            />
          )}
        </group.AppField>
      )}
      <group.AppField name="priority">
        {(field) => <field.SelectField label="Priority" options={PRIORITY_OPTIONS} />}
      </group.AppField>
      {visible.includes('story_points') && (
        <group.AppField name="story_points">
          {(field) => <StoryPointsInput value={field.state.value} onChange={field.handleChange} />}
        </group.AppField>
      )}
    </>
  ),
})
