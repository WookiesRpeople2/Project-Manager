import type { QueryClient } from '@tanstack/react-query'

import {
  projectQueries,
  type BoardColumn,
  type Feature,
  type ProjectBoard,
  type Task,
} from '@/shared/api'

export const updateBoard = (
  queryClient: QueryClient,
  projectId: string,
  update: (board: ProjectBoard) => ProjectBoard,
): void => {
  queryClient.setQueryData<ProjectBoard>(projectQueries.board(projectId).queryKey, (board) =>
    board === undefined ? board : update(board),
  )
}

const upsertById = <T extends { id: string }>(items: readonly T[], item: T): T[] =>
  items.some(({ id }) => id === item.id)
    ? items.map((current) => (current.id === item.id ? item : current))
    : [...items, item]

export const upsertColumn = (queryClient: QueryClient, projectId: string, column: BoardColumn) =>
  updateBoard(queryClient, projectId, (board) => ({
    ...board,
    columns: upsertById(board.columns, column),
  }))

export const upsertFeature = (queryClient: QueryClient, projectId: string, feature: Feature) =>
  updateBoard(queryClient, projectId, (board) => ({
    ...board,
    features: upsertById(board.features, feature),
  }))

export const removeColumn = (queryClient: QueryClient, projectId: string, columnId: string) =>
  updateBoard(queryClient, projectId, (board) => ({
    ...board,
    columns: board.columns.filter(({ id }) => id !== columnId),
  }))

export const upsertTask = (queryClient: QueryClient, projectId: string, task: Task): void =>
  updateBoard(queryClient, projectId, (board) => ({
    ...board,
    tasks: board.tasks.some(({ id }) => id === task.id)
      ? board.tasks.map((current) => (current.id === task.id ? task : current))
      : [...board.tasks, task],
  }))

export const removeTask = (queryClient: QueryClient, projectId: string, taskId: string): void =>
  updateBoard(queryClient, projectId, (board) => ({
    ...board,
    tasks: board.tasks.filter(({ id }) => id !== taskId),
  }))
