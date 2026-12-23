import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { DocFolder, Document } from '@/shared/api'

import { compareLibraryPaths, libraryEntry, libraryTree } from './library-tree.ts'

const folder = (id: string, name: string, parent_id: string | null = null): DocFolder => ({
  id,
  name,
  parent_id,
  project_id: 'project',
  created_at: '',
})

const document = (
  id: string,
  name: string,
  folder_id: string | null = null,
  pinned = false,
): Document => ({
  id,
  name,
  folder_id,
  pinned,
  project_id: 'project',
  created_at: '',
  file_path: '',
  kind: 'md',
  mime: 'text/markdown',
})

const toEntry = (path: string) => ({
  path,
  segments: path.split('/').filter(Boolean),
  isDirectory: path.endsWith('/'),
})

void test('finds a folder with or without its trailing slash', () => {
  const tree = libraryTree([folder('eng', 'Engineering')], [])

  assert.equal(libraryEntry(tree, 'Engineering')?.id, 'eng')
  assert.equal(libraryEntry(tree, 'Engineering/')?.id, 'eng')
  assert.equal(libraryEntry(tree, 'Other'), undefined)
})

void test('sorts folders first, then pinned docs, level by level', () => {
  const tree = libraryTree(
    [folder('eng', 'Engineering'), folder('api', 'API', 'eng'), folder('old', 'Archive')],
    [document('1', 'Aims'), document('2', 'Zoo', null, true), document('3', 'Auth', 'api')],
  )
  const sorted = tree.paths
    .toReversed()
    .map(toEntry)
    .toSorted((left, right) => compareLibraryPaths(tree, left, right))
    .map(({ path }) => path)

  assert.deepEqual(sorted, [
    'Archive/',
    'Engineering/',
    'Engineering/API/',
    'Engineering/API/Auth',
    'Zoo',
    'Aims',
  ])
})
