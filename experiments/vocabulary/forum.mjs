const PRACA = 'ipe'

function ficha(id, caderno, fase, acesso, tema) {
  return { id, praca: PRACA, caderno, fase, acesso, tema }
}

export const CATALOG = [
  ficha('esc-01', 'escuta', 'aberta', 'publico', 'assento-sombra'),
  ficha('esc-02', 'escuta', 'aberta', 'publico', 'bebedouro'),
  ficha('esc-03', 'escuta', 'aberta', 'publico', 'ciclovia'),
  ficha('pro-17', 'proposta', 'publicada', 'publico', 'assento-sombra'),
  ficha('pro-18', 'proposta', 'publicada', 'publico', 'banco-sol'),
  ficha('pro-19', 'proposta', 'publicada', 'publico', 'bebedouro'),
  ficha('vot-20', 'cedula', 'publicada', 'publico', 'ciclovia'),
  ficha('pro-21', 'proposta', 'rascunho', 'privado', 'ciclovia'),
  ficha('pro-22', 'proposta', 'retirada', 'publico', 'ciclovia'),
]

function texto(value) {
  if (typeof value !== 'string') return ''
  return value.normalize('NFC').toLowerCase().trim().replace(/\s+/gu, ' ')
}

// Only complete mandates for this square can select a caderno.
function mandato(question, purpose) {
  const pergunta = texto(question)
  if (!/^o que (?:falta|está faltando) na praça(?: do ipê)?\??$/.test(pergunta)) return null

  const fim = texto(purpose)
  if (/^(?:reunir|coletar) sugestões de melhorias para a praça do ipê\.?$/.test(fim)) {
    return { caderno: 'escuta', fase: 'aberta' }
  }
  if (/^(?:encontrar|buscar) propostas (?:existentes|já publicadas) para mostrar em (?:particular|privado)\.?$/.test(fim)) {
    return { caderno: 'proposta', fase: 'publicada' }
  }
  return null
}

// Recognize one positive request or a direct answer to the question.
// Keep the remaining phrase intact so negation and extra clauses fail closed.
const abertura = /^(?:quero|queria|gostaria de|precisamos de|falta|faltam|seria (?:bom|ótimo) ter) /
const sombra = / (?:na sombra|à sombra|com sombra)$/
const sol = / (?:ao sol|no sol|em pleno sol)$/
const banco = /^(?:(?:um )?banco|(?:mais )?bancos)$/
const lugar = /^(?:(?:um )?lugar|(?:mais )?lugares) (?:para|pra) sentar$/
const assento = /^(?:(?:um )?assento|(?:mais )?assentos)$/

function assunto(paragraph) {
  const pedido = texto(paragraph)
    .replace(/[.!]$/, '')
    .replace(abertura, '')
    .replace(/ na praça(?: do ipê)?$/, '')

  if (/^(?:(?:um )?bebedouro|(?:mais )?bebedouros)(?: de água potável)?$/.test(pedido)) {
    return 'bebedouro'
  }
  if (/^(?:uma )?ciclovia$/.test(pedido)) return 'ciclovia'
  if (/^(?:(?:um )?banco sombreado|bancos sombreados)$/.test(pedido)) return 'assento-sombra'
  if (sombra.test(pedido)) {
    const objeto = pedido.replace(sombra, '')
    if (banco.test(objeto) || lugar.test(objeto) || assento.test(objeto)) {
      return 'assento-sombra'
    }
  }
  if (sol.test(pedido) && banco.test(pedido.replace(sol, ''))) return 'banco-sol'
  return null
}

export function choose(question, purpose, paragraph, catalog) {
  const alvo = mandato(question, purpose)
  const tema = assunto(paragraph)
  if (!alvo || !tema || !Array.isArray(catalog)) return null

  const ids = new Set()
  let unico = null
  for (const ficha of catalog) {
    const id = ficha?.id
    if (typeof id !== 'string' || !id.trim() || ids.has(id)) return null
    ids.add(id)
    if (ficha.praca !== PRACA || ficha.caderno !== alvo.caderno ||
        ficha.fase !== alvo.fase || ficha.acesso !== 'publico' || ficha.tema !== tema) continue
    if (unico !== null) return null
    unico = id
  }
  return unico
}
