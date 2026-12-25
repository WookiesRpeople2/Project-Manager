import { useQueryClient, useSuspenseQuery } from '@tanstack/react-query'
import { useMemo } from 'react'

import { removeColumn, updateBoard, upsertColumn } from '@/entities/task'
import { $api, projectQueries, type BoardColumn } from '@/shared/api'
import { byPosition } from '@/shared/lib/ordering'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { useConfirm } from '@/shared/ui/confirm'
import { Field, FieldLabel } from '@/shared/ui/field'
import { useAppForm } from '@/shared/ui/form'
import { OptionSelect } from '@/shared/ui/option-select'
import { Panel } from '@/shared/ui/panel'

import { useReorderMotion } from '../model/use-reorder-motion'
import {
  COLUMN_NAME_MAX,
  columnNameSchema,
  isDuplicateName,
  newColumnSchema,
  positionForMove,
} from '../model/workflow'
import { WorkflowColumnRow } from './workflow-column-row'

interface Props {
  projectId: string
  report: FeedbackReport
}

const DUPLICATE = 'A column with this name already exists'

const ENABLED = ':not([disabled]):not([data-disabled])'

const keepFocus = (columnId: string, direction: 'up' | 'down') =>
  requestAnimationFrame(() => {
    const row = document.querySelector(`[data-column-id="${columnId}"]`)
    if (row === null || row.contains(document.activeElement)) return
    const button =
      row.querySelector<HTMLElement>(`[data-move="${direction}"]${ENABLED}`) ??
      row.querySelector<HTMLElement>(`[data-move]${ENABLED}`)
    button?.focus()
  })

export const WorkflowColumns = ({ projectId, report }: Props) => {
  const queryClient = useQueryClient()
  const confirm = useConfirm()
  const { data: board } = useSuspenseQuery(projectQueries.board(projectId))
  const columns = useMemo(() => board.columns.toSorted(byPosition), [board.columns])
  const taskCounts = useMemo(
    () => Map.groupBy(board.tasks, ({ column_id }) => column_id),
    [board.tasks],
  )
  const motionRef = useReorderMotion()

  const storeColumn = (column: BoardColumn) => upsertColumn(queryClient, projectId, column)
  const setName = (columnId: string, name: string) =>
    updateBoard(queryClient, projectId, (current) => ({
      ...current,
      columns: current.columns.map((column) =>
        column.id === columnId ? { ...column, name } : column,
      ),
    }))
  const settleMove = (saved: BoardColumn, position: number) =>
    updateBoard(queryClient, projectId, (current) => ({
      ...current,
      columns: current.columns.map((column) =>
        column.id === saved.id && column.position === position ? saved : column,
      ),
    }))
  const refetchBoard = () => queryClient.invalidateQueries(projectQueries.board(projectId))

  const create = $api.useMutation('post', '/api/projects/{project_id}/columns')
  const update = $api.useMutation('patch', '/api/projects/{project_id}/columns/{column_id}')
  const remove = $api.useMutation('delete', '/api/projects/{project_id}/columns/{column_id}')
  const inColumn = (columnId: string) => ({
    params: { path: { project_id: projectId, column_id: columnId } },
  })

  const form = useAppForm({
    defaultValues: { name: '' },
    validators: {
      onSubmit: newColumnSchema.refine(({ name }) => !isDuplicateName(columns, name), {
        message: DUPLICATE,
        path: ['name'],
      }),
    },
    onSubmit: async ({ value, formApi }) => {
      report.clear()
      try {
        const column = await create.mutateAsync({
          params: { path: { project_id: projectId } },
          body: { name: value.name.trim() },
        })
        storeColumn(column)
        formApi.reset()
      } catch (error) {
        report.failure(error)
      }
    },
  })

  const rename = async (column: BoardColumn, name: string): Promise<boolean> => {
    report.clear()
    const parsed = columnNameSchema.safeParse(name)
    if (!parsed.success) {
      report.failure(new Error(parsed.error.issues[0]?.message ?? 'Invalid name'))
      return false
    }
    if (isDuplicateName(columns, parsed.data, column.id)) {
      report.failure(new Error(DUPLICATE))
      return false
    }
    setName(column.id, parsed.data)
    try {
      const saved = await update.mutateAsync({
        ...inColumn(column.id),
        body: { name: parsed.data },
      })
      setName(column.id, saved.name)
      return true
    } catch (error) {
      setName(column.id, column.name)
      report.failure(error)
      return false
    }
  }

  const move = async (index: number, offset: -1 | 1) => {
    const column = columns[index]
    if (column === undefined) return
    report.clear()
    const position = positionForMove(columns, index, index + offset)
    storeColumn({ ...column, position })
    keepFocus(column.id, offset < 0 ? 'up' : 'down')
    try {
      settleMove(await update.mutateAsync({ ...inColumn(column.id), body: { position } }), position)
    } catch (error) {
      await refetchBoard()
      report.failure(error)
    }
  }

  const markDone = async (columnId: string) => {
    report.clear()
    try {
      const saved = await update.mutateAsync({ ...inColumn(columnId), body: { is_done: true } })
      updateBoard(queryClient, projectId, (current) => ({
        ...current,
        columns: current.columns.map((column) => ({ ...column, is_done: column.id === saved.id })),
      }))
    } catch (error) {
      report.failure(error)
    }
  }

  const deleteColumn = async (column: BoardColumn) => {
    const isConfirmed = await confirm({
      title: `Delete ${column.name}?`,
      description: 'The column disappears from the board for everyone on this project.',
      action: 'Delete column',
    })
    if (!isConfirmed) return
    report.clear()
    try {
      await remove.mutateAsync(inColumn(column.id))
      removeColumn(queryClient, projectId, column.id)
    } catch (error) {
      report.failure(error)
    }
  }

  return (
    <Panel className="gap-3">
      <div className="grid gap-1">
        <h2 className="text-base font-semibold">Workflow</h2>
        <p className="text-sm text-muted-foreground">
          The columns tasks move through on the board, left to right. Renaming keeps every task
          where it is, and new columns are added just before the last one.
        </p>
      </div>
      <ol className="relative grid gap-[0.35rem]">
        {columns.map((column, index) => (
          <WorkflowColumnRow
            key={column.id}
            ref={motionRef(column.id)}
            column={column}
            index={index}
            taskCount={taskCounts.get(column.id)?.length ?? 0}
            columnCount={columns.length}
            onRename={(name) => rename(column, name)}
            onMove={(offset) => void move(index, offset)}
            onDelete={() => void deleteColumn(column)}
          />
        ))}
      </ol>
      <Field>
        <FieldLabel htmlFor="done-column">Done column</FieldLabel>
        <OptionSelect
          id="done-column"
          options={columns.map(({ id, name }) => ({ value: id, label: name }))}
          value={columns.find(({ is_done }) => is_done)?.id ?? null}
          onValueChange={(columnId) => columnId !== null && void markDone(columnId)}
        />
        <p className="text-sm font-normal">
          Tasks in this column, and in any column after it, are finished: nobody gets stalled-task
          alerts about them, and the stats count them as done.
        </p>
      </Field>
      <form.AppForm>
        <form.FormElement className="flex flex-wrap items-end gap-[0.45rem]">
          <form.AppField name="name">
            {(field) => (
              <field.TextField
                label="Add a column"
                placeholder="New column, e.g. QA"
                maxLength={COLUMN_NAME_MAX}
                fieldClassName="min-w-[12rem] flex-1"
              />
            )}
          </form.AppField>
          <form.SubmitButton>Add column</form.SubmitButton>
        </form.FormElement>
      </form.AppForm>
    </Panel>
  )
}
