import { Button } from '@/shared/ui/button'
import { Checkbox } from '@/shared/ui/checkbox'
import { Field } from '@/shared/ui/field'
import { withFieldGroup } from '@/shared/ui/form'
import { Markdown } from '@/shared/ui/markdown'
import { MarkdownEditor } from '@/shared/ui/markdown-editor'

import { emptyTaskForm } from '../model/task-form'

interface Props {
  isReadOnly?: boolean
}

const props: Props = {}

export const TaskSpecFields = withFieldGroup({
  defaultValues: emptyTaskForm.spec,
  props,
  render: ({ group, isReadOnly = false }) => (
    <>
      <group.AppField name="goal">
        {(field) => (
          <field.TextareaField
            label="Goal / problem"
            rows={2}
            placeholder="What exactly should this achieve?"
          />
        )}
      </group.AppField>
      <group.AppField name="criteria" mode="array">
        {(criteria) => (
          <div>
            <div className="flex items-center justify-between gap-3">
              <strong>Acceptance criteria</strong>
              <Button
                variant="outline"
                onClick={() =>
                  criteria.pushValue({ id: crypto.randomUUID(), text: '', done: false })
                }
              >
                Add
              </Button>
            </div>
            <ul className="mt-2 grid gap-[0.4rem]">
              {criteria.state.value.map(({ id }, index) => (
                <li key={id} className="grid grid-cols-[auto_1fr_auto] items-center gap-[0.4rem]">
                  <group.AppField name={`criteria[${index}].done`}>
                    {(field) => (
                      <Checkbox
                        aria-label="Criterion met"
                        checked={field.state.value}
                        onCheckedChange={field.handleChange}
                      />
                    )}
                  </group.AppField>
                  <group.AppField name={`criteria[${index}].text`}>
                    {(field) => <field.TextField placeholder="Criterion…" />}
                  </group.AppField>
                  <Button
                    variant="outline"
                    aria-label="Remove criterion"
                    onClick={() => criteria.removeValue(index)}
                  >
                    ×
                  </Button>
                </li>
              ))}
            </ul>
          </div>
        )}
      </group.AppField>
      <group.AppField name="details">
        {(field) => (
          <Field>
            <span>Details</span>
            {isReadOnly ? (
              <Markdown>{field.state.value}</Markdown>
            ) : (
              <MarkdownEditor
                label="Details"
                defaultValue={field.state.value}
                placeholder="Edge cases, API notes, UX details…"
                onChange={field.handleChange}
              />
            )}
          </Field>
        )}
      </group.AppField>
    </>
  ),
})
