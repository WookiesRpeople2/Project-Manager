import { createFileRoute } from '@tanstack/react-router'

import { RegisterPage, redirectSearchSchema } from '@/pages/auth'

export const Route = createFileRoute('/_guest/register')({
  validateSearch: redirectSearchSchema,
  component: RegisterPage,
})
