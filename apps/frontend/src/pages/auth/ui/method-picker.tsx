import { ToggleGroup, ToggleGroupItem } from '@/shared/ui/toggle-group'

import type { SignInMethod } from '../model/sign-in-method'

interface Props {
  value: SignInMethod
  onChange: (method: SignInMethod) => void
}

const methods: readonly { value: SignInMethod; label: string }[] = [
  { value: 'password', label: 'Password' },
  { value: 'magic-link', label: 'Magic link' },
]

export const MethodPicker = ({ value, onChange }: Props) => (
  <ToggleGroup
    aria-label="Sign-in method"
    className="gap-1"
    value={[value]}
    onValueChange={([next]) => {
      const method = methods.find((candidate) => candidate.value === next)
      if (method !== undefined) onChange(method.value)
    }}
  >
    {methods.map((method) => (
      <ToggleGroupItem key={method.value} value={method.value}>
        {method.label}
      </ToggleGroupItem>
    ))}
  </ToggleGroup>
)
