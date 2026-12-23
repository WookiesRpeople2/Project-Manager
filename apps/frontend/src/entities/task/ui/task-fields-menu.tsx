import { Plus } from 'lucide-react'

import type { TaskField } from '@/shared/api'
import { Button } from '@/shared/ui/button'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@/shared/ui/dropdown-menu'

import { OPTIONAL_FIELDS, visibleFields } from '../model/task-fields'

interface Props {
  hidden: readonly TaskField[]
  filled: readonly TaskField[]
  onChange: (hidden: TaskField[]) => void
}

export const TaskFieldsMenu = ({ hidden, filled, onChange }: Props) => {
  const visible = visibleFields(hidden, filled)

  return (
    <DropdownMenu>
      <DropdownMenuTrigger render={<Button variant="outline" className="col-span-full" />}>
        <Plus aria-hidden="true" />
        Add or remove fields
      </DropdownMenuTrigger>
      <DropdownMenuContent>
        {OPTIONAL_FIELDS.map(({ value, label }) => (
          <DropdownMenuCheckboxItem
            key={value}
            checked={visible.includes(value)}
            disabled={filled.includes(value)}
            onCheckedChange={(isShown) =>
              onChange(isShown ? hidden.filter((field) => field !== value) : [...hidden, value])
            }
          >
            {label}
            {filled.includes(value) && (
              <small className="font-normal text-muted-foreground">in use</small>
            )}
          </DropdownMenuCheckboxItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
