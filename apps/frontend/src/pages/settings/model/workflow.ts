import { z } from 'zod'

import type { BoardColumn } from '@/shared/api'
import { positionAt } from '@/shared/lib/ordering'

export const COLUMN_NAME_MAX = 60

export const columnNameSchema = z
  .string()
  .trim()
  .min(1, 'Name the column')
  .max(COLUMN_NAME_MAX, `Keep it under ${COLUMN_NAME_MAX} characters`)

export const newColumnSchema = z.object({ name: columnNameSchema })

export const isDuplicateName = (
  columns: readonly BoardColumn[],
  name: string,
  exceptId?: string,
): boolean => {
  const wanted = name.trim().toLowerCase()
  return columns.some(
    (column) => column.id !== exceptId && column.name.trim().toLowerCase() === wanted,
  )
}

export const positionForMove = (
  columns: readonly BoardColumn[],
  from: number,
  to: number,
): number =>
  positionAt(
    columns.filter((_, index) => index !== from),
    to,
  )
