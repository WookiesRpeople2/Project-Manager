import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { DocFolder, Document } from '@/shared/api'

import { documentTree, folderPaths, type DocumentFolder } from './document-tree.ts'

const folder = (id: string, name: string, parent_id: string | null = null): DocFolder => ({
  id,
  name,
  parent_id,
  project_id: 'project',
  created_at: '',
})

const document = (id: string, name: string, folder_id: string | null = null): Document => ({
  id,
  name,
  folder_id,
  project_id: 'project',
  created_at: '',
  file_path: '',
  kind: 'md',
  mime: 'text/markdown',
  pinned: false,
})

const folders = [
  folder('web', 'Web', 'eng'),
  folder('eng', 'Engineering'),
  folder('api', 'API', 'eng'),
  folder('old', 'Archive'),
]
const documents = [
  document('1', 'Overview', 'web'),
  document('2', 'Overview', 'api'),
  document('3', 'Auth', 'api'),
  document('4', 'Handbook'),
]

const outline = (tree: DocumentFolder): unknown[] => [
  ...tree.folders.map((child) => [child.name, outline(child)]),
  ...tree.documents.map(({ id }) => id),
]

void test('nests docs in sorted folders and leaves out empty ones', () => {
  assert.deepEqual(outline(documentTree(folders, documents)), [
    [
      'Engineering',
      [
        ['API', ['3', '2']],
        ['Web', ['1']],
      ],
    ],
    '4',
  ])
})

void test('searches doc names, and a matching folder shows everything inside', () => {
  assert.deepEqual(outline(documentTree(folders, documents, ' OVER ')), [
    [
      'Engineering',
      [
        ['API', ['2']],
        ['Web', ['1']],
      ],
    ],
  ])
  assert.deepEqual(outline(documentTree(folders, documents, 'api')), [
    ['Engineering', [['API', ['3', '2']]]],
  ])
  assert.deepEqual(outline(documentTree(folders, documents, 'nothing')), [])
})

void test('tells docs with the same name apart by folder path', () => {
  const paths = folderPaths(documentTree(folders, documents))
  assert.equal(paths.get('1'), 'Engineering / Web')
  assert.equal(paths.get('2'), 'Engineering / API')
  assert.equal(paths.get('4'), '')
})
