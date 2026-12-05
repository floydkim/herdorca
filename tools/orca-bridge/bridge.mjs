import { execFile, spawn } from 'node:child_process'
import { promisify } from 'node:util'
import { setTimeout as delay } from 'node:timers/promises'
import { once } from 'node:events'
import { randomUUID } from 'node:crypto'
import { mkdir, open, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { sendWebSocketRequest } from '@orca/src/cli/runtime/connection/websocket-transport.ts'
import { getDefaultUserDataPath } from '@orca/src/cli/runtime/profile/metadata.ts'
import { isProfileRuntimePublicKey } from '@orca/src/shared/remote-runtime/host-store/runtime-e2ee-keypair-file.ts'
import { resolveRemoteConnection } from '@orca/src/cli/runtime/pairing/runtime-remote-pairing.ts'
import { subscribeRemoteRuntimeTransport } from '@orca/src/shared/remote-runtime/requests/remote-runtime-subscription-transport.ts'
import {
  TerminalStreamOpcode as op,
  decodeTerminalStreamFrame,
  encodeTerminalStreamFrame,
  encodeTerminalStreamJson
} from '@orca/src/shared/terminal/stream/terminal-stream-protocol.ts'

const channel = 1
const headerSize = 9
const data = 0
const close = 2
const resize = 3
const maxFrame = 8 * 1024 * 1024
const viewer = randomUUID()

function writeFrame(destination, kind, payload) {
  const bytes = Buffer.from(payload)
  const header = Buffer.alloc(headerSize)
  header.writeUInt32LE(destination)
  header[4] = kind
  header.writeUInt32LE(bytes.length, 5)
  return process.stdout.write(Buffer.concat([header, bytes]))
}

function reply(id, result, error) {
  writeFrame(0, data, JSON.stringify({
    jsonrpc: '2.0', id, ...(error ? { error: { code: -32000, message: error } } : { result })
  }))
}

function send(transport, opcode, streamId, payload) {
  if (!transport.sendBinary(encodeTerminalStreamFrame({ opcode, streamId, seq: 0, payload }))) {
    throw new Error('Orca transport closed')
  }
}

async function attach(connection, request) {
  const { cols, rows } = request.params
  let terminal = process.env.ORCA_WORKSPACE_TERMINAL ?? request.params.terminal
  const { ORCA_WORKSPACE_TAB: tab, ORCA_WORKSPACE_WORKTREE: worktree } = process.env
  if (tab && worktree) {
    const result = await sendWebSocketRequest(connection, 'session.tabs.list', { worktree }, 5000)
    if (!result.ok) throw new Error(result.error.message)
    const current = result.result.tabs.filter(row =>
      row.type === 'terminal' && row.status === 'ready' && row.parentTabId === tab && row.terminal
    )
    terminal = current.find(row => row.terminal === terminal)?.terminal || current[0]?.terminal
    if (!terminal) throw new Error('Orca tab is not available on the current runtime')
  }
  let attached = false
  let closing = false
  let transport
  const pending = []
  let pendingBytes = 0
  const status = Promise.withResolvers()
  const endTimer = setTimeout(() => status.reject(new Error('Orca attach timed out')), 8000)
  try {
    const consume = (frame) => {
      if (frame.opcode === op.SnapshotChunk || frame.opcode === op.Output) {
        if (process.stdout.writableLength + frame.payload.length > maxFrame) {
          transport.close()
          writeFrame(channel, close, JSON.stringify({ reason: 'Herdr preview output stalled' }))
          return
        }
        writeFrame(channel, data, frame.payload)
      }
    }
    const disconnect = (error) => {
      if (closing) return
      if (!attached) status.reject(error)
      else {
        console.error(error.message)
        process.stdin.destroy()
      }
    }
    transport = await subscribeRemoteRuntimeTransport(connection, 'terminal.multiplex', {}, 8000, {
      onResponse(response) {
        if (!response.ok) status.reject(new Error(response.error.message))
        else if (response.result?.type === 'ready') {
          queueMicrotask(() => {
            try {
              send(transport, op.Subscribe, 0, encodeTerminalStreamJson({
                terminal, streamId: channel, client: { id: viewer, type: 'desktop' },
                viewport: { cols, rows }
              }))
            } catch (error) { status.reject(error) }
          })
        } else if (response.result?.type === 'end' && attached) {
          writeFrame(channel, close, JSON.stringify({ reason: 'disconnected' }))
        }
      },
      onBinary(bytes) {
        const frame = decodeTerminalStreamFrame(bytes)
        if (!frame || frame.streamId !== channel) return
        if (frame.opcode === op.Error) {
          const error = Buffer.from(frame.payload).toString()
          if (attached) writeFrame(channel, close, JSON.stringify({ reason: error }))
          else status.reject(new Error(error))
          return
        }
        if (!attached) {
          pendingBytes += frame.payload.length
          if (pendingBytes > maxFrame) {
            status.reject(new Error('Orca initial snapshot is too large'))
            return
          }
          pending.push(frame)
          if (frame.opcode === op.SnapshotEnd) status.resolve()
          return
        }
        consume(frame)
      },
      onError: disconnect,
      onClose: () => disconnect(new Error('Orca WebSocket closed'))
    })
    await status.promise
    attached = true
    reply(request.id, { channel, terminal: { title: 'Orca terminal' } })
    // Keep replay before live output, including data delivered with the end frame.
    for (const frame of pending) consume(frame)
    console.error(process.env.ORCA_PREVIEW_TEST_INTERACTION
      ? 'Orca terminal attached (bridge PID ' + process.pid + ')'
      : 'Orca terminal attached')
    return {
      sendBinary: transport.sendBinary,
      close() {
        closing = true
        transport.close()
      }
    }
  } catch (error) {
    closing = true
    transport?.close()
    throw error
  } finally {
    clearTimeout(endTimer)
  }
}

async function catalog(connection) {
  const [inventory, catalog] = await Promise.all([
    sendWebSocketRequest(connection, 'session.tabs.listAll', null, 5000),
    sendWebSocketRequest(connection, 'worktree.list', { limit: 10000 }, 5000)
  ])
  for (const response of [inventory, catalog]) {
    if (!response.ok) throw new Error(response.error.message)
  }
  const worktrees = new Map(catalog.result.worktrees.map(worktree => [worktree.id, worktree]))
  const result = []
  let skipped = 0
  for (const snapshot of inventory.result.snapshots) {
    const worktree = worktrees.get(snapshot.worktree)
    if (!worktree) continue
    const seen = new Set()
    const tabIds = new Set()
    for (const row of snapshot.tabs) {
      tabIds.add(row.parentTabId || row.id)
      if (row.type !== 'terminal' || row.status !== 'ready' || !row.terminal ||
          !row.parentTabId || seen.has(row.parentTabId)) continue
      seen.add(row.parentTabId)
      result.push({
        tab: row.parentTabId,
        terminal: row.terminal,
        title: row.customTitle || row.title,
        worktree: worktree.id,
        folder: worktree.path,
        worktree_name: worktree.displayName || worktree.branch || worktree.path
      })
    }
    skipped += tabIds.size - seen.size
  }
  return {
    tabs: result,
    worktrees: [...worktrees.values()].map(worktree => ({
      id: worktree.id,
      folder: worktree.path,
      name: worktree.displayName || worktree.branch || worktree.path
    })),
    skipped,
    truncated: catalog.result.truncated === true
  }
}

async function connectToOrca(home, configure) {
  const profile = process.env.ORCA_PREVIEW_PROFILE || home
  if (!profile) throw new Error('Set HERDR_APP_HOME before connecting to Orca')
  let code
  if (configure) {
    const chunks = []
    for await (const chunk of process.stdin) chunks.push(chunk)
    code = Buffer.concat(chunks).toString().trim()
  } else {
    code = process.env.ORCA_PREVIEW_PAIRING_CODE
    if (!code && home) {
      const config = await readFile(join(home, 'orca-workspace.json'), 'utf8')
      code = JSON.parse(config).pairing_code
    }
  }
  if (!code) throw new Error('Enter a desktop Orca pairing link')
  await mkdir(profile, { recursive: true, mode: 0o700 })
  return { code, connection: await resolveRemoteConnection(profile, code, null) }
}

async function configureWorkspace(home, connection, code) {
  if (!home) throw new Error('Set HERDR_APP_HOME before configuring Orca')
  const status = await sendWebSocketRequest(connection, 'status.get', { probe: true }, 5000)
  if (!status.ok) throw new Error(status.error.message)
  const host = status.result.runtimeId
  if (!host) throw new Error('Orca did not return a runtime ID')
  const { tabs: [tab] } = await catalog(connection)
  if (!tab) throw new Error('Open a terminal tab in Orca and run setup again')

  const destination = join(home, 'orca-workspace.json')
  const pending = join(home, `.orca-workspace-${randomUUID()}.json`)
  try {
    await writeFile(pending, JSON.stringify({ ...tab, host, pairing_code: code }), { mode: 0o600, flag: 'wx' })
    await rename(pending, destination)
  } finally {
    await rm(pending, { force: true })
  }
  console.log('Connected to Orca. Open Herdorca and choose “Open Orca tab…” in the command palette.')
}

async function ensureLocalRuntime(home, connection) {
  const endpoint = new URL(connection.endpoint)
  if (endpoint.protocol !== 'ws:' || !['127.0.0.1', 'localhost'].includes(endpoint.hostname) || !endpoint.port) {
    return
  }

  // A same-machine link can still point to an isolated test profile. Only start
  // the local profile that owns the public key from this pairing link.
  const profile = getDefaultUserDataPath()
  if (!isProfileRuntimePublicKey(profile, connection.hostPublicKeyB64)) return

  const ready = async () => {
    try {
      const status = await sendWebSocketRequest(connection, 'status.get', { probe: true }, 1200)
      return status.ok
    } catch { return false }
  }
  if (await ready()) return

  const orca = process.env.HERDORCA_ORCA_CLI || '/Applications/Orca.app/Contents/Resources/bin/orca'
  const env = { ...process.env, ORCA_SERVE_RUNTIME: 'orcad', ORCA_USER_DATA_PATH: profile }
  delete env.ORCA_ENVIRONMENT
  delete env.ORCA_PAIRING_CODE
  const { stdout } = await promisify(execFile)(orca, ['status', '--json'], { env, timeout: 4000 })
  const status = JSON.parse(stdout)
  if (!status.ok) throw new Error('Could not determine local Orca runtime status')
  if (!status.result.app.running && !status.result.runtime.reachable) {
    const log = await open(join(home, 'orca-backend.log'), 'a', 0o600)
    try {
      const child = spawn(orca, ['serve', '--bind', '127.0.0.1', '--port', endpoint.port, '--no-pairing'], {
        env, detached: true, stdio: ['ignore', log.fd, log.fd]
      })
      await once(child, 'spawn')
      child.unref()
    } finally {
      await log.close()
    }
  }
  const deadline = Date.now() + 25000
  while (Date.now() < deadline) {
    if (await ready()) return
    await delay(350)
  }
  throw new Error('Local Orca did not accept the saved pairing link. See orca-backend.log in the Herdorca app home.')
}

async function run() {
  const command = process.argv[2]
  if (!['connect', 'configure', 'ensure-runtime'].includes(command)) throw new Error('Expected connect, configure, or ensure-runtime')
  const home = process.env.HERDR_APP_HOME
  const { code, connection } = await connectToOrca(home, command === 'configure')
  if (command === 'ensure-runtime') {
    await ensureLocalRuntime(home, connection)
    return
  }
  if (command === 'configure') {
    await configureWorkspace(home, connection, code)
    return
  }
  let buffer = Buffer.alloc(0)
  let hello = false
  let transport
  try {
    for await (const chunk of process.stdin) {
      buffer = Buffer.concat([buffer, chunk])
      if (!hello) {
        const newline = buffer.indexOf(10)
        if (newline < 0) {
          if (buffer.length > maxFrame) throw new Error('invalid hello size')
          continue
        }
        const request = JSON.parse(buffer.subarray(0, newline))
        if (request.method !== 'hello' || request.params?.framed !== true) {
          throw new Error('expected framed hello')
        }
        process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: request.id, result: {} }) + '\n')
        hello = true
        buffer = buffer.subarray(newline + 1)
      }
      while (buffer.length >= headerSize) {
        const size = buffer.readUInt32LE(5)
        if (size > maxFrame) throw new Error('invalid Herdr frame size')
        if (buffer.length < headerSize + size) break
        const destination = buffer.readUInt32LE(0)
        const kind = buffer[4]
        const payload = buffer.subarray(headerSize, headerSize + size)
        buffer = buffer.subarray(headerSize + size)
        if (destination === 0) {
          const request = JSON.parse(payload)
          if (request.method === 'orca.catalog') {
            void catalog(connection).then(
              (value) => reply(request.id, value),
              (error) => reply(request.id, null, error.message)
            )
            continue
          }
          if (request.method !== 'terminal.attach') {
            reply(request.id, null, 'Unsupported bridge method')
            continue
          }
          transport?.close()
          transport = undefined
          try {
            transport = await attach(connection, request)
          } catch (error) {
            reply(request.id, null, error.message)
            if (/closed|unavailable|timed out|ECONN/i.test(error.message)) throw error
          }
        } else if (destination === channel && transport) {
          if (kind === data) send(transport, op.Input, channel, payload)
          if (kind === resize && size === 4) {
            const viewport = encodeTerminalStreamJson({
              cols: payload.readUInt16LE(0), rows: payload.readUInt16LE(2)
            })
            send(transport, op.Resize, channel, viewport)
          }
          if (kind === close) {
            transport.close()
            transport = undefined
          }
        }
        if (process.stdout.writableNeedDrain) await once(process.stdout, 'drain')
      }
    }
  } finally {
    transport?.close()
  }
}

run().catch((error) => {
  console.error(error.message)
  process.exitCode = 1
  process.stdin.destroy()
})
