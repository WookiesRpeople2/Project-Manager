const REDIRECT_KEY = 'pm_magic_link_redirect'

export const rememberRedirect = (redirect: string | undefined): void => {
  if (redirect === undefined) localStorage.removeItem(REDIRECT_KEY)
  else localStorage.setItem(REDIRECT_KEY, redirect)
}

export const pendingRedirect = (): string | undefined =>
  localStorage.getItem(REDIRECT_KEY) ?? undefined
