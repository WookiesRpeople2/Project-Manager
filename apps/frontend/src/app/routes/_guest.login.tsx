import { createFileRoute } from '@tanstack/react-router'

import { LoginPage, redirectSearchSchema } from '@/pages/auth'

export const Route = createFileRoute('/_guest/login')({
  validateSearch: redirectSearchSchema,
  component: LoginPage,
})
