import { randomUUID } from 'node:crypto'
import { createInterface } from 'node:readline'
import { OpenAngel } from '../../sdks/typescript/dist/index.js'
import { CATALOG, choose } from './forum.mjs'

const lines = createInterface({ input: process.stdin })[Symbol.asyncIterator]()
const config = JSON.parse((await lines.next()).value)
const { question, purpose, canonical } = config
const app = new OpenAngel(config.issuer, config.address)
const reader = await app.recipient(app.credentials('forum', config.secret), {
  account: config.account, question, purpose, factsPath: 'receipt.json',
  stopWithinSeconds: config.stop, autoRefresh: false,
})
const session = randomUUID()

async function handle({ op, callback }) {
  switch (op) {
    case 'start': return reader.start(session)
    case 'finish': return reader.finish(session, callback)
    case 'sync': return reader.sync()
    case 'view': {
      const { state, version, paragraph, useBy } = await reader.current()
      return {
        state, version, paragraph, useBy,
        raw: choose(question, purpose, paragraph, CATALOG),
        local: choose(question, canonical, paragraph, CATALOG),
      }
    }
    default: throw new Error('Unknown operation')
  }
}

try {
  console.log(JSON.stringify('ready'))
  for await (const line of lines) console.log(JSON.stringify(await handle(JSON.parse(line))))
} finally {
  await reader.close()
}
