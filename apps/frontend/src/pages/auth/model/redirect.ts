import { z } from 'zod'

export const redirectSearchSchema = z.object({
  redirect: z.string().optional().catch(undefined),
})

export const safeRedirect = (target: string | undefined): string =>
  target?.startsWith('/') && !target.startsWith('//') && !target.includes('\\') ? target : '/'
