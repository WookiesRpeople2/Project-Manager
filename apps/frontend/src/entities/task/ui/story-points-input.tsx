import { useId } from 'react'

import { Field, FieldLabel } from '@/shared/ui/field'
import { Input } from '@/shared/ui/input'

const MAX_POINTS = 100

interface Props {
  value: number | null
  onChange: (points: number | null) => void
}

const parsePoints = (points: number): number | null =>
  Number.isNaN(points) ? null : Math.min(MAX_POINTS, Math.max(0, Math.trunc(points)))

export const StoryPointsInput = ({ value, onChange }: Props) => {
  const id = useId()

  return (
    <Field>
      <FieldLabel htmlFor={id}>Story points</FieldLabel>
      <Input
        id={id}
        type="number"
        min={0}
        max={MAX_POINTS}
        placeholder="None"
        value={value ?? ''}
        onChange={(event) => onChange(parsePoints(event.target.valueAsNumber))}
      />
    </Field>
  )
}
