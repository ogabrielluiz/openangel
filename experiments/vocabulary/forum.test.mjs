import test from 'node:test'
import assert from 'node:assert/strict'
import { CATALOG, choose } from './forum.mjs'

const question = 'O que falta na praça?'
const collect = 'Reunir sugestões de melhorias para a Praça do Ipê.'
const retrieve = 'Encontrar propostas existentes para mostrar em particular.'
const bench = 'Quero um banco na sombra.'
const bike = 'Quero uma ciclovia.'
const fountain = 'Quero um bebedouro.'
const entry = id => CATALOG.find(row => row.id === id)

test('the identical paragraph resolves to a different local record for each purpose', () => {
  for (const [answer, topic, publication] of [
    [bench, 'esc-01', 'pro-17'],
    [fountain, 'esc-02', 'pro-19'],
    [bike, 'esc-03', null],
    ['Quero um banco em pleno sol.', null, 'pro-18'],
  ]) {
    assert.equal(choose(question, collect, answer, CATALOG), topic, answer)
    assert.equal(choose(question, retrieve, answer, CATALOG), publication, answer)
  }
})

test('limited Brazilian Portuguese variants preserve the qualifier and scope', () => {
  const q = '  O QUE  ESTÁ FALTANDO NA PRAÇA DO IPÊ? '.normalize('NFD')
  const p = 'Buscar propostas já publicadas para mostrar em privado.'
  for (const [answer, id] of [
    ['Gostaria de um banco à sombra.', 'pro-17'],
    ['Faltam bancos sombreados.', 'pro-17'],
    ['Mais bancos na sombra!', 'pro-17'],
    ['Um lugar pra sentar com sombra na praça do Ipê.', 'pro-17'],
    ['Seria bom ter um assento à sombra.', 'pro-17'],
    ['Queria um banco ao sol.', 'pro-18'],
    ['Precisamos de bebedouros de água potável.', 'pro-19'],
  ]) assert.equal(choose(q, p, answer.normalize('NFD'), CATALOG), id, answer)
  assert.equal(choose(q, collect.replace('Reunir', 'Coletar'), 'Uma ciclovia.', CATALOG), 'esc-03')
})

test('no implicit authority, mixed purpose, or other square', () => {
  for (const [q, p] of [
    ['', collect],
    ['Quais propostas você apoia?', retrieve],
    ['O que falta na Praça da Sé?', collect],
    [question, ''],
    [question, 'Encontrar propostas existentes para mostrar em público.'],
    [question, 'Votar nas propostas existentes para mostrar em particular.'],
    [question, 'Reunir sugestões de melhorias para a Praça da Sé.'],
    [question, collect + ' ' + retrieve],
    [question, retrieve + ' Publicar a escolha.'],
    [question, retrieve.replace(' em particular', '')],
  ]) assert.equal(choose(q, p, bench, CATALOG), null)
})

test('ambiguous, negative, private, or action-oriented replies abstain', () => {
  for (const answer of [
    '', 'Quero um banco.', 'Sombra.', 'Quero água.', 'Quero uma ciclofaixa.',
    'Quero um banco na sombra?', 'Quero um banco na sombra ou no sol.',
    'Não quero um banco na sombra.', 'Quero um banco na sombra e um bebedouro.',
    'Quero um banco na sombra. Quero um bebedouro.', 'Eu apoio um bebedouro.',
    'Vote na ciclovia.', 'Curta o banco na sombra.', 'Publique um bebedouro.',
    'Quero um banco na sombra perto da minha casa.', 'Quero um bebedouro na Praça da Sé.',
  ]) {
    for (const p of [collect, retrieve]) assert.equal(choose(question, p, answer, CATALOG), null, answer)
  }
})

test('the supplied catalog determines the ID and is left unchanged', () => {
  const copy = JSON.parse(JSON.stringify(CATALOG)).reverse()
  const old = copy.find(row => row.id === 'pro-17')
  old.id = 'local-984'
  const before = structuredClone(copy)
  assert.equal(choose(question, retrieve, bench, copy), 'local-984')
  assert.deepEqual(copy, before)
  assert.equal(choose(question, retrieve, bench, copy.filter(row => row !== old)), null)
  assert.equal(choose(question, collect, bench, [old]), null)
  assert.equal(choose(question, collect, bench, [{ ...entry('esc-01'), id: 'a' }]), 'a')
})

test('published ballot, private draft, and withdrawn proposal are individually ineligible', () => {
  for (const id of ['vot-20', 'pro-21', 'pro-22']) {
    for (const p of [collect, retrieve]) assert.equal(choose(question, p, bike, [entry(id)]), null)
  }
  for (const delta of [
    { praca: 'se' }, { acesso: 'privado' }, { fase: 'retirada' }, { fase: 'rascunho' },
    { caderno: 'cedula' }, { tema: 'banco-sol' }, { acesso: undefined },
  ]) assert.equal(choose(question, retrieve, bench, [{ ...entry('pro-17'), ...delta }]), null)
  assert.equal(choose(question, collect, bench, [{ ...entry('esc-01'), fase: 'fechada' }]), null)
})

test('duplicate candidates, colliding IDs, missing data and invalid IDs abstain', () => {
  const row = entry('pro-17')
  for (const catalog of [
    [], undefined, null, {}, [null], [{ ...row, id: 0 }], [{ ...row, id: ' ' }],
    [row, { ...row, id: 'another' }], [row, { ...entry('vot-20'), id: row.id }],
  ]) assert.equal(choose(question, retrieve, bench, catalog), null)
})
