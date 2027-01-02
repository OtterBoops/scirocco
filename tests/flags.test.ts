import test from 'node:test'
import assert from 'node:assert/strict'
import { FLAGS, flag_code, flag_for } from '../src/lib/flags.ts'

test('flag_code normalizes valid 2-letter ISO codes and rejects invalid inputs', () => {
  assert.equal(flag_code('ch'), 'CH')
  assert.equal(flag_code('  Us  '), 'US')
  assert.equal(flag_code('DE'), 'DE')
  assert.equal(flag_code(''), '')
  assert.equal(flag_code('   '), '')
  assert.equal(flag_code('A'), '')
  assert.equal(flag_code('USA'), '')
  assert.equal(flag_code('U1'), '')
  assert.equal(flag_code(null), '')
  assert.equal(flag_code(undefined), '')
})

test('flag_for resolves known country flags and returns null for unknown or invalid codes', () => {
  const ch = flag_for('CH')
  assert.ok(ch !== null)
  assert.equal(ch.kind, 'svg')

  const de = flag_for(' de ')
  assert.ok(de !== null)
  assert.equal(de.kind, 'bands')
  assert.equal(de.dir, 'h')

  const se = flag_for('se')
  assert.ok(se !== null)
  assert.equal(se.kind, 'cross')

  assert.equal(flag_for('zz'), null)
  assert.equal(flag_for('USA'), null)
  assert.equal(flag_for(null), null)
  assert.equal(flag_for(undefined), null)
})

test('FLAGS table entries are well-formed', () => {
  const entries = Object.entries(FLAGS)
  assert.ok(entries.length > 0)

  for (const [code, spec] of entries) {
    assert.match(code, /^[a-z]{2}$/, `invalid flag key: ${code}`)
    if (spec.kind === 'bands') {
      assert.ok(spec.colors.length >= 2, `${code} bands should have at least 2 colors`)
    } else if (spec.kind === 'cross') {
      assert.ok(spec.colors.length >= 1, `${code} cross should have at least 1 base color`)
      assert.ok(spec.cross.length > 0, `${code} cross should have a cross color`)
    } else {
      assert.ok(spec.viewBox.length > 0, `${code} svg should have a viewBox`)
      assert.ok(spec.body.length > 0, `${code} svg should have a body`)
    }
  }
})
