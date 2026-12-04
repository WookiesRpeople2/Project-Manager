import { z } from 'zod'

const optionalText = z.string().optional().catch(undefined)

export const oauthRequestSchema = z.object({
  response_type: optionalText,
  client_id: optionalText,
  redirect_uri: optionalText,
  code_challenge: optionalText,
  code_challenge_method: optionalText,
  scope: optionalText,
  state: optionalText,
  resource: optionalText,
})

export type OAuthRequest = z.infer<typeof oauthRequestSchema>

export const redirectSearchSchema = z.object({
  redirect: optionalText,
})

export const safeRedirect = (target: string | undefined): string =>
  target?.startsWith('/') && !target.startsWith('//') && !target.includes('\\') ? target : '/'

export const redirectDestination = (uri: string): string => {
  try {
    const url = new URL(uri)
    return url.host === '' ? url.protocol : `${url.protocol}//${url.host}`
  } catch {
    return uri
  }
}
