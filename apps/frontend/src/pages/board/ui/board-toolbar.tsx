import { useState } from 'react'

import { useCanEdit, type Feature, type ProjectMember } from '@/shared/api'
import { initials } from '@/shared/lib/initials'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { OptionSelect } from '@/shared/ui/option-select'
import { ToggleGroupItem } from '@/shared/ui/toggle-group'

import type { BoardFilter } from '../model/board-filter'
import { CreateFeatureForm } from './create-feature-form'
import { FilterRow } from './filter-row'

const VISIBLE_FEATURES = 3

interface Props {
  projectId: string
  features: readonly Feature[]
  members: readonly ProjectMember[]
  filter: BoardFilter
  onFilterChange: (filter: BoardFilter) => void
  report: FeedbackReport
}

export const BoardToolbar = ({
  projectId,
  features,
  members,
  filter,
  onFilterChange,
  report,
}: Props) => {
  const canEdit = useCanEdit(projectId)
  const [isAddingFeature, setIsAddingFeature] = useState(false)
  const overflow = features.slice(VISIBLE_FEATURES)
  const filterFeature = (feature: string) => onFilterChange({ ...filter, feature })

  return (
    <div className="flex flex-wrap items-start justify-between gap-4 border-b border-border bg-[rgba(16,18,20,0.72)] px-6 py-[0.85rem]">
      <div className="flex min-w-0 flex-1 flex-col gap-[0.55rem]">
        <FilterRow
          label="Feature"
          value={filter.feature}
          onChange={filterFeature}
          trailing={
            <>
              {overflow.length > 0 && (
                <OptionSelect
                  size="sm"
                  aria-label="More features"
                  value={overflow.some(({ id }) => id === filter.feature) ? filter.feature : 'all'}
                  onValueChange={(feature) => filterFeature(feature ?? 'all')}
                  options={[
                    { value: 'all', label: 'More…' },
                    ...overflow.map(({ id, name }) => ({ value: id, label: name })),
                  ]}
                />
              )}
              {canEdit && (
                <button
                  type="button"
                  aria-label="New feature"
                  aria-expanded={isAddingFeature}
                  className="rounded-sm px-[0.65rem] py-[0.32rem] text-[0.8rem] leading-[1.2] font-semibold text-muted-foreground hover:bg-white/4 hover:text-foreground aria-expanded:bg-secondary aria-expanded:text-foreground"
                  onClick={() => setIsAddingFeature((isOpen) => !isOpen)}
                >
                  +
                </button>
              )}
            </>
          }
        >
          <ToggleGroupItem value="all">All</ToggleGroupItem>
          <ToggleGroupItem value="none">None</ToggleGroupItem>
          {features.slice(0, VISIBLE_FEATURES).map(({ id, name, color }) => (
            <ToggleGroupItem
              key={id}
              value={id}
              style={{ '--feature': color }}
              className="aria-pressed:bg-[color-mix(in_oklab,var(--feature)_14%,var(--secondary))] aria-pressed:ring-[color-mix(in_oklab,var(--feature)_35%,#2f373f)]"
            >
              <span className="size-[7px] shrink-0 rounded-[1px] bg-(--feature)" />
              {name}
            </ToggleGroupItem>
          ))}
        </FilterRow>
        <FilterRow
          label="Assignee"
          value={filter.assignee}
          onChange={(assignee) => onFilterChange({ ...filter, assignee })}
        >
          <ToggleGroupItem value="all">All</ToggleGroupItem>
          <ToggleGroupItem value="none">Unassigned</ToggleGroupItem>
          {members.map(({ user_id, name }) => (
            <ToggleGroupItem
              key={user_id}
              value={user_id}
              className="group/person aria-pressed:bg-brand-soft aria-pressed:ring-[color-mix(in_oklab,var(--brand)_28%,#2f373f)]"
            >
              <span className="inline-grid size-4 shrink-0 place-items-center rounded-xs bg-white/8 text-[0.55rem] font-bold text-muted-foreground group-aria-pressed/person:bg-brand/22 group-aria-pressed/person:text-brand">
                {initials(name)}
              </span>
              {name}
            </ToggleGroupItem>
          ))}
        </FilterRow>
      </div>
      {isAddingFeature && (
        <CreateFeatureForm
          projectId={projectId}
          featureCount={features.length}
          report={report}
          onClose={() => setIsAddingFeature(false)}
          onCreated={filterFeature}
        />
      )}
    </div>
  )
}
