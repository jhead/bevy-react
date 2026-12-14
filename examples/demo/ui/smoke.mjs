// Exercise the same Vite endpoint and WebSocket reload used by cargo run -p demo.
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { createInterface } from 'node:readline'
import { createServer } from 'vite'

const server = await createServer({ server: { host: '127.0.0.1', port: 0 } })
try {
  await server.listen()
  const child = spawn('cargo', [
    'test', '--locked', '-p', 'bevy_react', '--test', 'vite', '--', '--ignored', '--nocapture',
  ], {
    env: { ...process.env, BEVY_REACT_VITE_URL: server.resolvedUrls.local[0] },
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  let reloads = 0
  let connections = 0
  const output = createInterface({ input: child.stdout })
  output.on('line', line => {
    console.log(line)
    if (line === 'Demo mounted') {
      connections = server.ws.clients.size
      reloads++
      server.ws.send({ type: 'full-reload', path: '*' })
    }
  })
  const [code] = await once(child, 'exit')
  if (code === 0 && (reloads !== 2 || connections !== 1)) {
    throw new Error('Expected two reloads on one Vite connection')
  }
  process.exitCode = code ?? 1
} finally {
  await server.close()
}
