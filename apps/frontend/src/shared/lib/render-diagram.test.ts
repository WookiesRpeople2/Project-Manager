import assert from 'node:assert/strict'
import { test } from 'node:test'

import { renderDiagram } from './render-diagram.ts'

void test('draws Mermaid source as an image with its size', async () => {
  const { src, width, height } = await renderDiagram('flowchart LR\n  A[Draft & review] --> B')
  assert.match(
    decodeURIComponent(src),
    /^data:image\/svg\+xml,<svg .*Draft &amp; review.*<\/svg>$/s,
  )
  assert.ok(width > height && height > 0)
})

void test('rejects source with a mistake, with a message that says where', async () => {
  await assert.rejects(renderDiagram('flowchart LR\n  A -->'), /line 2/)
})
