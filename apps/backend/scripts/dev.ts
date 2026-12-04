import { spawn, type ChildProcess } from 'node:child_process'
import { once } from 'node:events'
import { watch } from 'node:fs'
import path from 'node:path'

const ROOT = path.resolve(import.meta.dirname, '..')
const WATCHED = ['src', 'migrations', 'templates', 'Cargo.toml']
const DEBOUNCE = 200

const cargo = (...args: string[]): ChildProcess =>
  spawn('cargo', args, { cwd: ROOT, stdio: 'inherit' })

const run = async (...args: string[]): Promise<boolean> => {
  const [code] = await once(cargo(...args), 'exit')
  return code === 0
}

let server: ChildProcess | null = null
let timer: NodeJS.Timeout | undefined
let isRefreshing = false
let isStale = false

const stopServer = async (): Promise<void> => {
  if (server === null || server.exitCode !== null || server.signalCode !== null) return
  const exited = once(server, 'exit')
  server.kill('SIGTERM')
  await exited
}

const refresh = async (): Promise<void> => {
  const isBuilt = await run('build', '--bins')
  if (!isBuilt || isStale) return
  await run('run', '--quiet', '--bin', 'export_openapi')
  await stopServer()
  server = cargo('run', '--quiet', '--bin', 'project_manager')
}

const refreshUntilFresh = async (): Promise<void> => {
  if (isRefreshing) {
    isStale = true
    return
  }
  isRefreshing = true
  do {
    isStale = false
    await refresh()
  } while (isStale)
  isRefreshing = false
}

const schedule = (): void => {
  clearTimeout(timer)
  timer = setTimeout(() => void refreshUntilFresh(), DEBOUNCE)
}

for (const entry of WATCHED) {
  watch(path.join(ROOT, entry), { recursive: true }, schedule)
}

for (const signal of ['SIGINT', 'SIGTERM'] as const) {
  process.on(signal, () => void stopServer().then(() => process.exit(0)))
}

await refreshUntilFresh()
