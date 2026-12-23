import { ChevronDownIcon } from 'lucide-react'
import { useId } from 'react'

import type { Feature } from '@/shared/api'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@/shared/ui/dropdown-menu'
import { Field, FieldLabel } from '@/shared/ui/field'

import { FeatureChip } from './feature-chip'

interface Props {
  features: readonly Feature[]
  selectedIds: readonly string[]
  onToggle: (featureId: string) => void
}

export const FeaturePicks = ({ features, selectedIds, onToggle }: Props) => {
  const id = useId()
  const selected = features.filter((feature) => selectedIds.includes(feature.id))

  return (
    <Field>
      <FieldLabel id={`${id}-label`} htmlFor={id}>
        Features
      </FieldLabel>
      <DropdownMenu>
        <DropdownMenuTrigger
          id={id}
          aria-labelledby={`${id}-label ${id}`}
          disabled={features.length === 0}
          className="flex w-full min-w-0 items-center justify-between gap-1.5 rounded-md border border-input bg-background px-[0.7rem] py-[0.55rem] text-left outline-none focus-visible:border-ring disabled:cursor-not-allowed disabled:opacity-50 data-popup-open:border-ring"
        >
          <span className="flex min-w-0 flex-wrap gap-1">
            {selected.length === 0 && (features.length === 0 ? 'No features yet' : 'None')}
            {selected.map((feature) => (
              <FeatureChip key={feature.id} feature={feature} />
            ))}
          </span>
          <ChevronDownIcon aria-hidden="true" className="size-4 shrink-0" />
        </DropdownMenuTrigger>
        <DropdownMenuContent>
          {features.map((feature) => (
            <DropdownMenuCheckboxItem
              key={feature.id}
              checked={selectedIds.includes(feature.id)}
              onCheckedChange={() => onToggle(feature.id)}
            >
              <FeatureChip feature={feature} />
            </DropdownMenuCheckboxItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </Field>
  )
}
