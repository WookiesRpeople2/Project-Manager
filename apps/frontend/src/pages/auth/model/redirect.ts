import { z } from 'zod'

export const optionalText = z.string().optional().catch(undefined)

export const redirectSearchSchema = z.object({
  redirect: optionalText,
})

export const safeRedirect = (target: string | undefined): string =>
  target?.startsWith('/') && !target.startsWith('//') && !target.includes('\\') ? target : '/'
