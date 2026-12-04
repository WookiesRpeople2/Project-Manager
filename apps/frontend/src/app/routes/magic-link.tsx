import { createFileRoute } from '@tanstack/react-router'
import { z } from 'zod'

import { MagicLinkPage } from '@/pages/auth'

const searchSchema = z.object({
  token: z.string().optional().catch(undefined),
})

export const Route = createFileRoute('/magic-link')({
  validateSearch: searchSchema,
  component: MagicLinkPage,
})
