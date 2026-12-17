import { readFileSync } from 'node:fs'
import { CATALOG, choose } from './forum.mjs'

const inputs = JSON.parse(readFileSync(0, 'utf8'))
const results = inputs.map(row => choose(...row, structuredClone(CATALOG)))
process.stdout.write(JSON.stringify(results))
